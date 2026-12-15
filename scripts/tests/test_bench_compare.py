"""Synthetic tests of the benchmark compare tool. Run from the checkout with unittest."""

from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import bench_compare


def make_run(avg_fps, draws=4000, complete=True, making=0, settings=None, name="run"):
    return {
        "path": name,
        "complete": complete,
        "avg_fps": avg_fps,
        "making_frames": making,
        "settings": settings if settings is not None else {"frame_rate_cap": "40"},
        "rows": [{"second": s, "draws": draws} for s in range(10)],
    }


class CompareTests(unittest.TestCase):
    def test_settings_that_differ_refuse_the_comparison(self):
        a = [make_run(100, settings={"frame_rate_cap": "40"})]
        b = [make_run(100, settings={"frame_rate_cap": "60"})]
        self.assertEqual(bench_compare.settings_differ(a[0], b[0]), ["frame_rate_cap"])
        report = bench_compare.compare(a, b)
        self.assertEqual(report["refused"], ["frame_rate_cap"])
        self.assertNotIn("difference_fps", report)

    def test_incomplete_runs_are_excluded(self):
        a = [make_run(100), make_run(100, complete=False, name="cut")]
        report = bench_compare.compare(a, [make_run(100)])
        self.assertEqual([e["path"] for e in report["excluded"]], ["cut"])
        self.assertEqual(report["a"]["runs"], 1)

    def test_runs_with_compiling_pipelines_are_excluded(self):
        a = [make_run(100), make_run(100, making=12, name="compiling")]
        report = bench_compare.compare(a, [make_run(100)])
        self.assertEqual(report["excluded"][0]["path"], "compiling")
        self.assertIn("pipelines", report["excluded"][0]["reason"])

    def test_a_run_far_from_the_others_in_draws_is_excluded(self):
        a = [make_run(100, name="a1"), make_run(100, name="a2"), make_run(100, name="a3"), make_run(100, draws=8000, name="odd")]
        report = bench_compare.compare(a, [make_run(100)])
        self.assertEqual([e["path"] for e in report["excluded"]], ["odd"])
        self.assertIn("scene", report["excluded"][0]["reason"])

    def test_two_runs_of_the_same_numbers_give_zero_difference(self):
        a = [make_run(100), make_run(101), make_run(99)]
        b = [make_run(100), make_run(101), make_run(99)]
        report = bench_compare.compare(a, b)
        self.assertEqual(report["difference_fps"], 0.0)
        self.assertEqual(report["a"]["spread_fps"], 2)

    def test_difference_and_interval_for_a_known_shift(self):
        a = [make_run(100), make_run(101), make_run(99)]
        b = [make_run(105), make_run(106), make_run(104)]
        report = bench_compare.compare(a, b)
        self.assertEqual(report["difference_fps"], 5.0)
        low, high = report["interval"]
        self.assertLessEqual(low, 5.0)
        self.assertGreaterEqual(high, 5.0)

    def test_fingerprint_distance_is_the_median_relative_difference(self):
        a = [{"second": s, "draws": 4000} for s in range(4)]
        b = [{"second": s, "draws": 5000} for s in range(4)]
        self.assertAlmostEqual(bench_compare.fingerprint_distance(a, b), 0.2)
        self.assertEqual(bench_compare.fingerprint_distance(a, []), 1.0)


class FileTests(unittest.TestCase):
    def write_run(self, folder, stamp, avg_fps):
        data = {"label": "capital", "complete": True, "avg_fps": avg_fps, "making_frames": 0,
                "settings": {"frame_rate_cap": "40"}}
        (folder / f"bench-{stamp}.json").write_text(json.dumps(data))
        (folder / f"bench-{stamp}.csv").write_text(
            "second,frames,avg_ms,worst_ms,prep_ms,draws,hitches\n0,60,16.667,20.0,8.0,4000,0\n1,60,16.667,20.0,8.0,4010,0\n"
        )

    def test_load_run_reads_the_json_and_the_csv(self):
        with tempfile.TemporaryDirectory() as tmp:
            self.write_run(Path(tmp), 1, 100.0)
            run = bench_compare.load_run(str(Path(tmp) / "bench-1.json"))
        self.assertEqual(run["avg_fps"], 100.0)
        self.assertEqual([r["draws"] for r in run["rows"]], [4000, 4010])

    def test_cli_writes_a_report(self):
        with tempfile.TemporaryDirectory() as tmp:
            a, b, out = Path(tmp, "a"), Path(tmp, "b"), Path(tmp, "report.json")
            a.mkdir()
            b.mkdir()
            for i, fps in enumerate((100.0, 101.0)):
                self.write_run(a, i, fps)
                self.write_run(b, i, fps + 5)
            with redirect_stdout(io.StringIO()):
                code = bench_compare.main([str(a), str(b), "--out", str(out)])
            report = json.loads(out.read_text())
        self.assertEqual(code, 0)
        self.assertEqual(report["difference_fps"], 5.0)


if __name__ == "__main__":
    unittest.main()
