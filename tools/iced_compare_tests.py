"""Unit tests for tools/iced_compare.py (parity gate thresholds, overrides, gameplay state matching)."""

import json
import pathlib
import struct
import sys
import tempfile
import unittest

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import iced_compare


def write_bmp24(path, w, h, rgb_fn):
    """Write a minimal bottom-up 24-bit BMP."""
    stride = (w * 3 + 3) & ~3
    pixel_size = stride * h
    file_size = 54 + pixel_size
    header = struct.pack(
        '<2sIHHI IIIHHIIIIII',
        b'BM', file_size, 0, 0, 54,
        40, w, h, 1, 24, 0, pixel_size, 2835, 2835, 0, 0,
    )
    body = bytearray()
    for y in range(h - 1, -1, -1):
        row = bytearray(stride)
        for x in range(w):
            r, g, b = rgb_fn(x, y)
            row[x * 3] = b
            row[x * 3 + 1] = g
            row[x * 3 + 2] = r
        body.extend(row)
    path.write_bytes(header + bytes(body))


def make_pair(base, name, diff_pixels, total_w=10, total_h=10, txt_a=None, txt_b=None):
    ev_a = base / 'a'
    ev_b = base / 'b'
    ev_a.mkdir(parents=True, exist_ok=True)
    ev_b.mkdir(parents=True, exist_ok=True)
    write_bmp24(ev_a / f'{name}.bmp', total_w, total_h, lambda x, y: (20, 40, 60))
    write_bmp24(
        ev_b / f'{name}.bmp',
        total_w,
        total_h,
        lambda x, y: (200, 40, 60) if (y * total_w + x) < diff_pixels else (20, 40, 60),
    )
    if txt_a is not None:
        (ev_a / f'{name}.txt').write_text(txt_a, encoding='latin-1', newline='\n')
    if txt_b is not None:
        (ev_b / f'{name}.txt').write_text(txt_b, encoding='latin-1', newline='\n')
    return ev_a, ev_b


