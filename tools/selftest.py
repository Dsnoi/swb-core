"""Smoke test of the pyo3 API (Game + BatchEnv) and clone independence."""
import json
import sys
from pathlib import Path

import numpy as np

CORE = Path(__file__).resolve().parents[1]
sys.path.insert(0, str(CORE / "python"))
import swb_core  # noqa: E402

swb_core.load_bundle(str(CORE / "data/bundle.json"))
decks = json.loads((CORE / "data/decks/fixtures.json").read_text(encoding="utf-8"))
a, b = decks[0], decks[1]
g = swb_core.Game(a["card_ids"], a["class_id"], b["card_ids"], b["class_id"], 7)
g.reset(7)
rng = np.random.default_rng(1)
for _ in range(40):
    legal = g.legal_actions()
    g.step(int(rng.choice(legal)))
h = g.clone_game()
assert h.fingerprint() == g.fingerprint()
legal = h.legal_actions()
h.step(legal[-1])
assert h.fingerprint() != g.fingerprint(), "clone must not alias the original"
obs = np.frombuffer(g.observation(), dtype=np.uint8)
assert obs.shape == (swb_core.OBS_SIZE,)
assert swb_core.OBS_VERSION == swb_core.obs_version() == 2 and swb_core.OBS_SIZE == 896
assert obs[296] == swb_core.OBS_VERSION, "byte 296 carries the layout version"
env = swb_core.BatchEnv([(a["card_ids"], a["class_id"], b["card_ids"], b["class_id"])] * 8, list(range(1, 9)), 4)
o, m = env.reset()
assert o.dtype == np.uint8 and o.size == 8 * swb_core.OBS_SIZE and m.size == 8 * swb_core.ACTION_SIZE
for _ in range(500):
    mm = m.reshape(8, swb_core.ACTION_SIZE)
    acts = np.array([int(rng.choice(np.flatnonzero(row))) for row in mm], dtype=np.int64)
    o, m, r, d, p = env.step(acts)
assert max(bytes(env.errors())) == 0, env.errors()
print("selftest ok; episodes finished:", env.episodes())
