"""Fast, offline tests of the complexity gate: python3 tools/complexity/test_check.py."""

from pathlib import Path
import contextlib
import io
import json
import tempfile
import unittest

import check


def space(kind, name, line, own, inner=()):
    """One space as rust-code-analysis-cli writes it: its sum is of itself
    and of everything inside it."""
    whole = own + sum(s["metrics"]["cyclomatic"]["sum"] for s in inner)
    return {
        "kind": kind,
        "name": name,
        "start_line": line,
        "spaces": list(inner),
        "metrics": {"cyclomatic": {"sum": float(whole)}},
    }


def unit(path, *inner):
    return space("unit", path, 1, 1, inner)


class Functions(unittest.TestCase):
    def test_a_function_is_measured_without_what_is_inside_it_which_is_measured_for_itself(self):
        closure = space("function", "<anonymous>", 12, 7)
        method = space("function", "read", 10, 4, [closure])
        found = list(check.functions(unit("src/a.rs", space("impl", "Reader", 8, 1, [method]))))
        self.assertEqual(
            found,
            [
                check.Function("src/a.rs", 10, "Reader::read", 4),
                check.Function("src/a.rs", 12, "Reader::read::{closure}", 7),
            ],
        )

    def test_every_file_of_a_directory_is_read_and_the_most_tangled_comes_first(self):
        with tempfile.TemporaryDirectory() as directory:
            for name, own in (("src/a.rs", 2), ("src/deep/b.rs", 9)):
                written = Path(directory, name + ".json")
                written.parent.mkdir(parents=True, exist_ok=True)
                written.write_text(json.dumps(unit(name, space("function", "f", 3, own))))
            self.assertEqual([(f.path, f.complexity) for f in check.measured(directory)], [("src/deep/b.rs", 9), ("src/a.rs", 2)])


class TheCeiling(unittest.TestCase):
    def found(self, *complexities):
        return [check.Function("src/a.rs", 10 * (i + 1), f"f{i}", n) for i, n in enumerate(complexities)]

    def test_a_function_at_the_ceiling_passes_and_one_over_it_does_not(self):
        self.assertEqual(check.check(self.found(20), []), ([], [], []))
        wrong, let_be, stale = check.check(self.found(20, 21), [])
        self.assertEqual((wrong, let_be, stale), ([check.Function("src/a.rs", 20, "f1", 21)], [], []))

    def test_one_that_is_listed_is_let_be_and_said_to_be(self):
        found = self.found(500, 3)
        wrong, let_be, stale = check.check(found, [check.Entry("src/a.rs", "f0", "a match over everything")])
        self.assertEqual((wrong, let_be, stale), ([], found[:1], []))
        # The same name in another file is another function.
        elsewhere = check.Function("src/b.rs", 5, "f0", 25)
        wrong, _, _ = check.check(found + [elsewhere], [check.Entry("src/a.rs", "f0", "a match over everything")])
        self.assertEqual(wrong, [elsewhere])

    def test_an_entry_with_nothing_left_to_excuse_fails(self):
        _, _, stale = check.check(self.found(3), [check.Entry("src/a.rs", "renamed", "was large")])
        self.assertEqual(stale, ["src/a.rs renamed: no function is called that there"])
        _, _, stale = check.check(self.found(20), [check.Entry("src/a.rs", "f0", "was large")])
        self.assertEqual(stale, ["src/a.rs f0: at 20 it is within the ceiling"])

    def test_what_fails_and_what_passes_is_the_exit_status(self):
        with tempfile.TemporaryDirectory() as directory:
            Path(directory, "a.rs.json").write_text(json.dumps(unit("src/a.rs", space("function", "f", 3, 21))))
            none, listed = Path(directory, "none.toml"), Path(directory, "listed.toml")
            none.write_text("")
            listed.write_text('[[exempt]]\npath = "src/a.rs"\nname = "f"\nwhy = "it is what it is"\n')

            def status(*args):
                # What it says is for whoever runs it, not for here.
                with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                    return check.main(list(args))

            self.assertEqual(status("--exempt", str(none), directory), 1)
            self.assertEqual(status("--exempt", str(listed), directory), 0)
            self.assertEqual(status("--exempt", str(none), "--ceiling", "21", directory), 0)
            self.assertEqual(status("--exempt", str(listed), "--ceiling", "21", directory), 1, "nothing to excuse")
            self.assertEqual(status("--exempt", str(none), str(Path(directory, "nowhere"))), 2)


class TheList(unittest.TestCase):
    def read(self, text):
        with tempfile.TemporaryDirectory() as directory:
            path = Path(directory, "exempt.toml")
            path.write_text(text)
            return check.exempt(path)

    def test_an_entry_is_a_path_a_name_and_a_why(self):
        entry = '[[exempt]]\npath = "src/a.rs"\nname = "f"\nwhy = "a match over everything"\n'
        self.assertEqual(self.read(entry), [check.Entry("src/a.rs", "f", "a match over everything")])
        for wrong in (
            '[[exempt]]\npath = "src/a.rs"\nname = "f"\n',
            '[[exempt]]\npath = "src/a.rs"\nname = "f"\nwhy = ""\n',
            '[[exempt]]\npath = "src/a.rs"\nwhy = "large"\n',
            '[[exempt]]\npath = "src/a.rs"\nname = "f"\nwhy = "large"\nceiling = 40\n',
            entry + entry,
        ):
            with self.assertRaises(ValueError, msg=wrong):
                self.read(wrong)

    def test_the_list_in_the_tree_reads_and_names_files_that_are_there(self):
        for entry in check.exempt(check.EXEMPT):
            self.assertTrue(Path(check.EXEMPT.parents[2], entry.path).is_file(), entry.path)


if __name__ == "__main__":
    unittest.main()