class IcedCompareGateTests(unittest.TestCase):
    def test_threshold_pass_and_fail(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            # 10x10 = 100 pixels -> 2 differing pixels = 2.00% (PASS at default 2.0%)
            ev_a, ev_b = make_pair(base, 'main-menu', diff_pixels=2, txt_a='form 12 controls 5\nstack 12\n',
                                   txt_b='form 12 controls 5\nstack 12\n')
            out = base / 'out_pass'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out), '--size', '10x10'])
            self.assertEqual(rc, 0)
            rep = json.loads((out / 'report.json').read_text(encoding='utf-8'))
            self.assertTrue(rep['passed'])
            self.assertEqual(rep['milestones']['main-menu']['status'], 'PASS')
            self.assertAlmostEqual(rep['milestones']['main-menu']['diff_pct'], 2.0)
            # Ensure Unix LF only
            self.assertNotIn(b'\r\n', (out / 'report.md').read_bytes())
            self.assertNotIn(b'\r\n', (out / 'report.json').read_bytes())

            # 3 differing pixels = 3.00% (FAIL at default 2.0%)
            make_pair(base, 'main-menu', diff_pixels=3, txt_a='form 12 controls 5\nstack 12\n',
                      txt_b='form 12 controls 5\nstack 12\n')
            out_fail = base / 'out_fail'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out_fail), '--size', '10x10'])
            self.assertEqual(rc, 1)
            rep = json.loads((out_fail / 'report.json').read_text(encoding='utf-8'))
            self.assertFalse(rep['passed'])
            self.assertEqual(rep['milestones']['main-menu']['status'], 'FAIL')
            self.assertIn('main-menu', rep['failures'][0])

    def test_overrides_json_and_cli_with_reasons(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            ev_a, ev_b = make_pair(base, 'settings-video', diff_pixels=4,
                                   txt_a='form 5 controls 10\nstack 12 5\n',
                                   txt_b='form 5 controls 10\nstack 12 5\n')
            ov_path = base / 'overrides.json'
            ov_path.write_text(json.dumps({
                'settings-video': {'max_diff': 5.0, 'reason': 'font antialiasing on dense checkboxes'}
            }), encoding='utf-8', newline='\n')
            out = base / 'out_ov'
            rc = iced_compare.main([
                '--a', str(ev_a), '--b', str(ev_b), '--out', str(out),
                '--size', '10x10', '--max-diff', '2.0', '--overrides', str(ov_path),
            ])
            self.assertEqual(rc, 0)
            rep = json.loads((out / 'report.json').read_text(encoding='utf-8'))
            self.assertTrue(rep['passed'])
            self.assertEqual(rep['milestones']['settings-video']['limit_pct'], 5.0)
            self.assertEqual(rep['milestones']['settings-video']['override_reason'],
                             'font antialiasing on dense checkboxes')
            md = (out / 'report.md').read_text(encoding='utf-8')
            self.assertIn('font antialiasing on dense checkboxes', md)
            self.assertIn('## Overrides', md)

            # CLI --override supersedes JSON override
            out_cli = base / 'out_cli'
            rc = iced_compare.main([
                '--a', str(ev_a), '--b', str(ev_b), '--out', str(out_cli),
                '--size', '10x10', '--overrides', str(ov_path),
                '--override', 'settings-video=3.0:tighter check',
            ])
            self.assertEqual(rc, 1)

    def test_override_validation_requires_reason(self):
        with self.assertRaises(ValueError):
            iced_compare.validate_override_entry('x', {'max_diff': 5.0, 'reason': '   '})
        with self.assertRaises(ValueError):
            iced_compare.validate_override_entry('x', {'max_diff': -1.0, 'reason': 'neg'})
        with self.assertRaises(ValueError):
            iced_compare.parse_cli_override('x=5.0:')

    def test_gameplay_state_matching_from_txt(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            txt_a = (
                'form 11 controls 300\n'
                'stack 12 6 11\n'
                'game ms 1000 ticks 30 over 0 players 3 map 1 local 1\n'
                'selection 2 105,101\n'
            )
            txt_b_match = (
                'form 11 controls 300\n'
                'stack 12 6 11\n'
                'game ms 1000 ticks 30 over 0 players 3 map 1 local 1\n'
                'selection 2 101,105\n'
            )
            ev_a, ev_b = make_pair(base, 'hud-selected', diff_pixels=0, txt_a=txt_a, txt_b=txt_b_match)
            out_ok = base / 'out_ok'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out_ok), '--size', '10x10'])
            self.assertEqual(rc, 0)
            rep = json.loads((out_ok / 'report.json').read_text(encoding='utf-8'))
            ms = rep['milestones']['hud-selected']
            self.assertTrue(ms['gameplay'])
            self.assertTrue(ms['state_match'])

            # PT mismatch must fail even at 0% pixel diff
            txt_b_pt = (
                'form 11 controls 300\n'
                'stack 12 6 11\n'
                'game ms 1033 ticks 31 over 0 players 3 map 1 local 1\n'
                'selection 2 101,105\n'
            )
            make_pair(base, 'hud-selected', diff_pixels=0, txt_a=txt_a, txt_b=txt_b_pt)
            out_pt = base / 'out_pt'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out_pt), '--size', '10x10'])
            self.assertEqual(rc, 1)
            rep = json.loads((out_pt / 'report.json').read_text(encoding='utf-8'))
            self.assertFalse(rep['milestones']['hud-selected']['state_match'])
            self.assertIn('PT mismatch', rep['milestones']['hud-selected']['state_mismatch_reason'])

            # Selection mismatch must fail even at 0% pixel diff
            txt_b_sel = (
                'form 11 controls 300\n'
                'stack 12 6 11\n'
                'game ms 1000 ticks 30 over 0 players 3 map 1 local 1\n'
                'selection 0 -\n'
            )
            make_pair(base, 'hud-selected', diff_pixels=0, txt_a=txt_a, txt_b=txt_b_sel)
            out_sel = base / 'out_sel'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out_sel), '--size', '10x10'])
            self.assertEqual(rc, 1)
            rep = json.loads((out_sel / 'report.json').read_text(encoding='utf-8'))
            self.assertFalse(rep['milestones']['hud-selected']['state_match'])
            self.assertIn('selection mismatch', rep['milestones']['hud-selected']['state_mismatch_reason'])

    def test_gameplay_state_from_summary_json_and_stacked_dialog(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            # In-game pause dialog (form 28) stacked over form 11, using summary.json metadata
            ev_a, ev_b = make_pair(base, 'pause-menu', diff_pixels=0)
            (ev_a / 'summary.json').write_text(json.dumps({
                'milestones': [{'milestone': 'pause-menu', 'form': 28, 'stack': [12, 6, 11, 28], 'pt': 45, 'selection': []}]
            }), encoding='utf-8', newline='\n')
            (ev_b / 'summary.json').write_text(json.dumps({
                'milestones': [{'milestone': 'pause-menu', 'form': 28, 'stack': [12, 6, 11, 28], 'pt': 45, 'selection': []}]
            }), encoding='utf-8', newline='\n')
            out = base / 'out_dlg'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out), '--size', '10x10'])
            self.assertEqual(rc, 0)
            rep = json.loads((out / 'report.json').read_text(encoding='utf-8'))
            self.assertTrue(rep['milestones']['pause-menu']['gameplay'])
            self.assertTrue(rep['milestones']['pause-menu']['state_match'])

            # Missing PT/selection on gameplay milestone fails
            (ev_b / 'summary.json').write_text(json.dumps({
                'milestones': [{'milestone': 'pause-menu', 'form': 28, 'stack': [12, 6, 11, 28]}]
            }), encoding='utf-8', newline='\n')
            out_miss = base / 'out_miss'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out_miss), '--size', '10x10'])
            self.assertEqual(rc, 1)
            rep = json.loads((out_miss / 'report.json').read_text(encoding='utf-8'))
            self.assertIn('missing PT', rep['milestones']['pause-menu']['state_mismatch_reason'])

    def test_size_mismatch_fails(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            # Identical 12x10 captures must FAIL default --size 1024x768
            ev_a, ev_b = make_pair(base, 'main-menu', diff_pixels=0, total_w=12, total_h=10)
            out_def = base / 'out_def'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out_def)])
            self.assertEqual(rc, 1)
            rep = json.loads((out_def / 'report.json').read_text(encoding='utf-8'))
            self.assertFalse(rep['passed'])
            self.assertEqual(rep['summary']['size_mismatches'], 1)
            self.assertEqual(rep['milestones']['main-menu']['status'], 'FAIL')
            self.assertFalse(rep['milestones']['main-menu']['size_match'])
            self.assertIn('size mismatch: A=12x10 B=12x10 expected=1024x768',
                          rep['milestones']['main-menu']['size_mismatch_reason'])

            # Mismatched B size fails even when A matches --size
            write_bmp24(ev_a / 'main-menu.bmp', 10, 10, lambda x, y: (20, 40, 60))
            write_bmp24(ev_b / 'main-menu.bmp', 12, 10, lambda x, y: (20, 40, 60))
            out_b = base / 'out_b'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out_b), '--size', '10x10'])
            self.assertEqual(rc, 1)
            rep = json.loads((out_b / 'report.json').read_text(encoding='utf-8'))
            self.assertFalse(rep['passed'])
            self.assertIn('size mismatch: A=10x10 B=12x10 expected=10x10',
                          rep['milestones']['main-menu']['size_mismatch_reason'])

    def test_missing_milestone_fails(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            ev_a, ev_b = make_pair(base, 'shared', diff_pixels=0, total_w=10, total_h=10)
            # Only in A -> missing in run B
            write_bmp24(ev_a / 'only-in-a.bmp', 10, 10, lambda x, y: (20, 40, 60))
            # Only in B -> missing in run A
            write_bmp24(ev_b / 'only-in-b.bmp', 10, 10, lambda x, y: (20, 40, 60))
            out = base / 'out_missing'
            rc = iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out), '--size', '10x10'])
            self.assertEqual(rc, 1)
            rep = json.loads((out / 'report.json').read_text(encoding='utf-8'))
            self.assertFalse(rep['passed'])
            self.assertEqual(rep['summary']['missing_milestones'], 2)
            self.assertEqual(rep['milestones']['shared']['status'], 'PASS')
            self.assertEqual(rep['milestones']['only-in-a']['status'], 'FAIL')
            self.assertEqual(rep['milestones']['only-in-a']['missing'], 'B')
            self.assertEqual(rep['milestones']['only-in-a']['missing_reason'], 'missing in run B')
            self.assertEqual(rep['milestones']['only-in-b']['status'], 'FAIL')
            self.assertEqual(rep['milestones']['only-in-b']['missing'], 'A')
            self.assertEqual(rep['milestones']['only-in-b']['missing_reason'], 'missing in run A')
            md = (out / 'report.md').read_text(encoding='utf-8')
            self.assertIn('missing in run B', md)
            self.assertIn('missing in run A', md)

    def test_dilate_grows_a_square(self):
        mask = bytearray(25)
        mask[2 * 5 + 2] = 1
        grown = iced_compare.dilate(mask, 5, 5, 1)
        self.assertEqual(sum(grown), 9)
        self.assertEqual([i for i, v in enumerate(grown) if v], [6, 7, 8, 11, 12, 13, 16, 17, 18])
        edge = bytearray(25)
        edge[0] = 1
        self.assertEqual(sum(iced_compare.dilate(edge, 5, 5, 1)), 4)
        self.assertEqual(iced_compare.dilate(mask, 5, 5, 0), mask)

    def test_text_mask_splits_text_from_chrome(self):
        """A 20x20 screen: a 'glyph' at (2..5, 2) in A and one px further right in B (text), and a border
        line at y=15 drawn only by B (non-text). The blank captures have no glyph but keep B's border."""
        bg = (20, 40, 60)

        def glyph(x0):
            return lambda x, y: (230, 230, 230) if (y == 2 and x0 <= x < x0 + 4) else (
                (200, 200, 0) if y == 15 and x0 == 3 else bg)

        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            dirs = {k: base / k for k in ('a', 'b', 'ab', 'bb')}
            for d in dirs.values():
                d.mkdir()
            write_bmp24(dirs['a'] / 'm.bmp', 20, 20, lambda x, y: (230, 230, 230) if (y == 2 and 2 <= x < 6) else bg)
            write_bmp24(dirs['b'] / 'm.bmp', 20, 20, glyph(3))
            write_bmp24(dirs['ab'] / 'm.bmp', 20, 20, lambda x, y: bg)
            write_bmp24(dirs['bb'] / 'm.bmp', 20, 20, lambda x, y: (200, 200, 0) if y == 15 else bg)
            out = base / 'out'
            rc = iced_compare.main(['--a', str(dirs['a']), '--b', str(dirs['b']), '--a-blank', str(dirs['ab']),
                                    '--b-blank', str(dirs['bb']), '--out', str(out), '--size', '20x20'])
            self.assertEqual(rc, 1)  # 22 of 400 pixels differ: the verdict is the plain one
            rep = json.loads((out / 'report.json').read_text(encoding='utf-8'))
            tm = rep['milestones']['m']['text_mask']
            # the glyph moved: x=2 (only in A) and x=6 (only in B) differ, both inside the united ink
            self.assertEqual(tm['text_pixels'], 2)
            # the border: 20 pixels, outside any text
            self.assertEqual(tm['non_text_pixels'], 20)
            self.assertEqual(tm['total_pixels'], 22)
            self.assertEqual(tm['chrome_pixels'], 20)
            self.assertAlmostEqual(tm['non_text_pct'], 5.0)
            self.assertAlmostEqual(tm['chrome_pct'], 5.0)
            # ink: A's 4 px, B's 4 px; united 5 px (x 2..6), grown by 1: 7 x 3
            self.assertAlmostEqual(tm['ink_a_pct'], 1.0)
            self.assertAlmostEqual(tm['mask_pct'], 21 * 100.0 / 400)
            self.assertTrue((out / 'm.nontext.png').is_file())
            self.assertTrue((out / 'm.blank.png').is_file())
            md = (out / 'report.md').read_text(encoding='utf-8')
            self.assertIn('## Text mask', md)
            self.assertIn('| m | 5.50% | 0.50% | 5.00% | 5.00% |', md)

    def test_text_mask_absent_without_blank_runs(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            ev_a, ev_b = make_pair(base, 'm', diff_pixels=1)
            out = base / 'out'
            self.assertEqual(iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(out),
                                                '--size', '10x10']), 0)
            rep = json.loads((out / 'report.json').read_text(encoding='utf-8'))
            self.assertNotIn('text_mask', rep['milestones']['m'])
            self.assertNotIn('## Text mask', (out / 'report.md').read_text(encoding='utf-8'))

    def test_expected_milestone_missing_in_both_runs_fails(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            # Populate all 'tour' milestones except 'settings-audio' (missing from BOTH A and B)
            expected = iced_compare.EXPECTED_MILESTONES['tour']
            omitted = 'settings-audio'
            self.assertIn(omitted, expected)
            ev_a = ev_b = None
            for name in expected:
                if name == omitted:
                    continue
                ev_a, ev_b = make_pair(base, name, diff_pixels=0, total_w=10, total_h=10)
            out = base / 'out_missing_both'
            rc = iced_compare.main([
                '--a', str(ev_a), '--b', str(ev_b), '--out', str(out),
                '--size', '10x10', '--exercise', 'tour',
            ])
            self.assertEqual(rc, 1)
            rep = json.loads((out / 'report.json').read_text(encoding='utf-8'))
            self.assertFalse(rep['passed'])
            self.assertEqual(rep['summary']['missing_milestones'], 1)
            self.assertEqual(rep['summary']['total'], len(expected))
            self.assertEqual(rep['milestones'][omitted]['status'], 'FAIL')
            self.assertEqual(rep['milestones'][omitted]['missing'], 'both')
            self.assertEqual(rep['milestones'][omitted]['missing_reason'], 'missing in both runs')
            self.assertIn(f'{omitted}: missing in both runs', rep['failures'])
            md = (out / 'report.md').read_text(encoding='utf-8')
            self.assertIn('missing in both runs', md)
            self.assertIn('**Gate: FAIL**', md)

            # Adding the omitted milestone to both runs makes the tour gate PASS
            make_pair(base, omitted, diff_pixels=0, total_w=10, total_h=10)
            out_ok = base / 'out_complete'
            rc = iced_compare.main([
                '--a', str(ev_a), '--b', str(ev_b), '--out', str(out_ok),
                '--size', '10x10', '--exercise', 'tour',
            ])
            self.assertEqual(rc, 0)
            rep_ok = json.loads((out_ok / 'report.json').read_text(encoding='utf-8'))
            self.assertTrue(rep_ok['passed'])
            self.assertEqual(rep_ok['summary']['missing_milestones'], 0)
            self.assertEqual(rep_ok['summary']['passed'], len(expected))

    def test_expected_milestones_defined_for_all_exercises(self):
        for ex in ('tour', 'iced', 'won'):
            self.assertIn(ex, iced_compare.EXPECTED_MILESTONES)
            self.assertGreater(len(iced_compare.EXPECTED_MILESTONES[ex]), 0)
            self.assertEqual(len(iced_compare.EXPECTED_MILESTONES[ex]),
                             len(set(iced_compare.EXPECTED_MILESTONES[ex])))


if __name__ == '__main__':
    unittest.main()
