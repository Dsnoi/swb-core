//! Leaf evaluation. `Evaluator` is the seam for learned value networks:
//! the planner hands it whole batches (one beam level at a time), so a GPU
//! evaluator sees large batches without any change to the search code.

use crate::engine::Engine;
use crate::kw::Rt;
use crate::state::*;
use crate::types::{EffectKind, EventType, ListenerZone, TargetKind};

/// Value for `perspective`, in the evaluator's own units. Terminal states are
/// scored by the planner (`win_value`), never by the evaluator.
pub trait Evaluator: Sync {
    /// Ranking inside a turn (every beam level).
    fn eval_batch(&self, items: &[(&Engine, i64)], out: &mut [f32]);
    /// Completed leaves (decision passed on, e.g. after END_TURN). A network
    /// evaluator scores only these on the GPU; defaults to `eval_batch`.
    fn eval_leaves(&self, items: &[(&Engine, i64)], out: &mut [f32]) {
        self.eval_batch(items, out)
    }
    /// Magnitude assigned to a won / lost terminal state.
    fn win_value(&self) -> f32;
    /// Policy logits over the 112 actions for `view` (the decider), if the
    /// evaluator has a policy head.
    fn policy(&self, _e: &Engine, _view: i64) -> Option<Vec<f32>> {
        None
    }
    /// Batched policy logits (`items.len() * 112`) for per-layer policy-guided expansion.
    fn policy_batch(&self, _items: &[(&Engine, i64)]) -> Option<Vec<f32>> {
        None
    }
}

#[derive(Clone, Debug)]
pub struct Weights {
    pub leader: f32,
    pub leader_low_bonus: f32,
    pub low_hp: i64,
    pub unit_attack: f32,
    pub unit_health: f32,
    pub ready_attack: f32,
    pub amulet: f32,
    pub hand_card: f32,
    pub hand_cap: usize,
    pub evo_point: f32,
    pub super_evo_point: f32,
    pub deck_empty_penalty: f32,
    pub kw_ward: f32,
    pub kw_bane: f32,
    pub kw_drain: f32,
    pub kw_storm: f32,
    pub kw_rush: f32,
    pub kw_barrier: f32,
    pub kw_aura: f32,
    pub kw_ambush: f32,
    pub kw_intimidate: f32,
    /// Penalty when the opponent's board can reach this leader next turn.
    pub threat: f32,
    /// Raw heuristic units per tanh unit: values are reported as
    /// `0.5 * tanh(raw / scale)`, inside the [-1, 1] scale of terminal
    /// outcomes and of a value network.
    pub scale: f32,
    pub win: f32,
    /// Multiplier on the body of a unit that destroys itself at a turn end
    /// (e.g. puppets "destroyed at the end of the opponent's turn"); its
    /// ward bonus is kept. 1.0 = no discount (the original heuristic).
    pub ephemeral: f32,
    /// Per hand card: `hand_card + hand_power * min(card_power, hand_power_cap)`.
    /// 0.0 = flat value per card (the original heuristic).
    pub hand_power: f32,
    pub hand_power_cap: f32,
}

impl Default for Weights {
    fn default() -> Self {
        Weights {
            leader: 1.0,
            leader_low_bonus: 0.6,
            low_hp: 10,
            unit_attack: 1.0,
            unit_health: 0.8,
            ready_attack: 0.0,
            amulet: 1.5,
            hand_card: 0.9,
            hand_cap: 8,
            evo_point: 0.8,
            super_evo_point: 1.4,
            deck_empty_penalty: 30.0,
            kw_ward: 1.0,
            kw_bane: 1.5,
            kw_drain: 1.0,
            kw_storm: 0.5,
            kw_rush: 0.3,
            kw_barrier: 1.5,
            kw_aura: 1.0,
            kw_ambush: 1.0,
            kw_intimidate: 0.5,
            threat: 25.0,
            scale: 30.0,
            win: 1.0,
            ephemeral: 1.0,
            hand_power: 0.0,
            hand_power_cap: 10.0,
        }
    }
}

/// The card's own text destroys or banishes it at an opponent's turn end
/// (token puppets and the like).
pub fn self_destroys_at_turn_end(card_id: i64) -> bool {
    crate::engine::rb().listeners_for(card_id).iter().any(|l| {
        l.zone == ListenerZone::Board
            && l.event == EventType::TurnEnded
            && l.operations.iter().any(|o| matches!(o.kind, EffectKind::Destroy | EffectKind::Banish) && o.target == TargetKind::SelfTarget)
    })
}

fn ephemeral(u: &Unit) -> bool {
    u.turn_end_destroy_timings != 0 || u.turn_end_banish_timings != 0 || self_destroys_at_turn_end(u.definition.card_id)
}

/// Printed strength of a card in hand (unit-value scale).
fn card_power(c: &crate::bundle::Card, w: &Weights) -> f32 {
    match (c.attack, c.life) {
        (Some(a), Some(l)) => {
            let rt = c.orig_rt;
            let has = |k: Rt| rt & k.bit() != 0;
            let mut v = w.unit_attack * a.max(0) as f32 + w.unit_health * l.max(0) as f32;
            for (k, b) in [(Rt::Ward, w.kw_ward), (Rt::Bane, w.kw_bane), (Rt::Drain, w.kw_drain), (Rt::Storm, w.kw_storm),
                           (Rt::Rush, w.kw_rush), (Rt::Barrier, w.kw_barrier), (Rt::Aura, w.kw_aura)] {
                if has(k) {
                    v += b;
                }
            }
            if self_destroys_at_turn_end(c.card_id) {
                v *= w.ephemeral;
            }
            v
        }
        _ => 1.2 * c.cost.max(0) as f32,
    }
}

