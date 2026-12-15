"""Regression tests for the live WON host coverage check."""
import contextlib
import io
import pathlib
import sys
import unittest
from unittest import mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import won_host_coverage as coverage


class CoverageTests(unittest.TestCase):
    def check(self, src, exceptions=""):
        with mock.patch.object(coverage, "source", return_value=coverage.blank(src)):
            output = io.StringIO()
            with contextlib.redirect_stdout(output):
                errors = coverage.check("Op", "events", "host.dispatch", exceptions)
        return errors, output.getvalue()

    def test_dispatch_includes_or_patterns_and_skips_replay_variants(self):
        errors, _ = self.check("""
            pub enum Op { Read = 1, Write, #[cfg(test)] Fake, Old }
            fn dispatch(op: Op, args: [isize; 3]) {
                match op { Op::Read | Op::Write => {}, _ => {} }
            }
        """, "Old")
        self.assertEqual(errors, 0)

    def test_unhandled_operation_cannot_hide_in_replay_or_comments(self):
        errors, out = self.check("""
            pub enum Op { Ready, Refresh }
            fn dispatch(op: Op) {
                // Op::Refresh => 1,
                let message = "} Op::Refresh => 1,";
                match op { Op::Ready => 1, #[cfg(test)] Op::Refresh => 2, _ => 0 }
            }
            fn replay(op: Op) { match op { Op::Refresh => 1, _ => 0 } }
        """)
        self.assertEqual(errors, 1)
        self.assertIn("Op::Refresh has no host arm", out)

    def test_missing_dispatcher_is_an_error(self):
        with self.assertRaisesRegex(ValueError, "missing fn dispatch"):
            self.check("pub enum Op { Old }", "Old")

    def test_exceptions_must_be_current(self):
        errors, out = self.check("""
            pub enum Op { Ready }
            fn dispatch(op: Op) { match op { Op::Ready => 1 } }
        """, "Ready Gone")
        self.assertEqual(errors, 2)
        self.assertIn("Op::Ready no longer needs an exception", out)
        self.assertIn("Op::Gone no longer needs an exception", out)


if __name__ == "__main__":
    unittest.main()
