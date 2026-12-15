import contextlib
import io
import pathlib
import sys
import unittest
from unittest.mock import patch

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
from dispatch_sites import main, routing_counts, sites


class DispatchSites(unittest.TestCase):
    def test_routing_counts_ignore_comments_strings_and_tests(self):
        source = """pub enum WorldOp {
    // Deleted,
    Run(u32),
    Stop,
}
fn run() -> i64 { call(WorldOp::Run(1)) }
const NOTE: &str = "WorldOp::Run -> i64";
#[cfg(test)]
fn check() -> i64 { call(WorldOp::Stop) }"""
        counts = routing_counts([("ee_sim", "ee_sim/src/scenario/world_route.rs", source)])
        self.assertEqual(counts["WorldOp variants"], 2)
        self.assertEqual(counts["WorldOp references"], 1)
        self.assertEqual(counts["-> i64"], 1)

    def test_retired_world_dispatch_includes_imports_and_private_definitions(self):
        name = "ee_sim/src/scenario/host.rs"
        code = """// WorldOp
enum WorldOp { Sample }
use crate::scenario::WorldOp as Request;
#[cfg(test)]
fn test_only() { check(WorldOp::Sample); }
"""
        self.assertEqual([(line, symbol) for _, _, line, symbol, *_ in sites([("ee_sim", name, code)])],
                         [(2, "WorldOp"), (3, "WorldOp")])
        self.assertIn("WorldOp variants", routing_counts([]))

    def test_literals_and_indirect_references(self):
        name = "ee_sim/src/scenario/host.rs"
        source = """// x.call(EE_SCENARIO_WORLD_COMMENT);
        let name = "TARGET_TEST_TEXT";
        let cmd = EE_SCENARIO_READ_UNIT;
        x.call(
            crate::ops::EE_SCENARIO_WORLD_SAMPLE, EE_COMBAT_W_SECOND);
        match cmd { EE_SCENARIO_READ_UNIT | EE_SCENARIO_READ_OTHER => {} }
        #[cfg(test)]
        fn fake() { x.call(EE_SCENARIO_READ_FAKE); }"""
        found = list(sites([("ee_sim", name, source)]))
        self.assertEqual([(line, first, arm) for _, _, line, _, first, arm in found], [
            (3, False, False), (5, True, False), (5, False, False), (6, False, False), (6, False, True)
        ])

    def test_masks_wire_values_and_test_code(self):
        files = [
            ("ee_sim", "ee_sim/src/scenario/effect.rs", "bits |= EE_SCENARIO_CLASS_AIR;"),
            ("ee_sim", "ee_sim/src/netmsg/records.rs", "rec(EE_NETMSG_PLAYER_INFORMATION);"),
            ("ee_sim", "ee_sim/src/combat/search.rs", "trace(EE_COMBAT_SEARCH_TRACE_BEST);"),
            ("ee_sim", "ee_sim/src/combat/search_tests.rs", "test(TARGET_TEST_FAKE);"),
            ("ee_game", "ee_game/src/netmsg.rs", "op(EE_NETMSG_OP_SIM);"),
        ]
        self.assertEqual(list(sites(files)), [])
        files.append(("ee_sim", "ee_sim/src/scenario/attribute.rs", "field(EE_SCENARIO_CLASS_AIR);"))
        self.assertEqual(len(list(sites(files))), 1)

    def test_check_fails_on_definition_before_any_use(self):
        files = [("ee_sim", "ee_sim/src/combat/search.rs", "pub const TARGET_TEST_WALL: u32 = 1;")]
        out = io.StringIO()
        with patch("dispatch_sites.census.worktree_files", return_value=files), contextlib.redirect_stdout(out):
            self.assertEqual(main(["--check"]), 1)
            self.assertEqual(main([]), 0)
        self.assertIn("crates/ee_sim/src/combat/search.rs:1: TARGET_TEST_WALL", out.getvalue())


if __name__ == "__main__":
    unittest.main()