fn unit_value(u: &Unit, w: &Weights) -> f32 {
    let rt = u.effective_rt();
    let has = |k: Rt| rt & k.bit() != 0;
    let mut v = w.unit_attack * u.attack.max(0) as f32 + w.unit_health * u.health.max(0) as f32;
    if w.ephemeral != 1.0 && ephemeral(u) {
        // Gone at the next turn end: the body is worth little; a ward still blocks.
        v *= w.ephemeral;
        if has(Rt::Ward) {
            v += w.kw_ward;
        }
        return v;
    }
    if has(Rt::Ward) {
        v += w.kw_ward;
    }
    if has(Rt::Bane) {
        v += w.kw_bane;
    }
    if has(Rt::Drain) {
        v += w.kw_drain;
    }
    if has(Rt::Storm) {
        v += w.kw_storm;
    }
    if has(Rt::Rush) {
        v += w.kw_rush;
    }
    if u.barrier_charges > 0 || has(Rt::Barrier) {
        v += w.kw_barrier;
    }
    if has(Rt::Aura) {
        v += w.kw_aura;
    }
    if u.ambush_active {
        v += w.kw_ambush;
    }
    if has(Rt::Intimidate) {
        v += w.kw_intimidate;
    }
    v
}

fn side_value(p: &PlayerState, w: &Weights) -> f32 {
    let hp = p.health;
    let mut v = w.leader * hp as f32 - w.leader_low_bonus * (w.low_hp - hp).max(0) as f32;
    for e in &p.board {
        match e {
            BoardCard::Unit(u) => v += unit_value(u, w),
            BoardCard::Amulet(_) => v += w.amulet,
        }
    }
    if w.hand_power == 0.0 {
        v += w.hand_card * p.hand.len().min(w.hand_cap) as f32;
    } else {
        // Best `hand_cap` cards count (an overfull hand's weakest cards add nothing).
        let mut vals: Vec<f32> = p.hand.iter()
            .map(|h| {
                let power = card_power(&h.definition, w);
                if w.ephemeral != 1.0 && self_destroys_at_turn_end(h.definition.card_id) {
                    // A token that dies at the next turn end can only trade this
                    // turn: just above its (discounted) board value, so it is
                    // neither dumped for free nor hoarded instead of trading.
                    1.1 * power + 0.02
                } else {
                    w.hand_card + w.hand_power * power.min(w.hand_power_cap)
                }
            })
            .collect();
        vals.sort_by(|a, b| b.partial_cmp(a).unwrap_or(std::cmp::Ordering::Equal));
        v += vals.iter().take(w.hand_cap).sum::<f32>();
    }
    v += w.evo_point * p.evolution_points as f32;
    v += w.super_evo_point * p.super_evolution_points as f32;
    if p.deck.is_empty() {
        v -= w.deck_empty_penalty;
    }
    v
}

/// Damage the `attacker` side's board could deal to the other leader on its
/// next turn: every unit attacks once; a defending ward absorbs the biggest hit.
fn board_reach(attacker: &PlayerState, defender: &PlayerState) -> i64 {
    let atks: Vec<i64> = attacker.board.iter().filter_map(|b| match b {
        BoardCard::Unit(u) => Some(u.attack.max(0)),
        _ => None,
    }).collect();
    let total: i64 = atks.iter().sum();
    let ward = defender.board.iter().any(|b| matches!(b, BoardCard::Unit(u) if u.has_rt(Rt::Ward) && !u.ambush_active));
    if ward { total - atks.iter().cloned().max().unwrap_or(0) } else { total }
}

pub fn heuristic(e: &Engine, me: i64, w: &Weights) -> f32 {
    let st = &e.state;
    let mine = &st.players[me as usize];
    let theirs = &st.players[(1 - me) as usize];
    let mut v = side_value(mine, w) - side_value(theirs, w);
    if w.threat != 0.0 {
        if board_reach(theirs, mine) >= mine.health {
            v -= w.threat;
        }
        if board_reach(mine, theirs) >= theirs.health {
            v += w.threat;
        }
    }
    v
}

pub struct Heuristic {
    pub w: Weights,
}

impl Evaluator for Heuristic {
    fn eval_batch(&self, items: &[(&Engine, i64)], out: &mut [f32]) {
        for (i, (e, me)) in items.iter().enumerate() {
            // Non-terminal values stay inside [-0.5, 0.5] so a proven win or
            // loss (+-1) always dominates any ordinary board advantage.
            out[i] = 0.5 * (heuristic(e, *me, &self.w) / self.w.scale).tanh();
        }
    }
    fn win_value(&self) -> f32 {
        self.w.win
    }
}

/// Terminal score for `me`, if the game is over.
pub fn terminal_value(e: &Engine, me: i64, win: f32) -> Option<f32> {
    if !e.terminated() {
        return None;
    }
    Some(match e.state.winner {
        None => 0.0,
        Some(w) if w == me => win,
        Some(_) => -win,
    })
}
