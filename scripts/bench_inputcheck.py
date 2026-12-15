"""Check a replay's pad input against the route that was played.

    python -B scripts/bench_inputcheck.py capital.route benchmark-results/bench-<unix>.read.route

A replay writes `bench-<unix>.read.route`: what the title read from the pad
during the run, in the route's own format. This lines both up in time (a
step holds until the next one) and prints, per axis, how far the replay
reached compared with the recording. A ratio near 1 and a small error mean
the replay fed the title what was recorded; a ratio well below 1 says the
input got weaker on its way.
"""

import argparse
from bisect import bisect_right
import math
from pathlib import Path
import sys

AXES = ("left_x", "left_y", "right_x", "right_y", "left_trigger", "right_trigger")
RATE = 100  # samples per second
WINDOW = 10  # seconds per row of the window table


def load(path):
    """Per axis: sorted (seconds, value) points. A missing axis holds 0."""
    points = {axis: [(0.0, 0.0)] for axis in AXES}
    for number, line in enumerate(Path(path).read_text(encoding="utf-8").splitlines(), 1):
        line = line.split("#")[0].split()
        if not line:
            continue
        try:
            seconds = float(line[0].removesuffix("s"))
            if line[1] == "stick":
                side = "left" if line[2].lower() == "l" else "right"
                points[side + "_x"].append((seconds, float(line[3])))
                points[side + "_y"].append((seconds, float(line[4])))
            elif line[1] == "trigger":
                side = "left" if line[2].lower() == "l" else "right"
                points[side + "_trigger"].append((seconds, float(line[3])))
        except (ValueError, IndexError):
            raise SystemExit(f"{path}: line {number} is not a step")
    for axis in AXES:
        points[axis].sort(key=lambda p: p[0])
    return points


def sample(points, seconds):
    """Value held at `seconds`: the last step at or before it."""
    times = [p[0] for p in points]
    return [points[max(bisect_right(times, s) - 1, 0)][1] for s in seconds]


def duration(points):
    return max(p[0] for axis in AXES for p in points[axis])


def correlation(a, b):
    ma, mb = sum(a) / len(a), sum(b) / len(b)
    va = sum((x - ma) ** 2 for x in a)
    vb = sum((y - mb) ** 2 for y in b)
    if va == 0 or vb == 0:
        return float("nan")
    return sum((x - ma) * (y - mb) for x, y in zip(a, b)) / math.sqrt(va * vb)


def compare(target, read, length=None):
    """Per axis: mean |target|, mean |read|, their ratio, mean and max error, correlation."""
    length = length or min(duration(target), duration(read))
    seconds = [i / RATE for i in range(int(length * RATE))]
    rows = {}
    for axis in AXES:
        t, r = sample(target[axis], seconds), sample(read[axis], seconds)
        mt = sum(map(abs, t)) / len(t)
        mr = sum(map(abs, r)) / len(r)
        err = [abs(x - y) for x, y in zip(t, r)]
        rows[axis] = {
            "target": mt,
            "read": mr,
            "ratio": mr / mt if mt > 1e-9 else float("nan"),
            "mean_error": sum(err) / len(err),
            "max_error": max(err),
            "correlation": correlation(t, r),
        }
    return rows, length


def windows(target, read, axis, length):
    """Mean |value| of one axis per `WINDOW` seconds, target against read."""
    out = []
    start = 0
    while start < length:
        end = min(start + WINDOW, length)
        seconds = [s / RATE for s in range(int(start * RATE), int(end * RATE))]
        t, r = sample(target[axis], seconds), sample(read[axis], seconds)
        out.append((start, end, sum(map(abs, t)) / len(t), sum(map(abs, r)) / len(r)))
        start = end
    return out


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    parser.add_argument("route", help="the route that was played")
    parser.add_argument("read", help="bench-<unix>.read.route from the run")
    args = parser.parse_args(argv)
    target, read = load(args.route), load(args.read)
    rows, length = compare(target, read)
    print(f"compared {length:.1f} s at {RATE} Hz (route {duration(target):.1f} s, read-back {duration(read):.1f} s)")
    print(f"{'axis':<14}{'target':>8}{'read':>8}{'ratio':>7}{'mean err':>10}{'max err':>9}{'corr':>7}")
    for axis, v in rows.items():
        print(f"{axis:<14}{v['target']:8.3f}{v['read']:8.3f}{v['ratio']:7.2f}{v['mean_error']:10.3f}"
              f"{v['max_error']:9.3f}{v['correlation']:7.2f}")
    print("\nleft_x (steering) per window: mean |target| / mean |read|")
    for start, end, t, r in windows(target, read, "left_x", length):
        print(f"  {start:5.0f}-{end:<5.0f} s  {t:6.3f}  {r:6.3f}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
