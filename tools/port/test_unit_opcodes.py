import contextlib
import io
import pathlib
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from unit_opcodes import main, sites


class OpcodeSites(unittest.TestCase):
    def test_check_fails_only_for_selected_sites(self):
        files = [("ee_sim", "ee_sim/src/units/a.rs", "h.read(EE_UNITS_ACT_MOVE);")]
        out = io.StringIO()
        with patch("unit_opcodes.census.worktree_files", return_value=files), contextlib.redirect_stdout(out):
            self.assertEqual(main(["--check", "UC"]), 0)
            self.assertEqual(main(["--check"]), 1)
            self.assertEqual(main([]), 0)
        self.assertIn("crates/ee_sim/src/units/a.rs:1: EE_UNITS_ACT_MOVE", out.getvalue())

    def test_dispatch_keeps_selectors_and_excludes_sentinels(self):
        name = "ee_sim/src/units/fixture.rs"
        source = """x.map_or(EE_UNITS_PLAYER_TECH_NONE, f);
        x.unwrap_or(EE_UNITS_WAYPOINTS_NONE);
        host.start_action(EE_UNITS_ACTION_IDLE);
        host.change(EE_UNITS_ACTION_BASE, class);"""
        files = [("ee_sim", name, source)]
        self.assertEqual(len(list(sites(files))), 4)
        self.assertEqual(list(sites(files, dispatch=True)), [("ACTION", name, 4, "EE_UNITS_ACTION_BASE")])

    def test_arguments_and_locations(self):
        name = "ee_sim/src/units/a.rs"
        text = '''h.op(EE_UNITS_UC_FIRST, 0);
        h.read(
            crate::ops::EE_UNITS_ACT_SECOND);
        // skipped(EE_UNITS_ACT_COMMENT)
        /* skipped(EE_UNITS_ACT_COMMENT) */
        let s = "skipped(EE_UNITS_UC_TEXT)";
        match k { EE_UNITS_UC_FIRST => (), _ => () }
        #[cfg(test)]
        mod tests { fn foo() { h.op(EE_UNITS_ACT_TEST); } }
        '''
        files = [("ee_sim", name, text), ("ee_sim", name.replace("a.rs", "a_tests.rs"), text),
                 ("ee_sim", name.replace("units", "other"), text)]
        self.assertEqual(list(sites(files)), [
            ("UC", name, 1, "EE_UNITS_UC_FIRST"),
            ("ACT", name, 3, "EE_UNITS_ACT_SECOND"),
        ])
        self.assertEqual(list(sites(files, arms=True)), [("UC", name, 7, "EE_UNITS_UC_FIRST")])


if __name__ == "__main__":
    unittest.main()
