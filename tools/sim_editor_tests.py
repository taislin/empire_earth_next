"""Regression tests for the scripted editor's cross-platform comparison."""
import pathlib
import sys
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from sim_editor import digest_lines


class EditorDigestTests(unittest.TestCase):
    def test_report_accepts_native_line_endings_only(self):
        report = "step 1450 trigreport setup\n  result 0\n  | name \n  | \n"
        windows = report.replace("name \n  | \n", "name <CR>\n  | <CR>\n")
        self.assertEqual(digest_lines(report), digest_lines(windows))
        self.assertEqual(digest_lines(report)[-2:], ["  | name <CR>", "  | <CR>"])
        for replacement in ["name", "name <CR><CR>", "name <no LF>", "other "]:
            self.assertNotEqual(digest_lines(report), digest_lines(report.replace("name ", replacement)))

    def test_nan_exception_is_specific_to_the_hidden_effect_label(self):
        label = "  label12 mode=0 '-nan(ind)'"
        output = "step 1208 ui e\n" + label
        self.assertEqual(digest_lines(output)[-1], "  label12 mode=0 '-nan'")
        for other in ("  label12 mode=1 '-nan(ind)'", "  label11 mode=0 '-nan(ind)'",
                      "  label12 mode=0 'nan(ind)'", "  label12 mode=0 '0'"):
            self.assertEqual(digest_lines("step 1208 ui e\n" + other)[-1], other)

    def test_other_records_are_exact(self):
        output = ("step 1449 trigreport\nstep 1451 sm export\n  | value<CR>\n"
                  "step 1452 ui c\n  label12 mode=0 '-nan(ind)'\n"
                  "  c18 UIComboBox id=0x6a n=13\n  player 2 caps=1234\n")
        self.assertEqual(digest_lines(output), output.splitlines())


if __name__ == "__main__":
    unittest.main()
