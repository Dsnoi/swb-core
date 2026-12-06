//! Single-thread throughput / clone benchmark on the QR fixture decks.
//! cargo run --release --offline --example bench -- data/bundle.json data/decks/fixtures.json [games]
use std::time::Instant;

#[cfg(windows)]
fn thread_cpu_secs() -> f64 {
    #[repr(C)]
    #[derive(Default, Clone, Copy)]
    struct FileTime {
        lo: u32,
        hi: u32,
    }
    extern "system" {
        fn GetCurrentThread() -> isize;
        fn GetThreadTimes(h: isize, c: *mut FileTime, e: *mut FileTime, k: *mut FileTime, u: *mut FileTime) -> i32;
    }
    let (mut c, mut e, mut k, mut u) = (FileTime::default(), FileTime::default(), FileTime::default(), FileTime::default());
    unsafe {
        GetThreadTimes(GetCurrentThread(), &mut c, &mut e, &mut k, &mut u);
    }
    let t = |f: FileTime| ((f.hi as u64) << 32 | f.lo as u64) as f64 * 1e-7;
    t(k) + t(u)
}
#[cfg(not(windows))]
fn thread_cpu_secs() -> f64 {
    0.0
}

use swb_core::bundle::load_bundle;
use swb_core::env::{self, Env, ACTION_SIZE};
use swb_core::mt::Mt19937;

fn main() {
    let args: Vec<String> = std::env::args().collect();
    let bundle = args.get(1).expect("bundle path");
    let decks_path = args.get(2).expect("decks path");
    let games: usize = args.get(3).map(|s| s.parse().unwrap()).unwrap_or(2000);
    env::install_quiet_panic_hook();
    load_bundle(bundle).unwrap();
    let decks: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(decks_path).unwrap()).unwrap();
    let decks: Vec<(i64, Vec<i64>)> = decks
        .as_array()
        .unwrap()
        .iter()
        .map(|d| (d["class_id"].as_i64().unwrap(), d["card_ids"].as_array().unwrap().iter().map(|x| x.as_i64().unwrap()).collect()))
        .collect();
    let mut policy = Mt19937::new(12345);
    let mut steps: u64 = 0;
    let mut errors = 0;
    let mut clone_ns: u128 = 0;
    let mut clones: u64 = 0;
    let mut fp_bytes = 0usize;
    let mut mask_ns: u128 = 0;
    let t0 = Instant::now();
    let cpu0 = thread_cpu_secs();
    for g in 0..games {
        let a = &decks[g % decks.len()];
        let b = &decks[(g / decks.len() + g + 1) % decks.len()];
        let mut e = Env::new(env::deck_from_ids(&a.1).unwrap(), a.0, env::deck_from_ids(&b.1).unwrap(), b.0, g as u64);
        if e.reset(g as u64).is_err() {
            errors += 1;
            continue;
        }
        loop {
            if e.core.terminated() || e.truncated {
                break;
            }
            let tm = Instant::now();
            let m = e.action_mask().unwrap();
            mask_ns += tm.elapsed().as_nanos();
            let legal: Vec<usize> = (0..ACTION_SIZE).filter(|&i| m[i]).collect();
            if legal.is_empty() {
                break;
            }
            let act = legal[policy.choice_index(legal.len())];
            if steps % 64 == 0 {
                let c0 = Instant::now();
                let c = std::hint::black_box(e.clone());
                clone_ns += c0.elapsed().as_nanos();
                clones += 1;
                drop(c);
            }
            match e.step(act) {
                Ok(_) => steps += 1,
                Err(err) => {
                    errors += 1;
                    if errors < 5 {
                        eprintln!("game {g}: {err}");
                    }
                    break;
                }
            }
        }
        if g == 0 {
            fp_bytes = swb_core::fingerprint::Fp { e: &e.core }.fingerprint().to_string().len();
        }
    }
    let dt = t0.elapsed().as_secs_f64();
    let cpu = thread_cpu_secs() - cpu0;
    // clone cost by repeated cloning of one mid-game state (CPU time)
    let a = &decks[0];
    let b = &decks[1];
    let mut e = Env::new(env::deck_from_ids(&a.1).unwrap(), a.0, env::deck_from_ids(&b.1).unwrap(), b.0, 99);
    e.reset(99).unwrap();
    for _ in 0..60 {
        let m = e.action_mask().unwrap();
        let legal: Vec<usize> = (0..ACTION_SIZE).filter(|&i| m[i]).collect();
        if e.core.terminated() || legal.is_empty() {
            break;
        }
        let act = legal[policy.choice_index(legal.len())];
        e.step(act).unwrap();
    }
    let reps = 200_000;
    let c0 = thread_cpu_secs();
    for _ in 0..reps {
        std::hint::black_box(e.clone());
    }
    let clone_cpu_us = (thread_cpu_secs() - c0) * 1e6 / reps as f64;
    println!(
        "games={games} steps={steps} errors={errors} wall_secs={dt:.3} cpu_secs={cpu:.3} steps_per_wall_sec={:.0} steps_per_cpu_sec={:.0} cpu_us_per_step={:.2} clone_wall_us={:.2} (n={clones}) clone_cpu_us={clone_cpu_us:.2} (turn {}) fp_bytes={fp_bytes}",
        steps as f64 / dt,
        steps as f64 / cpu,
        cpu * 1e6 / steps as f64,
        clone_ns as f64 / clones.max(1) as f64 / 1000.0,
        e.core.turn()
    );
    println!("mask_us_per_step={:.2}", mask_ns as f64 / steps as f64 / 1000.0);
}
