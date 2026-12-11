"""Unit tests for tools/render_compare.py's region checks (the `stone-volcano-later` crater glow) and its iced pins.

  python -I -m pytest tools/render_compare_tests.py      (or: python -I tools/render_compare_tests.py)
"""

import json
import pathlib
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import render_compare  # noqa: E402
from iced_compare_tests import write_bmp24  # noqa: E402

GRASS = (90, 120, 40)
GLOW = (215, 120, 110)       # the crater's lava glow over smoke (classic baseline colours)
PALE = (100, 101, 114)       # the regression: the glow's red lost, the smoke left
HUD_RED = (200, 30, 30)


def scene(w, h, crater, glow=GLOW, hud=True):
    """A w x h frame: grass, a crater disc (centre and radius as fractions of the frame) filled with `glow`, a red
    HUD bar along the bottom (outside the checked band) and a small red lava streak on the slope."""
    cx, cy, cr = crater[0] * w, crater[1] * h, crater[2] * min(w, h)

    def pixel(x, y):
        if hud and y >= h * 0.85:
            return HUD_RED
        if (x - cx) ** 2 + (y - cy) ** 2 <= cr * cr:
            return glow
        if abs(x - cx) <= 1 and cy + cr * 2 <= y <= cy + cr * 2 + 3:
            return HUD_RED   # a lava streak: red, but a far smaller patch than the crater
        return GRASS
    return pixel


def image(path, w, h, pixel):
    write_bmp24(path, w, h, pixel)
    return render_compare.iced_compare.read_bmp(path)


class GlowCheck(unittest.TestCase):
    def setUp(self):
        self.tmp = tempfile.TemporaryDirectory()
        self.dir = pathlib.Path(self.tmp.name)

    def tearDown(self):
        self.tmp.cleanup()

    def pair(self, w, h, crater, b_glow):
        a = image(self.dir / f'a{w}.bmp', w, h, scene(w, h, crater))
        b = image(self.dir / f'b{w}.bmp', w, h, scene(w, h, crater, glow=b_glow))
        return a, b

    def check(self, a, b):
        stats = {}
        notes, failures = render_compare.region_failures_of('stone-volcano-later', a, b, 8, stats)
        return stats['regions']['crater'], failures

    def test_mask_finds_the_crater_not_the_hud(self):
        w, h = 120, 80
        a = image(self.dir / 'a.bmp', w, h, scene(w, h, (0.45, 0.3, 0.12)))
        patch = render_compare.glow_mask(a)
        xs, ys = [p[0] for p in patch], [p[1] for p in patch]
        self.assertTrue(all(y < h * 0.8 for y in ys))
        self.assertAlmostEqual((min(xs) + max(xs)) / 2, 0.45 * w, delta=1.5)
        self.assertAlmostEqual((min(ys) + max(ys)) / 2, 0.3 * h, delta=1.5)

    def test_lost_glow_fails_at_every_capture_size(self):
        # the Windows harness's 1382x866 and Linux's 1280x1024 (scaled down), the crater where each view puts it
        for (w, h, crater) in ((138, 87, (0.43, 0.24, 0.07)), (128, 102, (0.34, 0.24, 0.06))):
            a, b = self.pair(w, h, crater, PALE)
            stat, failures = self.check(a, b)
            self.assertTrue(stat['found'], (w, h))
            self.assertFalse(stat['passed'], (w, h))
            self.assertEqual(stat['share'], 1.0)
            self.assertEqual(len(failures), 1)

    def test_kept_glow_passes_at_every_capture_size(self):
        for (w, h, crater) in ((138, 87, (0.43, 0.24, 0.07)), (128, 102, (0.34, 0.24, 0.06))):
            a, b = self.pair(w, h, crater, GLOW)
            stat, failures = self.check(a, b)
            self.assertTrue(stat['passed'], (w, h))
            self.assertEqual(stat['share'], 0.0)
            self.assertEqual(failures, [])

    def test_small_drift_within_tolerance_passes(self):
        near = (GLOW[0] - 6, GLOW[1] + 5, GLOW[2])
        a, b = self.pair(138, 87, (0.43, 0.24, 0.07), near)
        stat, _ = self.check(a, b)
        self.assertTrue(stat['passed'])

    def test_reference_without_glow_fails_not_vacuously_passes(self):
        w, h = 138, 87
        a = image(self.dir / 'a.bmp', w, h, scene(w, h, (0.43, 0.24, 0.07), glow=PALE))
        stat, failures = self.check(a, a)
        self.assertFalse(stat['found'])
        self.assertFalse(stat['passed'])
        self.assertIn('not found', failures[0])

    def test_compare_runs_exits_on_a_lost_crater(self):
        w, h, crater = 138, 87, (0.43, 0.24, 0.07)
        runs = []
        for label, glow in (('a', GLOW), ('b', PALE)):
            folder = self.dir / label / 'stone'
            folder.mkdir(parents=True)
            write_bmp24(folder / 'stone-volcano-later.bmp', w, h, scene(w, h, crater, glow=glow))
            (folder / 'summary.json').write_text(json.dumps(
                {'shots': [{'milestone': 'stone-volcano-later', 'pt': 1320, 'steady': True}]}))
            runs.append(self.dir / label)
        with self.assertRaises(SystemExit) as e:
            render_compare.compare_runs(runs[0], runs[1], self.dir / 'out', 8)
        self.assertIn('REGION CHECK FAILED', str(e.exception))
        report = json.loads((self.dir / 'out' / 'report.json').read_text())
        self.assertFalse(report['shots']['stone-volcano-later']['regions']['crater']['passed'])


class IcedPinsTest(unittest.TestCase):
    def switches(self, pins):
        """The ui_iced switches a run's pins leave on, read as fixture_game.py reads them."""
        import fixture_game

        class Args:
            config = pins
        return fixture_game.iced_switches(Args)

    def test_renderer_runs_pin_the_hud_and_editors_off(self):
        on = self.switches(render_compare.session_configs({}, []))
        for key in ('hud', 'scenario_editor', 'editor_subscreens', 'editor_triggers', 'campaign_editor'):
            self.assertNotIn(key, on)

    def test_iced_keeps_the_defaults(self):
        self.assertEqual(render_compare.session_configs({}, [], iced=True), [])

    def test_session_and_run_pins_come_later_and_win(self):
        pins = render_compare.session_configs({'config': ['graphics.trilinear_filter=true']}, ['ui_iced.hud=true'])
        self.assertEqual(pins[-2:], ['graphics.trilinear_filter=true', 'ui_iced.hud=true'])
        self.assertIn('hud', self.switches(pins))


if __name__ == '__main__':
    unittest.main()
