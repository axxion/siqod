"""Tests of the pure parts of versus.py against a sample with made-up figures: python3 bench/versus/tests/test_versus.py"""
import importlib.util
import json
import os
import unittest

HERE = os.path.dirname(os.path.abspath(__file__))
spec = importlib.util.spec_from_file_location("versus", os.path.join(HERE, "..", "versus.py"))
versus = importlib.util.module_from_spec(spec)
spec.loader.exec_module(versus)


def read(name):
    with open(os.path.join(HERE, name), newline="") as f:
        return f.read()


class VersusTest(unittest.TestCase):
    def test_outputs_equal_ignores_line_ends_and_trailing_space(self):
        self.assertTrue(versus.outputs_equal(b"1 2\r\n3\r\n", b"1 2\n3"))
        self.assertTrue(versus.outputs_equal(b"abc\n\n", b"abc"))
        self.assertFalse(versus.outputs_equal(b"1 2\n3", b"1 2\n4"))
        self.assertFalse(versus.outputs_equal(b"1 2\n3", b"1  2\n3"))
        self.assertEqual(versus.digest(b"x\r\n"), versus.digest(b"x\n"))

    def test_stats(self):
        s = versus.stats([12.0, 10.0, 11.0, 30.0, 10.5])
        self.assertEqual((s["min"], s["median"], s["max"], s["n"]), (10.0, 11.0, 30.0, 5))
        self.assertAlmostEqual(s["spread"], 10.0)
        self.assertEqual(versus.fmt_ratio(None), "-")
        self.assertEqual(versus.fmt_ratio(1.5), "1.50x")

    def test_sample_renders_to_the_recorded_table(self):
        res = json.loads(read("sample_run.json"))
        self.assertEqual(versus.render_markdown(res), read("sample_table.md"))

    def test_table_parser_on_the_recorded_table(self):
        rows = versus.parse_markdown_table(read("sample_table.md"), "## Run time (ms: min / median / spread)")
        res = json.loads(read("sample_run.json"))
        self.assertEqual([r["program"] for r in rows], [r["name"] for r in res["rows"]])
        nbody = next(r for r in rows if r["program"] == "nbody")
        want = next(r for r in res["rows"] if r["name"] == "nbody")
        self.assertEqual(nbody["output"], "equal")
        self.assertEqual(nbody["Siqod/Rust min"], "%.2fx" % want["ratio"]["rust_min"])
        self.assertEqual(nbody["Siqod"], versus.fmt_time(want["time"]["siq"]))
        self.assertEqual(versus.parse_markdown_table("no table here"), [])
        mem = versus.parse_markdown_table(read("sample_table.md"), "## Peak memory (MiB, one process, median of the rounds)")
        self.assertEqual(len(mem), len(res["rows"]))

    def test_invalid_row_is_not_timed(self):
        res = json.loads(read("sample_run.json"))
        r = res["rows"][0]
        r["status"]["rust"] = "invalid"
        r["time"].pop("rust")
        r["ratio"] = {}
        text = versus.render_markdown(res)
        row = versus.parse_markdown_table(text, "## Run time (ms: min / median / spread)")[0]
        self.assertEqual(row["Rust"], "INVALID")
        self.assertTrue(row["output"].startswith("DIFFERENT"))
        self.assertIn("(Rust)", text)

    def test_sir_helpers(self):
        sir = "fn step -> () {\nb0():\n  v1: Int = builtin List.set(v0)\n  v2: Int = call f(v1)\n  return v2\n}\nfn main -> () {\n}\n"
        block = versus.sir_block(sir, "step")
        self.assertEqual(len(block), 6)
        self.assertEqual(dict(versus.op_histogram(block))["List.set"], 1)
        self.assertEqual(versus.sir_block(sir, "nothing"), [])
        loop = ["fn f -> () {", "b0():", "  jump b1(v0)", "b1(v1: Int):", "  v2: Int = builtin List.set(v1)", "  branch v2, b1(v2), b2()", "b2():", "  v9: Int = call show(v2)", "}"]
        self.assertEqual(versus.loop_lines(loop), loop[3:6])
        self.assertIn("List.set", versus.hot_window(loop, 2)[0] + versus.hot_window(loop, 2)[1])


if __name__ == "__main__":
    unittest.main()
