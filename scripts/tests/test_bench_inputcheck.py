import math
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import bench_inputcheck as check  # noqa: E402


def route(text):
    f = tempfile.NamedTemporaryFile("w", suffix=".route", delete=False, encoding="utf-8")
    f.write(text)
    f.close()
    return check.load(f.name)


class InputCheck(unittest.TestCase):
    def test_a_step_holds_until_the_next(self):
        points = route("1.000s stick l 0.5 0\n2.000s stick l 0 0\n")
        self.assertEqual(check.sample(points["left_x"], [0.5, 1.0, 1.5, 2.0, 3.0]), [0.0, 0.5, 0.5, 0.0, 0.0])

    def test_an_identical_replay_has_ratio_one_and_no_error(self):
        text = "0.500s stick l 0.4 0.1\n1.500s stick l -0.8 0\n2.500s trigger r 1\n3.000s stick l 0 0\n"
        rows, _ = check.compare(route(text), route(text))
        for axis in ("left_x", "right_trigger"):
            self.assertAlmostEqual(rows[axis]["ratio"], 1.0)
            self.assertEqual(rows[axis]["max_error"], 0.0)
            self.assertAlmostEqual(rows[axis]["correlation"], 1.0)

    def test_a_weaker_replay_shows_in_the_ratio(self):
        target = route("0.500s stick l 0.8 0\n3.000s stick l 0 0\n")
        read = route("0.500s stick l 0.4 0\n3.000s stick l 0 0\n")
        rows, _ = check.compare(target, read)
        self.assertAlmostEqual(rows["left_x"]["ratio"], 0.5, places=2)
        self.assertAlmostEqual(rows["left_x"]["max_error"], 0.4, places=3)
        self.assertAlmostEqual(rows["left_x"]["correlation"], 1.0)

    def test_an_axis_that_never_moves_has_no_ratio(self):
        rows, _ = check.compare(route("1.000s stick l 0.5 0\n2.000s stick l 0 0\n"), route("1.000s stick l 0.5 0\n2.000s stick l 0 0\n"))
        self.assertTrue(math.isnan(rows["right_x"]["ratio"]))

    def test_a_bad_line_is_named(self):
        with self.assertRaises(SystemExit) as caught:
            route("1.000s stick l oops 0\n")
        self.assertIn("line 1", str(caught.exception))


if __name__ == "__main__":
    unittest.main()
