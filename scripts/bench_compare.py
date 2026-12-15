"""Compare two folders of benchmark runs (`bench-*.json` with their `.csv`).

    python -B scripts/bench_compare.py A_DIR B_DIR [--out report.json]

A run is left out when it was cut short, when pipelines were compiling in it,
or when its draws per second are far from the other runs of its side. Runs
with different settings are not compared at all.
"""

import argparse
import csv
import json
from pathlib import Path
import random
import statistics
import sys

MAX_DISTANCE = 0.25
BOOTSTRAPS = 2000


def load_run(json_path):
    """The run's summary with its per second rows from the sibling csv."""
    path = Path(json_path)
    run = json.loads(path.read_text(encoding="utf-8"))
    run["path"] = path.name
    rows = []
    with path.with_suffix(".csv").open(newline="", encoding="utf-8") as f:
        for row in csv.DictReader(f):
            rows.append({
                "second": int(row["second"]),
                "frames": int(row["frames"]),
                "avg_ms": float(row["avg_ms"]),
                "worst_ms": float(row["worst_ms"]),
                "prep_ms": float(row["prep_ms"]),
                "draws": int(row["draws"]),
                "hitches": int(row["hitches"]),
            })
    run["rows"] = rows
    return run


def settings_differ(a, b):
    """The settings whose values differ between two runs."""
    sa, sb = a.get("settings", {}), b.get("settings", {})
    return sorted(k for k in set(sa) | set(sb) if sa.get(k) != sb.get(k))


def fingerprint_distance(a_rows, b_rows):
    """Median relative difference of draws per second over the common seconds."""
    by_second = {r["second"]: r["draws"] for r in b_rows}
    gaps = []
    for r in a_rows:
        other = by_second.get(r["second"])
        if other is None or max(r["draws"], other) == 0:
            continue
        gaps.append(abs(r["draws"] - other) / max(r["draws"], other))
    return statistics.median(gaps) if gaps else 1.0


def _center(runs):
    """The run closest to all the others."""
    return min(runs, key=lambda r: sum(fingerprint_distance(r["rows"], o["rows"]) for o in runs))


def _side(name, runs, max_distance, excluded):
    kept = []
    for r in runs:
        if not r.get("complete", False):
            excluded.append({"path": r["path"], "reason": "the run was cut short"})
        elif r.get("making_frames", 0) > 0:
            excluded.append({"path": r["path"], "reason": "pipelines were compiling during the run"})
        else:
            kept.append(r)
    center = None
    if len(kept) >= 3:
        center = _center(kept)
        still = []
        for r in kept:
            if r is center or fingerprint_distance(center["rows"], r["rows"]) <= max_distance:
                still.append(r)
            else:
                excluded.append({"path": r["path"], "reason": "the scene differs from the other runs (draws per second)"})
        kept = still
    elif kept:
        center = kept[0]
    return kept, center


def _bootstrap(a, b):
    rng = random.Random(1)
    diffs = sorted(
        statistics.median(rng.choice(b) for _ in b) - statistics.median(rng.choice(a) for _ in a)
        for _ in range(BOOTSTRAPS)
    )
    return [diffs[int(0.025 * BOOTSTRAPS)], diffs[int(0.975 * BOOTSTRAPS) - 1]]


def compare(a_runs, b_runs, max_distance=MAX_DISTANCE):
    everyone = list(a_runs) + list(b_runs)
    if not everyone:
        return {"error": "no runs"}
    differ = sorted({k for r in everyone for k in settings_differ(everyone[0], r)})
    if differ:
        return {"refused": differ}
    excluded = []
    a_kept, a_center = _side("a", a_runs, max_distance, excluded)
    b_kept, b_center = _side("b", b_runs, max_distance, excluded)
    report = {"excluded": excluded, "warnings": []}
    if not a_kept or not b_kept:
        report["error"] = "a side has no usable run"
        return report
    a_fps = [r["avg_fps"] for r in a_kept]
    b_fps = [r["avg_fps"] for r in b_kept]
    for key, fps in (("a", a_fps), ("b", b_fps)):
        report[key] = {"runs": len(fps), "median_avg_fps": statistics.median(fps), "spread_fps": max(fps) - min(fps)}
    report["difference_fps"] = report["b"]["median_avg_fps"] - report["a"]["median_avg_fps"]
    report["interval"] = _bootstrap(a_fps, b_fps)
    if fingerprint_distance(a_center["rows"], b_center["rows"]) > max_distance:
        report["warnings"].append("the two sides saw different scenes (draws per second)")
    return report


def _runs(folder):
    return [load_run(p) for p in sorted(Path(folder).glob("bench-*.json"))]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("a_dir")
    parser.add_argument("b_dir")
    parser.add_argument("--out")
    args = parser.parse_args(argv)
    report = compare(_runs(args.a_dir), _runs(args.b_dir))
    if args.out:
        Path(args.out).write_text(json.dumps(report, indent=2), encoding="utf-8")
    if "refused" in report:
        print("refused, the settings differ:", ", ".join(report["refused"]))
        return 2
    if "error" in report:
        print("error:", report["error"])
        return 2
    for key in ("a", "b"):
        s = report[key]
        print(f"{key.upper()}: {s['runs']} runs, median {s['median_avg_fps']:.1f} fps, spread {s['spread_fps']:.1f}")
    low, high = report["interval"]
    print(f"B minus A: {report['difference_fps']:+.1f} fps (95 % interval {low:+.1f} to {high:+.1f})")
    for e in report["excluded"]:
        print(f"left out: {e['path']}: {e['reason']}")
    for w in report["warnings"]:
        print("warning:", w)
    return 0


if __name__ == "__main__":
    sys.exit(main())
