"""Generate CPython `random.Random` reference vectors for the Rust MT19937 tests."""
import json
import random
import struct
import sys
from pathlib import Path

def case(seed):
    r = random.Random(seed)
    out = {"seed": seed}
    out["u32"] = [r.getrandbits(32) for _ in range(8)]
    out["bits"] = [[k, r.getrandbits(k)] for k in (0, 1, 3, 7, 16, 31, 33, 48, 64)]
    out["randbelow"] = [[n, r._randbelow(n)] for n in (1, 2, 3, 5, 7, 10, 40, 41, 100, 1000, 2**31 + 7)]
    out["randrange"] = [[n, r.randrange(n)] for n in (2, 9, 30)]
    out["randint"] = [[a, b, r.randint(a, b)] for a, b in ((0, 0), (0, 5), (3, 17), (0, 39))]
    seq = list(range(40)); r.shuffle(seq); out["shuffle40"] = seq
    seq = list(range(5)); r.shuffle(seq); out["shuffle5"] = seq
    out["choice"] = [[n, r.choice(range(n))] for n in (1, 2, 6, 13)]
    out["sample"] = [[n, k, r.sample(range(n), k)] for n, k in ((5, 2), (10, 10), (30, 3), (100, 3), (100, 6), (200, 7), (25, 6), (3, 0))]
    out["random_bits"] = [struct.unpack("<Q", struct.pack("<d", r.random()))[0] for _ in range(4)]
    st = r.getstate()
    out["state_version"] = st[0]
    out["state"] = list(st[1])
    return out

seeds = [0, 1, 2, 7, 42, 123456789, 2**32 - 1, 2**32, 2**40 + 12345, 2**63 - 1, 2**64 - 1]
data = {"python": sys.version, "cases": [case(s) for s in seeds]}
target = Path(__file__).resolve().parents[1] / "tests" / "mt_vectors.json"
target.write_text(json.dumps(data), encoding="utf-8")
print("wrote", target, len(seeds), "cases")
