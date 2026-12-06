"""BatchEnv throughput: random legal actions over N fixture-deck games, using
the zero-allocation `step_into` path with preallocated buffers.

    python -B tools/batch_bench.py --envs 1024 --threads 16 --steps 300
"""

from __future__ import annotations

import argparse
import json
import sys
import time
from pathlib import Path

import numpy as np

CORE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(CORE / "python"))

import swb_core  # noqa: E402

BUNDLE = CORE / "data" / "bundle.json"
DECKS = CORE / "data" / "decks" / "fixtures.json"


def main() -> None:
    ap = argparse.ArgumentParser()
    ap.add_argument("--envs", type=int, default=1024)
    ap.add_argument("--threads", type=int, default=16)
    ap.add_argument("--steps", type=int, default=300)
    args = ap.parse_args()
    swb_core.load_bundle(str(BUNDLE))
    decks = json.loads(DECKS.read_text(encoding="utf-8"))
    n = args.envs
    pairs, seeds = [], []
    for i in range(n):
        a = decks[i % len(decks)]
        b = decks[(i * 3 + 1) % len(decks)]
        pairs.append((a["card_ids"], a["class_id"], b["card_ids"], b["class_id"]))
        seeds.append(i + 1)
    env = swb_core.BatchEnv(pairs, seeds, args.threads)
    obs = np.zeros(n * swb_core.OBS_SIZE, dtype=np.uint8)
    mask = np.zeros(n * swb_core.ACTION_SIZE, dtype=np.uint8)
    rew = np.zeros(n, dtype=np.float32)
    done = np.zeros(n, dtype=np.uint8)
    dp = np.zeros(n, dtype=np.uint8)
    env.reset_into(obs, mask)
    m2 = mask.reshape(n, swb_core.ACTION_SIZE)
    rng = np.random.default_rng(0)
    # random priorities (1..255) per action; argmax over legal ones = random legal action
    tables = [rng.integers(1, 256, size=m2.shape, dtype=np.uint8) for _ in range(8)]
    actions = np.zeros(n, dtype=np.int64)
    finished = 0
    engine_s = 0.0
    t0 = time.perf_counter()
    for k in range(args.steps):
        np.argmax(m2 * tables[k % 8], axis=1, out=actions)
        t1 = time.perf_counter()
        env.step_into(actions, obs, mask, rew, done, dp)
        engine_s += time.perf_counter() - t1
        finished += int(done.sum())
    dt = time.perf_counter() - t0
    total = n * args.steps
    errs = np.bincount(np.frombuffer(bytes(env.errors()), dtype=np.uint8).astype(np.int64), minlength=4)
    print(json.dumps({
        "envs": n,
        "threads": env.threads,
        "steps": total,
        "seconds": round(dt, 3),
        "steps_per_sec": round(total / dt),
        "engine_steps_per_sec": round(total / engine_s),
        "episodes_finished": finished,
        "error_codes_last_step": errs.tolist(),
        "obs_size": swb_core.OBS_SIZE,
    }))


if __name__ == "__main__":
    main()
