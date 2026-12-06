//! Teacher trajectories for distillation.
//!
//! Games run in parallel (one per thread). At every non-trivial main-phase
//! decision the acting seat's teacher analyses the position and the sample
//! stores the public observation (`obs_v1`, decider's view), the legal mask,
//! the calibrated per-action teacher values (`[-1, 1]`, 0 where illegal) and
//! the chosen action. Outcomes are filled in when the game ends. Each seat
//! picks one of the given teachers per game (e.g. 50% `arch`, 50% `oracle`).

use std::sync::Mutex;

use crate::env::{Env, ACTION_SIZE};
use crate::obs::{self, OBS_SIZE};
use crate::state::Phase;

use super::arena::{new_env, GameSpec, Side, TurnMemory};
use super::plan::legal;
use super::rng::Rng;
use super::teacher::{analyze_with, LineCache};

#[derive(Default)]
pub struct Batch {
    pub obs: Vec<u8>,
    pub mask: Vec<u8>,
    pub q: Vec<f32>,
    pub action: Vec<u8>,
    pub outcome: Vec<i8>,
    pub value: Vec<f32>,
    pub turn: Vec<u8>,
    pub seat: Vec<u8>,
    pub game: Vec<u32>,
    pub teacher: Vec<u8>,
    /// Per game: winner (-1 none), truncated, turns, error.
    pub results: Vec<(i8, bool, i64, Option<String>)>,
}

impl Batch {
    fn extend(&mut self, o: Batch) {
        self.obs.extend(o.obs);
        self.mask.extend(o.mask);
        self.q.extend(o.q);
        self.action.extend(o.action);
        self.outcome.extend(o.outcome);
        self.value.extend(o.value);
        self.turn.extend(o.turn);
        self.seat.extend(o.seat);
        self.game.extend(o.game);
        self.teacher.extend(o.teacher);
    }
    pub fn len(&self) -> usize {
        self.action.len()
    }
}

fn play_one(gi: usize, spec: &GameSpec, sides: &[&Side], seed: u64) -> (Batch, (i8, bool, i64, Option<String>)) {
    let mut b = Batch::default();
    let mut env: Env = match new_env(spec) {
        Ok(e) => e,
        Err(e) => return (b, (-1, false, 0, Some(e))),
    };
    let mut rng = Rng::new(seed ^ 0xD1B5_4A32_D192_ED03);
    let pick = [rng.below(sides.len()), rng.below(sides.len())];
    let mut memory = [TurnMemory::default(), TurnMemory::default()];
    let mut lines = [LineCache::default(), LineCache::default()];
    let mut obs_buf = vec![0u8; OBS_SIZE];
    let mut error = None;
    while !(env.core.terminated() || env.truncated) {
        let seat = env.decision_player() as usize;
        let side = sides[pick[seat]];
        let visited = memory[seat].visit(&env);
        let k = rng.next_u64();
        let action = if let Some(a) = lines[seat].take(&mut env) {
            a
        } else {
            let main = env.core.state.phase != Phase::Mulligan;
            let mask = match env.action_mask() {
                Ok(m) => m,
                Err(e) => {
                    error = Some(format!("{e:?}"));
                    break;
                }
            };
            let an = analyze_with(&mut env, &side.cfg, &side.belief, side.ev.as_ref(), k, &visited);
            if main && !an.trivial && !an.q.is_empty() {
                obs::encode(&env.core, seat as i64, &mut obs_buf);
                b.obs.extend_from_slice(&obs_buf);
                b.mask.extend(mask.iter().map(|&x| x as u8));
                let mut q = vec![0f32; ACTION_SIZE];
                let mut best = f32::NEG_INFINITY;
                for &(a, v) in &an.q {
                    let v = if v.is_finite() { v.clamp(-1.0, 1.0) } else { -1.0 };
                    q[a as usize] = v;
                    best = best.max(v);
                }
                b.q.extend(q);
                b.action.push(an.action as u8);
                b.value.push(best);
                b.turn.push(env.core.turn().clamp(0, 255) as u8);
                b.seat.push(seat as u8);
                b.game.push(gi as u32);
                b.teacher.push(pick[seat] as u8);
            }
            if an.all_lethal {
                lines[seat].store(&env, &an.line, an.action);
            } else {
                lines[seat].store(&env, &[], an.action);
            }
            an.action
        };
        if let Err(e) = env.step(action as usize) {
            error = Some(format!("step {action}: {e:?}"));
            break;
        }
        let _ = legal;
    }
    let winner = env.core.state.winner;
    for &s in &b.seat {
        b.outcome.push(match winner {
            Some(w) if w as u8 == s => 1,
            Some(_) => -1,
            None => 0,
        });
    }
    let res = (winner.map_or(-1, |w| w as i8), env.truncated, env.core.turn(), error);
    (b, res)
}

pub fn generate(specs: &[GameSpec], sides: &[&Side], threads: usize, seed: u64) -> Batch {
    let threads = threads.max(1).min(specs.len().max(1));
    let next = std::sync::atomic::AtomicUsize::new(0);
    let parts: Mutex<Vec<(usize, Batch, (i8, bool, i64, Option<String>))>> = Mutex::new(vec![]);
    std::thread::scope(|sc| {
        for _ in 0..threads {
            sc.spawn(|| loop {
                let i = next.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                if i >= specs.len() {
                    break;
                }
                let s = seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) ^ (i as u64).wrapping_mul(0xBF58_476D_1CE4_E5B9);
                let out = crate::env::guard(|| play_one(i, &specs[i], sides, s))
                    .unwrap_or_else(|e| (Batch::default(), (-1, false, 0, Some(format!("panic: {e:?}")))));
                parts.lock().unwrap().push((i, out.0, out.1));
            });
        }
    });
    let mut parts = parts.into_inner().unwrap();
    parts.sort_by_key(|(i, _, _)| *i);
    let mut all = Batch::default();
    for (_, b, r) in parts {
        all.extend(b);
        all.results.push(r);
    }
    all
}
