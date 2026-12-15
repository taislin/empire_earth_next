"""Unit tests for tools/iced_compare.py (parity gate thresholds, overrides, gameplay state matching)."""

import json
import os
import pathlib
import struct
import sys
import tempfile
import unittest
from unittest.mock import patch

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
    def test_multiplayer_splash_needs_both_rows_and_drawn_progress(self):
        from harness.lan_game import splash_view
        raw = ('form 23 controls 0\nsplash load 100/100 players 2 rows lanhost:100/100,lanjoiner:100/100\n'
               'iced 0 load_progress 206 704 602 21\n')
        self.assertEqual(splash_view(raw), 'splash_multiplayer')
        for old, new in [('lanhost:100/100,lanjoiner:100/100', '-'), (',lanjoiner:100/100', ''),
                         ('lanjoiner', 'lanhost'), ('100/100', '0/0'), ('lanhost:100', 'lanhost:99'),
                         ('load_progress', 'load_label')]:
            with self.subTest(old=old, new=new):
                self.assertNotEqual(splash_view(raw.replace(old, new)), 'splash_multiplayer')

    def test_threshold_pass_and_fail(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            # 10x10 = 100 pixels -> 2 differing pixels = 2.00% (PASS at default 2.0%)
            ev_a, ev_b = make_pair(base, 'main-menu', diff_pixels=2, txt_a='form 12 controls 5\nstack 12\n',
                                   txt_b='form 12 controls 5\nstack 12\n')
            out = base / 'out_pass'
            rep = iced_compare.compare_runs(ev_a, ev_b, out, expected_size=(10, 10),
                                            expected_milestones=('main-menu',))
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
            rep = iced_compare.compare_runs(ev_a, ev_b, out_fail, expected_size=(10, 10),
                                            expected_milestones=('main-menu',))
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
            overrides = iced_compare.load_overrides(ov_path, [])
            rep = iced_compare.compare_runs(ev_a, ev_b, out, max_diff=2.0, overrides=overrides,
                                            expected_size=(10, 10), expected_milestones=('settings-video',))
            self.assertTrue(rep['passed'])
            self.assertEqual(rep['milestones']['settings-video']['limit_pct'], 5.0)
            self.assertEqual(rep['milestones']['settings-video']['override_reason'],
                             'font antialiasing on dense checkboxes')
            md = (out / 'report.md').read_text(encoding='utf-8')
            self.assertIn('font antialiasing on dense checkboxes', md)
            self.assertIn('## Overrides', md)

            # CLI --override supersedes JSON override
            out_cli = base / 'out_cli'
            overrides_cli = iced_compare.load_overrides(ov_path, ['settings-video=3.0:tighter check'])
            rep_cli = iced_compare.compare_runs(ev_a, ev_b, out_cli, max_diff=2.0, overrides=overrides_cli,
                                                expected_size=(10, 10), expected_milestones=('settings-video',))
            self.assertFalse(rep_cli['passed'])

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
            rep = iced_compare.compare_runs(ev_a, ev_b, out_ok, expected_size=(10, 10),
                                            expected_milestones=('hud-selected',))
            self.assertTrue(rep['passed'])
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
            rep = iced_compare.compare_runs(ev_a, ev_b, out_pt, expected_size=(10, 10),
                                            expected_milestones=('hud-selected',))
            self.assertFalse(rep['passed'])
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
            rep = iced_compare.compare_runs(ev_a, ev_b, out_sel, expected_size=(10, 10),
                                            expected_milestones=('hud-selected',))
            self.assertFalse(rep['passed'])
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
            rep = iced_compare.compare_runs(ev_a, ev_b, out, expected_size=(10, 10),
                                            expected_milestones=('pause-menu',))
            self.assertTrue(rep['passed'])
            self.assertTrue(rep['milestones']['pause-menu']['gameplay'])
            self.assertTrue(rep['milestones']['pause-menu']['state_match'])

            # Missing PT/selection on gameplay milestone fails
            (ev_b / 'summary.json').write_text(json.dumps({
                'milestones': [{'milestone': 'pause-menu', 'form': 28, 'stack': [12, 6, 11, 28]}]
            }), encoding='utf-8', newline='\n')
            out_miss = base / 'out_miss'
            rep = iced_compare.compare_runs(ev_a, ev_b, out_miss, expected_size=(10, 10),
                                            expected_milestones=('pause-menu',))
            self.assertFalse(rep['passed'])
            self.assertIn('missing PT', rep['milestones']['pause-menu']['state_mismatch_reason'])

    def test_size_mismatch_fails(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            # Identical 12x10 captures must FAIL default --size 1024x768
            ev_a, ev_b = make_pair(base, 'main-menu', diff_pixels=0, total_w=12, total_h=10)
            out_def = base / 'out_def'
            rep = iced_compare.compare_runs(ev_a, ev_b, out_def, expected_milestones=('main-menu',))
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
            rep = iced_compare.compare_runs(ev_a, ev_b, out_b, expected_size=(10, 10),
                                            expected_milestones=('main-menu',))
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
            rep = iced_compare.compare_runs(ev_a, ev_b, out, expected_size=(10, 10),
                                            expected_milestones=('shared',))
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
            rep = iced_compare.compare_runs(dirs['a'], dirs['b'], out, expected_size=(20, 20),
                                            ev_a_blank=dirs['ab'], ev_b_blank=dirs['bb'],
                                            expected_milestones=('m',))
            self.assertFalse(rep['passed'])  # 22 of 400 pixels differ: the verdict is the plain one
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
            rep = iced_compare.compare_runs(ev_a, ev_b, out, expected_size=(10, 10),
                                            expected_milestones=('m',))
            self.assertTrue(rep['passed'])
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
            for idx, name in enumerate(expected):
                if name == omitted:
                    continue
                exp_form = iced_compare.EXPECTED_TOUR_FORM[name]
                txt = f'form {exp_form} controls 5\nstack 12 {exp_form}\n'
                if exp_form == iced_compare.GAME_FORM:
                    txt += 'game ms 1000 ticks 30 over 0 players 2 map 1 local 0\nselection 0 -\n'
                ev_a, ev_b = make_pair(base, name, diff_pixels=0, total_w=10, total_h=10, txt_a=txt, txt_b=txt)
                # Give each milestone a distinct pixel so settings tabs are not flagged as hollow
                write_bmp24(ev_a / f'{name}.bmp', 10, 10, lambda x, y, c=idx * 25: (c % 250, 40, 60))
                write_bmp24(ev_b / f'{name}.bmp', 10, 10, lambda x, y, c=idx * 25: (c % 250, 40, 60))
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
            txt_om = 'form 5 controls 10\nstack 12 5\n'
            make_pair(base, omitted, diff_pixels=0, total_w=10, total_h=10, txt_a=txt_om, txt_b=txt_om)
            write_bmp24(ev_a / f'{omitted}.bmp', 10, 10, lambda x, y: (240, 240, 60))
            write_bmp24(ev_b / f'{omitted}.bmp', 10, 10, lambda x, y: (240, 240, 60))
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

    def test_ab_without_exercise_cannot_bypass_expected_milestones(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            # Ambiguous single milestone ('main-menu' belongs to both 'tour' and 'iced') must error without --exercise
            ev_a, ev_b = make_pair(base / 'ambig', 'main-menu', diff_pixels=0, total_w=10, total_h=10)
            with self.assertRaises(SystemExit) as ctx:
                iced_compare.main(['--a', str(ev_a), '--b', str(ev_b), '--out', str(base / 'out_ambig'), '--size', '10x10'])
            self.assertNotEqual(ctx.exception.code, 0)

            # Unrecognized milestone name must error without --exercise
            ev_ua, ev_ub = make_pair(base / 'unk', 'not-a-real-milestone', diff_pixels=0, total_w=10, total_h=10)
            with self.assertRaises(SystemExit) as ctx:
                iced_compare.main(['--a', str(ev_ua), '--b', str(ev_ub), '--out', str(base / 'out_unk'), '--size', '10x10'])
            self.assertNotEqual(ctx.exception.code, 0)

            # Unknown --exercise value must error
            with self.assertRaises(SystemExit) as ctx:
                iced_compare.main([
                    '--a', str(ev_a), '--b', str(ev_b), '--out', str(base / 'out_bad_ex'),
                    '--size', '10x10', '--exercise', 'bogus',
                ])
            self.assertNotEqual(ctx.exception.code, 0)

            # Unambiguous milestone ('settings-closed' is unique to 'tour') infers 'tour' and FAILS on missing milestones
            ev_ta, ev_tb = make_pair(base / 'infer_ms', 'settings-closed', diff_pixels=0, total_w=10, total_h=10)
            out_inf = base / 'out_infer_ms'
            rc = iced_compare.main(['--a', str(ev_ta), '--b', str(ev_tb), '--out', str(out_inf), '--size', '10x10'])
            self.assertEqual(rc, 1)
            rep = json.loads((out_inf / 'report.json').read_text(encoding='utf-8'))
            self.assertEqual(rep['exercise'], 'tour')
            self.assertEqual(rep['summary']['missing_milestones'], len(iced_compare.EXPECTED_MILESTONES['tour']) - 1)

            # summary.json exercise metadata infers 'tour' even for ambiguous BMPs and FAILS on missing milestones
            ev_sa, ev_sb = make_pair(base / 'infer_sum', 'main-menu', diff_pixels=0, total_w=10, total_h=10)
            (ev_sa / 'summary.json').write_text(json.dumps({'exercise': 'tour', 'milestones': []}), encoding='utf-8')
            out_sum = base / 'out_infer_sum'
            rc = iced_compare.main(['--a', str(ev_sa), '--b', str(ev_sb), '--out', str(out_sum), '--size', '10x10'])
            self.assertEqual(rc, 1)
            rep = json.loads((out_sum / 'report.json').read_text(encoding='utf-8'))
            self.assertEqual(rep['exercise'], 'tour')
            self.assertFalse(rep['passed'])
            self.assertEqual(rep['summary']['missing_milestones'], len(iced_compare.EXPECTED_MILESTONES['tour']) - 1)

            # Conflicting summary.json exercises between A and B must error
            (ev_sb / 'summary.json').write_text(json.dumps({'exercise': 'iced', 'milestones': []}), encoding='utf-8')
            with self.assertRaises(SystemExit) as ctx:
                iced_compare.main(['--a', str(ev_sa), '--b', str(ev_sb), '--out', str(base / 'out_conflict'), '--size', '10x10'])
            self.assertNotEqual(ctx.exception.code, 0)

    def test_universal_state_check_runs_on_non_gameplay_and_editor_milestones(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            # Non-gameplay form mismatch must FAIL even at 0% pixel diff
            ev_a, ev_b = make_pair(
                base / 'form_mismatch', 'main-menu', diff_pixels=0,
                txt_a='form 12 controls 5\nstack 12\n',
                txt_b='form 9 controls 5\nstack 12 9\n',
            )
            rep = iced_compare.compare_runs(ev_a, ev_b, base / 'out_fm', expected_size=(10, 10),
                                            expected_milestones=('main-menu',))
            self.assertFalse(rep['passed'])
            self.assertFalse(rep['milestones']['main-menu']['state_match'])
            self.assertIn('form mismatch', rep['milestones']['main-menu']['state_mismatch_reason'])

            # Editor milestone with wrong trigger sub-tab must FAIL even at 0% pixel diff
            ed_a, ed_b = make_pair(
                base / 'ed_sub', 'editor-triggers-conditions', diff_pixels=0,
                txt_a='form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab 4 trigger_sub 1\n',
                txt_b='form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab 4 trigger_sub 0\n',
            )
            rep_ed = iced_compare.compare_runs(ed_a, ed_b, base / 'out_ed_sub', expected_size=(10, 10),
                                               expected_milestones=('editor-triggers-conditions',))
            self.assertFalse(rep_ed['passed'])
            self.assertFalse(rep_ed['milestones']['editor-triggers-conditions']['state_match'])
            self.assertIn('trigger sub-tab mismatch',
                          rep_ed['milestones']['editor-triggers-conditions']['state_mismatch_reason'])

    def test_expected_view_must_be_shown_on_both_runs(self):
        """A forced or opened view (EXPECTED_VIEWS) passes only when both runs' rows name it: a missing view, the
        other view, or an iced screen drawing other widgets fails even at 0% pixel difference."""
        def summary(ev, view):
            row = dict(milestone='modal-yes-no-cancel', form=4294967294)
            if view is not None:
                row['view'] = view
            (ev / 'summary.json').write_text(json.dumps(dict(milestones=[row])), encoding='utf-8')

        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            cases = (('modal_dialog:yes_no_cancel', 'modal_dialog:yes_no_cancel', True),
                     ('modal_dialog:yes_no_cancel', 'modal_dialog:question', False),
                     ('modal_dialog:yes_no_cancel', 'modal_dialog:yes_no_cancel:iced=ok', False),
                     ('modal_dialog:yes_no_cancel', None, False))
            for k, (view_a, view_b, passes) in enumerate(cases):
                ev_a, ev_b = make_pair(base / f'v{k}', 'modal-yes-no-cancel', diff_pixels=0)
                summary(ev_a, view_a)
                summary(ev_b, view_b)
                rep = iced_compare.compare_runs(ev_a, ev_b, base / f'out{k}', expected_size=(10, 10),
                                                expected_milestones=('modal-yes-no-cancel',))
                self.assertEqual(rep['passed'], passes, (view_a, view_b, rep['failures']))
                if not passes:
                    self.assertIn('view mismatch', rep['milestones']['modal-yes-no-cancel']['state_mismatch_reason'])
        for name, view in iced_compare.EXPECTED_VIEWS.items():
            self.assertTrue(any(name in names for names in iced_compare.EXPECTED_MILESTONES.values()), name)
            self.assertTrue(view)

    def test_hollow_editor_and_trigger_milestones_fail_content_check(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            ev_a, ev_b = base / 'a', base / 'b'
            ev_a.mkdir()
            ev_b.mkdir()
            # 32x24 captures so workbench crop (328/1024..1016/1024, 454/768..602/768) is non-empty (x=10..31, y=14..18)
            w, h = 32, 24
            ed_txt_a = lambda tab, sub: f'form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab {tab} trigger_sub {sub}\n'
            ed_txt_b = lambda tab, sub: (
                f'form 4294967295 controls 5\nstack 12 9 4294967295\n'
                f'editor tab {tab} trigger_sub {sub}\niced_editor_tab {tab} iced_trigger_sub {sub}\n'
            )

            # 1. Identical editor & editor-map-tab, and identical trigger sub-tabs -> FAIL
            for name, tab, sub in (
                ('editor', 0, -1),
                ('editor-map-tab', 0, -1),
                ('editor-triggers-tab', 4, 0),
                ('editor-triggers-conditions', 4, 1),
                ('editor-triggers-effects', 4, 2),
                ('editor-triggers-areas', 4, 4),
            ):
                color = (20, 40, 60) if tab == 0 else (80, 60, 40)
                write_bmp24(ev_a / f'{name}.bmp', w, h, lambda x, y, c=color: c)
                write_bmp24(ev_b / f'{name}.bmp', w, h, lambda x, y, c=color: c)
                (ev_a / f'{name}.txt').write_text(ed_txt_a(tab, sub), encoding='latin-1')
                (ev_b / f'{name}.txt').write_text(ed_txt_b(tab, sub), encoding='latin-1')

            names = ('editor', 'editor-map-tab', 'editor-triggers-tab',
                     'editor-triggers-conditions', 'editor-triggers-effects', 'editor-triggers-areas')
            rep = iced_compare.compare_runs(ev_a, ev_b, base / 'out_hollow', expected_size=(w, h),
                                            expected_milestones=names)
            self.assertFalse(rep['passed'])
            self.assertGreater(rep['summary']['content_mismatches'], 0)
            self.assertFalse(rep['milestones']['editor-map-tab']['content_match'])
            self.assertIn('hollow milestone', rep['milestones']['editor-map-tab']['content_mismatch_reason'])
            self.assertFalse(rep['milestones']['editor-triggers-conditions']['content_match'])
            self.assertFalse(rep['milestones']['editor-triggers-effects']['content_match'])
            self.assertFalse(rep['milestones']['editor-triggers-areas']['content_match'])

            # 2. Distinct map view and distinct trigger workbenches -> PASS
            colors = {
                'editor': (20, 40, 60),
                'editor-map-tab': (40, 140, 40),
                'editor-triggers-tab': (80, 60, 40),
                'editor-triggers-conditions': (120, 60, 40),
                'editor-triggers-effects': (80, 120, 40),
                'editor-triggers-areas': (80, 60, 140),
            }
            for name, c in colors.items():
                write_bmp24(ev_a / f'{name}.bmp', w, h, lambda x, y, col=c: col)
                write_bmp24(ev_b / f'{name}.bmp', w, h, lambda x, y, col=c: col)

            rep_ok = iced_compare.compare_runs(ev_a, ev_b, base / 'out_ok', expected_size=(w, h),
                                               expected_milestones=names)
            self.assertTrue(rep_ok['passed'], rep_ok['failures'])
            self.assertEqual(rep_ok['summary']['content_mismatches'], 0)
            self.assertEqual(rep_ok['summary']['state_mismatches'], 0)

    def test_iced_probe_editor_state_mismatch_and_missing_fail(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            txt_a = 'form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab 4 trigger_sub 1\n'

            # 1. Toolkit slot matches on both A and B, but B has NO iced_editor_tab probe -> FAIL
            ev_a, ev_b = make_pair(base / 'no_probe', 'editor-triggers-conditions', diff_pixels=0,
                                   txt_a=txt_a, txt_b=txt_a)
            rep = iced_compare.compare_runs(ev_a, ev_b, base / 'out_no_probe', expected_size=(10, 10),
                                            expected_milestones=('editor-triggers-conditions',))
            self.assertFalse(rep['passed'])
            self.assertFalse(rep['milestones']['editor-triggers-conditions']['state_match'])
            self.assertIn('iced probe editor tab mismatch',
                          rep['milestones']['editor-triggers-conditions']['state_mismatch_reason'])

            # 2. Toolkit slot matches, but iced probe reports wrong trigger sub-tab (0 instead of 1) -> FAIL
            txt_b_wrong_sub = txt_a + 'iced_editor_tab 4 iced_trigger_sub 0\n'
            ev_a2, ev_b2 = make_pair(base / 'wrong_sub', 'editor-triggers-conditions', diff_pixels=0,
                                     txt_a=txt_a, txt_b=txt_b_wrong_sub)
            rep2 = iced_compare.compare_runs(ev_a2, ev_b2, base / 'out_wrong_sub', expected_size=(10, 10),
                                             expected_milestones=('editor-triggers-conditions',))
            self.assertFalse(rep2['passed'])
            self.assertFalse(rep2['milestones']['editor-triggers-conditions']['state_match'])
            self.assertIn('iced probe trigger sub-tab mismatch',
                          rep2['milestones']['editor-triggers-conditions']['state_mismatch_reason'])

            # 3. Both toolkit slot and iced probe match -> PASS
            txt_b_ok = txt_a + 'iced_editor_tab 4 iced_trigger_sub 1\n'
            ev_a3, ev_b3 = make_pair(base / 'ok_probe', 'editor-triggers-conditions', diff_pixels=0,
                                     txt_a=txt_a, txt_b=txt_b_ok)
            rep3 = iced_compare.compare_runs(ev_a3, ev_b3, base / 'out_ok_probe', expected_size=(10, 10),
                                             expected_milestones=('editor-triggers-conditions',))
            self.assertTrue(rep3['passed'], rep3['failures'])
            self.assertTrue(rep3['milestones']['editor-triggers-conditions']['state_match'])

    def test_iced_probe_players_page_and_ui_hidden_checks(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)

            # 1. Players sub-page mismatch on iced probe must FAIL even at 0% pixel diff
            txt_pp_a = 'form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab 5 trigger_sub -1 players_page 2 ui_hidden 0\n'
            txt_pp_b_bad = txt_pp_a + 'iced_editor_tab 5 iced_trigger_sub -1 iced_players_page 0 iced_ui_hidden 0\n'
            ev_a, ev_b = make_pair(base / 'pp_bad', 'editor-players-ai', diff_pixels=0,
                                   txt_a=txt_pp_a, txt_b=txt_pp_b_bad)
            rep = iced_compare.compare_runs(ev_a, ev_b, base / 'out_pp_bad', expected_size=(10, 10),
                                            expected_milestones=('editor-players-ai',))
            self.assertFalse(rep['passed'])
            self.assertIn('iced probe players sub-page mismatch',
                          rep['milestones']['editor-players-ai']['state_mismatch_reason'])

            # 2. Matching players sub-page on both A and B -> PASS
            txt_pp_b_ok = txt_pp_a + 'iced_editor_tab 5 iced_trigger_sub -1 iced_players_page 2 iced_ui_hidden 0\n'
            ev_a2, ev_b2 = make_pair(base / 'pp_ok', 'editor-players-ai', diff_pixels=0,
                                     txt_a=txt_pp_a, txt_b=txt_pp_b_ok)
            rep2 = iced_compare.compare_runs(ev_a2, ev_b2, base / 'out_pp_ok', expected_size=(10, 10),
                                             expected_milestones=('editor-players-ai',))
            self.assertTrue(rep2['passed'], rep2['failures'])

            # 3. Hide UI mismatch on iced probe must FAIL
            txt_hu_a = 'form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab 4 trigger_sub -1 players_page -1 ui_hidden 1\n'
            txt_hu_b_bad = txt_hu_a + 'iced_editor_tab 4 iced_trigger_sub -1 iced_players_page -1 iced_ui_hidden 0\n'
            ev_a3, ev_b3 = make_pair(base / 'hu_bad', 'editor-hidden-ui', diff_pixels=0,
                                     txt_a=txt_hu_a, txt_b=txt_hu_b_bad)
            rep3 = iced_compare.compare_runs(ev_a3, ev_b3, base / 'out_hu_bad', expected_size=(10, 10),
                                             expected_milestones=('editor-hidden-ui',))
            self.assertFalse(rep3['passed'])
            self.assertIn('iced probe ui_hidden mismatch',
                          rep3['milestones']['editor-hidden-ui']['state_mismatch_reason'])

            # 4. Matching Hide UI on both A and B -> PASS
            txt_hu_b_ok = txt_hu_a + 'iced_editor_tab 4 iced_trigger_sub -1 iced_players_page -1 iced_ui_hidden 1\n'
            ev_a4, ev_b4 = make_pair(base / 'hu_ok', 'editor-hidden-ui', diff_pixels=0,
                                     txt_a=txt_hu_a, txt_b=txt_hu_b_ok)
            rep4 = iced_compare.compare_runs(ev_a4, ev_b4, base / 'out_hu_ok', expected_size=(10, 10),
                                             expected_milestones=('editor-hidden-ui',))
            self.assertTrue(rep4['passed'], rep4['failures'])

            # 5. Both A and B missing players_page must FAIL (strict check, no silent pass)
            txt_pp_missing = 'form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab 5 trigger_sub -1\n'
            txt_pp_missing_b = txt_pp_missing + 'iced_editor_tab 5 iced_trigger_sub -1 iced_players_page 2 iced_ui_hidden 0\n'
            ev_a5, ev_b5 = make_pair(base / 'pp_both_missing', 'editor-players-ai', diff_pixels=0,
                                     txt_a=txt_pp_missing, txt_b=txt_pp_missing_b)
            rep5 = iced_compare.compare_runs(ev_a5, ev_b5, base / 'out_pp_both_missing', expected_size=(10, 10),
                                             expected_milestones=('editor-players-ai',))
            self.assertFalse(rep5['passed'])
            self.assertIn('players sub-page mismatch',
                          rep5['milestones']['editor-players-ai']['state_mismatch_reason'])

            # 6. Missing iced_players_page probe on B must FAIL
            txt_pp_b_no_probe = txt_pp_a + 'iced_editor_tab 5 iced_trigger_sub -1\n'
            ev_a6, ev_b6 = make_pair(base / 'pp_no_iced_probe', 'editor-players-ai', diff_pixels=0,
                                     txt_a=txt_pp_a, txt_b=txt_pp_b_no_probe)
            rep6 = iced_compare.compare_runs(ev_a6, ev_b6, base / 'out_pp_no_iced_probe', expected_size=(10, 10),
                                             expected_milestones=('editor-players-ai',))
            self.assertFalse(rep6['passed'])
            self.assertIn('iced probe players sub-page mismatch',
                          rep6['milestones']['editor-players-ai']['state_mismatch_reason'])

    def test_per_region_diff_limits_catch_wrong_region_under_global_threshold(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            w, h = 100, 100
            ev_a, ev_b = base / 'a', base / 'b'
            ev_a.mkdir()
            ev_b.mkdir()

            # 1. Trigger conditions detail pane (x=32..99, y=59..78 -> 67x19 = 1273 px of the screen):
            #    Make 180 px of it differ (14% of the pane, 1.8% full-screen: PASSES the 2.0% global limit)
            #    but EXCEEDS the per-region detail pane limit -> FAIL!
            txt_a = 'form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab 4 trigger_sub 1\n'
            txt_b = txt_a + 'iced_editor_tab 4 iced_trigger_sub 1\n'
            write_bmp24(ev_a / 'editor-triggers-conditions.bmp', w, h, lambda x, y: (30, 40, 50))
            write_bmp24(
                ev_b / 'editor-triggers-conditions.bmp', w, h,
                lambda x, y: (220, 40, 50) if (32 <= x < 42 and 60 <= y < 78) else (30, 40, 50),
            )
            (ev_a / 'editor-triggers-conditions.txt').write_text(txt_a, encoding='latin-1')
            (ev_b / 'editor-triggers-conditions.txt').write_text(txt_b, encoding='latin-1')

            rep = iced_compare.compare_runs(ev_a, ev_b, base / 'out_wb', expected_size=(w, h),
                                            expected_milestones=('editor-triggers-conditions',))
            self.assertFalse(rep['passed'])
            ms = rep['milestones']['editor-triggers-conditions']
            self.assertLessEqual(ms['diff_pct'], 2.0, 'global diff must stay under 2.0% to prove region limit caught it')
            self.assertFalse(ms['content_match'])
            self.assertIn("region 'detail pane' diff", ms['content_mismatch_reason'])

            # 2. Civ Builder bonuses list (x=50..75, y=27..81 -> 25x54 = 1350 px = 13.5% of screen):
            #    Dark list rows on A, 40% wrong on B (passes dark-share >1% and passes max_diff=6.0),
            #    but EXCEEDS the 28.0% per-region bonuses list limit -> FAIL!
            cb_a, cb_b = base / 'cb_a', base / 'cb_b'
            cb_a.mkdir()
            cb_b.mkdir()
            cb_txt = 'form 7 controls 10\nstack 12 9 7\n'
            write_bmp24(cb_a / 'civ-builder.bmp', w, h, lambda x, y: (20, 20, 20))
            write_bmp24(
                cb_b / 'civ-builder.bmp', w, h,
                lambda x, y: (220, 220, 220) if (50 <= x < 64 and 27 <= y < 68) else (20, 20, 20),
            )
            (cb_a / 'civ-builder.txt').write_text(cb_txt, encoding='latin-1')
            (cb_b / 'civ-builder.txt').write_text(cb_txt, encoding='latin-1')

            rep_cb = iced_compare.compare_runs(cb_a, cb_b, base / 'out_cb', max_diff=6.0, expected_size=(w, h),
                                               expected_milestones=('civ-builder',))
            self.assertFalse(rep_cb['passed'])
            ms_cb = rep_cb['milestones']['civ-builder']
            self.assertFalse(ms_cb['content_match'])
            self.assertIn("region 'bonuses list' diff", ms_cb['content_mismatch_reason'])

            # 3. Terrain tab body (x=0..83, y=77..100): 5% diff inside region -> PASS; 15% diff -> FAIL.
            ter_a, ter_b = base / 'ter_a', base / 'ter_b'
            ter_a.mkdir()
            ter_b.mkdir()
            ter_txt_a = 'form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab 2 trigger_sub -1\n'
            ter_txt_b = ter_txt_a + 'iced_editor_tab 2 iced_trigger_sub -1\n'
            write_bmp24(ter_a / 'editor-terrain-tab.bmp', w, h, lambda x, y: (40, 60, 40))
            write_bmp24(
                ter_b / 'editor-terrain-tab.bmp', w, h,
                lambda x, y: (200, 60, 40) if (0 <= x < 10 and 77 <= y < 86) else (40, 60, 40),
            )
            (ter_a / 'editor-terrain-tab.txt').write_text(ter_txt_a, encoding='latin-1')
            (ter_b / 'editor-terrain-tab.txt').write_text(ter_txt_b, encoding='latin-1')

            rep_ter_ok = iced_compare.compare_runs(ter_a, ter_b, base / 'out_ter_ok', expected_size=(w, h),
                                                   expected_milestones=('editor-terrain-tab',))
            self.assertTrue(rep_ter_ok['passed'], rep_ter_ok['failures'])

            write_bmp24(
                ter_b / 'editor-terrain-tab.bmp', w, h,
                lambda x, y: (200, 60, 40) if (0 <= x < 30 and 77 <= y < 88) else (40, 60, 40),
            )
            rep_ter_fail = iced_compare.compare_runs(ter_a, ter_b, base / 'out_ter_fail', max_diff=5.0,
                                                     expected_size=(w, h), expected_milestones=('editor-terrain-tab',))
            self.assertFalse(rep_ter_fail['passed'])
            self.assertIn("region 'tab body' diff",
                          rep_ter_fail['milestones']['editor-terrain-tab']['content_mismatch_reason'])

    def test_wrong_view_fails_every_region_limit(self):
        """Real captures: each REGION_LIMITS milestone's toolkit capture against the iced capture of each of its
        wrong-view peers (another screen or tab of the family, iced_compare.WRONG_VIEW_PEERS) must fail at least one
        of its region limits, and against its own iced capture pass them all.

        The captures are a gate run's side-by-side PNGs (retail pictures: never committed): EE_ICED_CAPTURES names
        their folder (default build/gates/iced_compare/iced, which `tools/gates.sh --iced` writes and then runs this
        test over with EE_ICED_REQUIRE_CAPTURES=1). Without them the test is skipped, unless required.
        """
        import iced_region_calibrate

        cap_dir = pathlib.Path(os.environ.get('EE_ICED_CAPTURES')
                               or iced_compare.ROOT / 'build' / 'gates' / 'iced_compare' / 'iced')
        needed = set(iced_compare.REGION_LIMITS)
        for peers in iced_compare.WRONG_VIEW_PEERS.values():
            needed.update(peers)
        missing = sorted(n for n in needed if not (cap_dir / f'{n}.png').is_file())
        if missing:
            if os.environ.get('EE_ICED_REQUIRE_CAPTURES') == '1':
                self.fail(f'captures missing in {cap_dir}: {missing}')
            self.skipTest(f'no gate captures in {cap_dir} (missing {missing[:3]}...): run tools/gates.sh --iced')
        imgs_a, imgs_b = {}, {}
        for name in needed:
            imgs_a[name], imgs_b[name] = iced_region_calibrate.split_side_by_side(cap_dir / f'{name}.png')

        for milestone, regions in iced_compare.REGION_LIMITS.items():
            for label, box_frac, max_pct in regions:
                right = iced_compare._region_diff_pct(imgs_a[milestone], imgs_b[milestone], box_frac, tolerance=8)
                self.assertLessEqual(right, max_pct, f'{milestone}/{label}: right view {right:.2f}% > {max_pct}%')
            # each wrong view exceeds the limit of at least one region, and the gate's own check says so
            for peer in iced_compare.WRONG_VIEW_PEERS[milestone]:
                wrong = {label: iced_compare._region_diff_pct(imgs_a[milestone], imgs_b[peer], box_frac, tolerance=8)
                         for label, box_frac, _ in regions}
                self.assertTrue(
                    any(wrong[label] > max_pct for label, _, max_pct in regions),
                    f'wrong view {peer!r} for {milestone!r} passes every region: {wrong}',
                )
                failures = iced_compare.check_content_assertions(
                    {milestone: imgs_a[milestone]}, {milestone: imgs_b[peer]}, tolerance=8)
                self.assertIn(milestone, failures, f'wrong view {peer!r} for {milestone!r} must fail REGION_LIMITS')

    def test_calibration_json_matches_region_limits_and_catches_all_wrong_views(self):
        """The committed docs/progress/iced-region-calibration.json (the calibration script's output from a Windows
        gate run) covers every REGION_LIMITS entry with its box and limit, every limit sits at or above its measured
        right view, and every wrong view is caught by at least one of its milestone's regions."""
        cal_path = iced_compare.ROOT / 'docs' / 'progress' / 'iced-region-calibration.json'
        self.assertTrue(cal_path.is_file(), f'missing calibration data {cal_path}')
        cal = json.loads(cal_path.read_text(encoding='utf-8'))
        self.assertTrue(cal.get('platform', '').startswith('Windows'), 'the calibration is measured on Windows')
        self.assertTrue(cal.get('commit'), 'the calibration records its commit')
        self.assertTrue(cal['all_limits_pass_right_view'], 'calibration reports right-view failure')
        self.assertTrue(cal['all_wrong_views_caught'], f'uncaught wrong view: {cal["wrong_views_caught_by"]}')

        by_key = {(e['milestone'], e['region']): e for e in cal['regions']}
        expected_keys = {
            (milestone, label)
            for milestone, regions in iced_compare.REGION_LIMITS.items()
            for label, _, _ in regions
        }
        self.assertEqual(set(by_key.keys()), expected_keys)
        for milestone, regions in iced_compare.REGION_LIMITS.items():
            for label, box_frac, limit_pct in regions:
                entry = by_key[(milestone, label)]
                for a, b in zip(box_frac, entry['box_frac']):
                    self.assertAlmostEqual(a, b, places=5, msg=f'box drift for {milestone}/{label}')
                self.assertEqual(limit_pct, entry['limit_pct'], f'{milestone}/{label}: limit changed since calibration')
                self.assertGreaterEqual(limit_pct, entry['right_view_diff_pct'])
            self.assertEqual(set(cal['wrong_views_caught_by'][milestone]), set(iced_compare.WRONG_VIEW_PEERS[milestone]))

    def test_region_calibrate_script_roundtrip(self):
        """tools/iced_region_calibrate.py must decode side-by-side PNGs and compute exact region diffs."""
        import iced_region_calibrate

        w, h = 64, 48
        gap = bytes([40, 40, 40]) * 8
        with tempfile.TemporaryDirectory() as td:
            cap_dir = pathlib.Path(td)
            needed = set(iced_compare.REGION_LIMITS.keys())
            for peers in iced_region_calibrate.WRONG_VIEW_PEERS.values():
                needed.update(peers)
            for idx, name in enumerate(sorted(needed)):
                c = (20 + (idx * 19) % 200, 40 + (idx * 37) % 180, 60 + (idx * 53) % 160)
                row_a = bytes(c) * w
                row_b = row_a
                diff = bytes([0, 0, 0]) * w
                sbs_rows = [row_a + gap + row_b + gap + diff for _ in range(h)]
                iced_compare.write_png(cap_dir / f'{name}.png', w * 3 + 16, h, sbs_rows)

            data = iced_region_calibrate.calibrate(cap_dir, tolerance=8)
            self.assertEqual(data['resolution'], [w, h])
            self.assertTrue(data['all_limits_pass_right_view'])
            self.assertTrue(data['all_wrong_views_caught'])
            self.assertEqual(len(data['regions']), sum(len(v) for v in iced_compare.REGION_LIMITS.values()))
            for e in data['regions']:
                self.assertEqual(e['right_view_diff_pct'], 0.0)
                self.assertEqual(e['min_wrong_view_diff_pct'], 100.0)

    def test_won_internet_milestone_identity_and_distinctness(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)

            # 1. Missing wonstate on WON Internet milestone must FAIL even at 0% pixel diff
            txt_no_won = 'form 31 controls 2\nstack 12 31\n'
            ev_a, ev_b = make_pair(base / 'won_missing', 'host-internet-login', diff_pixels=0,
                                   txt_a=txt_no_won, txt_b=txt_no_won)
            rep = iced_compare.compare_runs(ev_a, ev_b, base / 'out_won_missing', expected_size=(10, 10),
                                            expected_milestones=('host-internet-login',))
            self.assertFalse(rep['passed'])
            self.assertIn('won subview mismatch',
                          rep['milestones']['host-internet-login']['state_mismatch_reason'])

            # 2. Wrong dialog kind (e.g. credits instead of tou) on B must FAIL
            txt_tou_ok = txt_no_won + 'wonstate subview login dialog tou\n'
            txt_tou_bad = txt_no_won + 'wonstate subview login dialog credits\n'
            ev_a2, ev_b2 = make_pair(base / 'won_dlg_bad', 'host-internet-tou', diff_pixels=0,
                                     txt_a=txt_tou_ok, txt_b=txt_tou_bad)
            rep2 = iced_compare.compare_runs(ev_a2, ev_b2, base / 'out_won_dlg_bad', expected_size=(10, 10),
                                             expected_milestones=('host-internet-tou',))
            self.assertFalse(rep2['passed'])
            self.assertIn('won dialog mismatch: expected tou',
                          rep2['milestones']['host-internet-tou']['state_mismatch_reason'])

            # 3. Pixel-identical WON Internet milestones must FAIL DISTINCT_MILESTONE_GROUPS
            ev_a3, ev_b3 = base / 'won_dup_a', base / 'won_dup_b'
            ev_a3.mkdir()
            ev_b3.mkdir()
            ms_specs = (
                ('host-internet-login', 'wonstate subview login dialog none\n'),
                ('host-internet-create-account', 'wonstate subview create_account dialog none\n'),
                ('host-dialog-add-friend', 'wonstate subview internet_lobby dialog add_friend\n'),
            )
            for name, won_line in ms_specs:
                write_bmp24(ev_a3 / f'{name}.bmp', 10, 10, lambda x, y: (30, 40, 50))
                write_bmp24(ev_b3 / f'{name}.bmp', 10, 10, lambda x, y: (30, 40, 50))
                (ev_a3 / f'{name}.txt').write_text(txt_no_won + won_line, encoding='latin-1')
                (ev_b3 / f'{name}.txt').write_text(txt_no_won + won_line, encoding='latin-1')
            rep3 = iced_compare.compare_runs(
                ev_a3, ev_b3, base / 'out_won_dup', expected_size=(10, 10),
                expected_milestones=tuple(n for n, _ in ms_specs),
            )
            self.assertFalse(rep3['passed'])
            self.assertIn('hollow milestone',
                          rep3['milestones']['host-internet-create-account']['content_mismatch_reason'])

            # 4. Distinct pixels + matching wonstate -> PASS
            ev_a4, ev_b4 = base / 'won_ok_a', base / 'won_ok_b'
            ev_a4.mkdir()
            ev_b4.mkdir()
            for idx, (name, won_line) in enumerate(ms_specs):
                c = (30 + idx * 40, 40 + idx * 30, 50 + idx * 20)
                write_bmp24(ev_a4 / f'{name}.bmp', 10, 10, lambda x, y, col=c: col)
                write_bmp24(ev_b4 / f'{name}.bmp', 10, 10, lambda x, y, col=c: col)
                (ev_a4 / f'{name}.txt').write_text(txt_no_won + won_line, encoding='latin-1')
                (ev_b4 / f'{name}.txt').write_text(txt_no_won + won_line, encoding='latin-1')
            rep4 = iced_compare.compare_runs(
                ev_a4, ev_b4, base / 'out_won_ok', expected_size=(10, 10),
                expected_milestones=tuple(n for n, _ in ms_specs),
            )
            self.assertTrue(rep4['passed'], rep4['failures'])

    def test_expected_tour_form_and_iced_top_form_check(self):
        """Tour milestones must match EXPECTED_TOUR_FORM on A, B, and iced_top_form on B."""
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            txt_ok_a = (
                'form 11 controls 300\n'
                'stack 12 6 11\n'
                'game ms 1000 ticks 30 over 0 players 2 map 1 local 0\n'
                'selection 0 -\n'
            )
            txt_ok_b = txt_ok_a + 'iced_top_form 11\n'
            ev_a, ev_b = make_pair(base, 'gameplay', diff_pixels=0, txt_a=txt_ok_a, txt_b=txt_ok_b)
            rep = iced_compare.compare_runs(ev_a, ev_b, base / 'out_ok', expected_size=(10, 10),
                                            expected_milestones=('gameplay',), exercise='tour')
            self.assertTrue(rep['passed'])

            # B is drawing Civ Builder (form 7) while toolkit top form is 11 -> must FAIL on iced_top_form
            txt_stale_b = txt_ok_a + 'iced_top_form 7\n'
            ev_a, ev_b = make_pair(base, 'gameplay', diff_pixels=0, txt_a=txt_ok_a, txt_b=txt_stale_b)
            rep = iced_compare.compare_runs(ev_a, ev_b, base / 'out_stale_iced', expected_size=(10, 10),
                                            expected_milestones=('gameplay',), exercise='tour')
            self.assertFalse(rep['passed'])
            self.assertFalse(rep['milestones']['gameplay']['state_match'])
            self.assertIn('iced_top_form mismatch: expected 11 for gameplay (B_iced=7)',
                          rep['milestones']['gameplay']['state_mismatch_reason'])

            # Both A and B captured Civ Builder (form 7) instead of gameplay (form 11) -> must FAIL on expected form
            txt_wrong_form = (
                'form 7 controls 40\n'
                'stack 12 6 11 7\n'
                'game ms 1000 ticks 30 over 0 players 2 map 1 local 0\n'
                'selection 0 -\n'
            )
            ev_a, ev_b = make_pair(base, 'gameplay', diff_pixels=0, txt_a=txt_wrong_form, txt_b=txt_wrong_form)
            rep = iced_compare.compare_runs(ev_a, ev_b, base / 'out_wrong_form', expected_size=(10, 10),
                                            expected_milestones=('gameplay',), exercise='tour')
            self.assertFalse(rep['passed'])
            self.assertFalse(rep['milestones']['gameplay']['state_match'])
            self.assertIn('expected form 11 for gameplay (A=7, B=7)',
                          rep['milestones']['gameplay']['state_mismatch_reason'])



import iced_compare_reference as icref  # noqa: E402


def reference_runs(base, frames, size=(20, 10), txt=''):
    """Four evidence folders (A, B, A blank, B blank) from `frames`: {milestone: (a_fn, b_fn, ab_fn, bb_fn)}."""
    dirs = [base / d for d in ('a', 'b', 'ab', 'bb')]
    for d in dirs:
        d.mkdir(parents=True, exist_ok=True)
    for name, fns in frames.items():
        for d, fn in zip(dirs, fns):
            write_bmp24(d / f'{name}.bmp', size[0], size[1], fn)
            (d / f'{name}.txt').write_text(txt, encoding='latin-1', newline='\n')
    return dirs


GREY = lambda x, y: (40, 40, 40)   # noqa: E731
# "text": a white glyph at (2..5, 2..4); its blank capture is the grey background
TEXT = lambda x, y: (250, 250, 250) if 2 <= x < 5 and 2 <= y < 4 else (40, 40, 40)   # noqa: E731


class IcedReferenceTests(unittest.TestCase):
    """The frozen references (tools/iced_compare_reference.py): the PNG codec, the freeze, the gate, the ratchet."""

    def test_only_the_three_frozen_won_launch_stacks_retire_form_30(self):
        for name, old, new in (
            ('host-pause-menu-mp', [12, 30, 11, 28], [12, 11, 28]),
            ('host-splash-mp', [12, 30, 23], [12, 23]),
            ('joiner-splash-mp', [12, 30, 23], [12, 23]),
        ):
            a = dict(form=old[-1], stack=old, view=iced_compare.EXPECTED_VIEWS[name], pt=60, selection=[])
            b = dict(a, stack=new)
            with self.subTest(name=name):
                check = iced_compare.check_milestone_state
                self.assertEqual(check(name, a, b, True, 'won', frozen_reference=True), (True, None))
                self.assertEqual(check(name, a, a, True, 'won'), (True, None))
                for left, right in ((old, old), (new, new), (None, None), (old, None), (old, new[1:]),
                                    (old, new + [30]), (old, [12, 9] + new[1:]), ([30, 12] + old[2:], new),
                                    (old + [30], new), (new, old), (old, new[::-1])):
                    ok, why = check(name, dict(a, stack=left), dict(b, stack=right), True, 'won',
                                    frozen_reference=True)
                    self.assertFalse(ok, (left, right))
                    self.assertIn('stack mismatch', why)
                for result in (check(name, a, b, True, 'won'),
                               check(name, a, b, True, 'iced', frozen_reference=True),
                               check('other-mp', a, b, True, 'won', frozen_reference=True)):
                    self.assertFalse(result[0])
                    self.assertIn('stack mismatch', result[1])
                for change in (dict(pt=59), dict(selection=[7]), dict(view='other'), dict(form=30)):
                    self.assertFalse(check(name, a, dict(b, **change), True, 'won', frozen_reference=True)[0])
                self.assertEqual(a['stack'], old)
                self.assertEqual(b['stack'], new)

    def test_png_roundtrip_rgb_and_grey(self):
        rows = [bytes((x * 7 + y * 13 + c) & 0xff for x in range(9) for c in range(3)) for y in range(5)]
        w, h, ch, back = icref.read_png(icref.png_bytes(9, 5, rows))
        self.assertEqual((w, h, ch), (9, 5, 3))
        self.assertEqual(back, rows)
        mask = bytearray((x + y) % 3 == 0 for y in range(4) for x in range(6))
        self.assertEqual(icref.mask_of_png(icref.mask_png(6, 4, mask)), (6, 4, mask))

    def test_delta_restores_b(self):
        a = (3, 2, [bytes([1, 2, 3] * 3), bytes([250, 251, 252] * 3)])
        b = (3, 2, [bytes([1, 2, 3] * 3), bytes([4, 5, 6] * 3)])
        self.assertEqual(icref.undelta(a, icref.delta_rows(a, b)), b)
        self.assertEqual(icref.delta_rows(a, a), [bytes(9), bytes(9)])

    def freeze(self, base, frames, **k):
        root = base / 'refs'
        dirs = reference_runs(base / 'freeze', frames, **{key: v for key, v in k.items() if key == 'txt'})
        iced_compare.freeze('t', *dirs, source='test', root=root, expected=tuple(frames), size=(20, 10))
        return root

    def gate(self, base, root, frames, name='live', txt=''):
        dirs = reference_runs(base / name, {n: (GREY, b, GREY, bb) for n, (b, bb) in frames.items()}, txt=txt)
        return iced_compare.reference_gate('t', dirs[1], dirs[3], base / f'out-{name}', root=root,
                                           expected=tuple(frames))

    def test_freeze_then_the_same_b_passes_with_no_drift(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            root = self.freeze(base, {'m': (TEXT, TEXT, GREY, GREY)})
            manifest = icref.load_manifest(root / 'manifest.json')
            entry = manifest['exercises']['t']['milestones']['m']
            self.assertEqual(entry['measured']['total_pct'], 0.0)
            self.assertEqual(icref.verify_hashes(manifest, root), [])
            rep = self.gate(base, root, {'m': (TEXT, GREY)})
            self.assertTrue(rep['passed'], rep['failures'])
            self.assertEqual(rep['milestones']['m']['drift'], dict(total_pct=0.0, text_pct=0.0, non_text_pct=0.0,
                                                                   world_pct=0.0))

    def test_text_change_fails_the_drift_check_only(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            root = self.freeze(base, {'m': (TEXT, TEXT, GREY, GREY)})
            # the glyph drawn brighter: 6 of 200 pixels differ, all text (3% > the drift's 0.20% text)
            bright = lambda x, y: (200, 120, 250) if 2 <= x < 5 and 2 <= y < 4 else (40, 40, 40)   # noqa: E731
            rep = self.gate(base, root, {'m': (bright, GREY)})
            self.assertFalse(rep['passed'])
            issues = rep['milestones']['m']['issues']
            self.assertTrue(any('drift from frozen B: text' in i for i in issues), issues)
            self.assertFalse(any('non-text' in i for i in issues), issues)

    def test_non_text_change_fails_parity_and_drift(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            root = self.freeze(base, {'m': (GREY, GREY, GREY, GREY)})
            box = lambda x, y: (40, 200, 40) if x >= 15 and y >= 5 else (40, 40, 40)   # noqa: E731
            rep = self.gate(base, root, {'m': (box, box)})
            issues = rep['milestones']['m']['issues']
            self.assertFalse(rep['passed'])
            self.assertTrue(any(i.startswith('total ') for i in issues), issues)
            self.assertTrue(any('drift from frozen B: non-text' in i for i in issues), issues)
            self.assertTrue(any(i.startswith('non-text ') for i in issues), issues)

    def test_text_only_exception_is_fixed_at_the_freeze(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            # A's text and B's differ (8 of 200 pixels: 4%, all text): an approved text-only exception
            b_text = lambda x, y: (250, 250, 250) if 4 <= x < 7 and 2 <= y < 4 else (40, 40, 40)   # noqa: E731
            root = self.freeze(base, {'m': (TEXT, b_text, GREY, GREY)})
            entry = icref.load_manifest(root / 'manifest.json')['exercises']['t']['milestones']['m']
            self.assertTrue(entry['text_exception'])
            self.assertEqual(entry['measured']['non_text_pct'], 0.0)
            rep = self.gate(base, root, {'m': (b_text, GREY)})
            self.assertTrue(rep['passed'], rep['failures'])

    def test_a_rebaselined_b_passes_with_no_drift_and_stores_a_shared_a_as_a_difference(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            root = self.freeze(base, {'m': (TEXT, TEXT, GREY, GREY), 'n': (TEXT, TEXT, GREY, GREY)})
            manifest = icref.load_manifest(root / 'manifest.json')
            # n's A equals m's: stored as its (zero) difference from m's
            self.assertEqual(manifest['exercises']['t']['milestones']['n'].get('a_base'), 'm')
            # one glyph column drawn brighter: 2 of 200 pixels (1%, within A's limit), all text
            bright = lambda x, y: (200, 120, 250) if x == 2 and 2 <= y < 4 else TEXT(x, y)   # noqa: E731
            dirs = reference_runs(base / 'new', {'m': (GREY, bright, GREY, GREY)})
            iced_compare.rebaseline_b('t', ['m'], dirs[1], dirs[3], root=root)
            rep = self.gate(base, root, {'m': (bright, GREY), 'n': (TEXT, GREY)})
            self.assertTrue(rep['passed'], rep['failures'])
            self.assertEqual(rep['milestones']['m']['drift']['total_pct'], 0.0)
            old, new = manifest, icref.load_manifest(root / 'manifest.json')
            self.assertEqual([k for k, _ in icref.ratchet_violations(old, new)], ['approval'])

    def test_a_new_milestone_is_added_beside_the_frozen_ones_and_is_no_loosening(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            root = self.freeze(base, {'m': (TEXT, TEXT, GREY, GREY)})
            old = icref.load_manifest(root / 'manifest.json')
            dirs = reference_runs(base / 'new', {'m': (GREY, GREY, GREY, GREY), 'n': (TEXT, TEXT, GREY, GREY)})
            iced_compare.freeze('t', *dirs, source='later', root=root, expected=('m', 'n'), size=(20, 10), add=['n'])
            new = icref.load_manifest(root / 'manifest.json')
            self.assertEqual(new['exercises']['t']['milestones']['m'], old['exercises']['t']['milestones']['m'])
            self.assertIn('n', new['exercises']['t']['milestones'])
            # its A equals the frozen m's: stored as the difference from it, and read back whole
            ms = new['exercises']['t']['milestones']
            self.assertEqual(ms['n'].get('a_base'), 'm')
            self.assertEqual(icref.load_a(ms['n'], root, ms), icref.load_a(ms['m'], root, ms))
            self.assertEqual(icref.ratchet_violations(old, new), [])
            self.assertEqual(icref.verify_hashes(new, root), [])
            with self.assertRaisesRegex(ValueError, 'never replaced'):
                iced_compare.freeze('t', *dirs, root=root, expected=('m', 'n'), size=(20, 10), add=['m'])

    def test_freeze_refuses_a_failing_milestone_and_a_second_freeze(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            box = lambda x, y: (40, 200, 40) if x >= 15 and y >= 5 else (40, 40, 40)   # noqa: E731
            dirs = reference_runs(base / 'bad', {'m': (GREY, box, GREY, box)})
            with self.assertRaisesRegex(ValueError, 'cannot freeze'):
                iced_compare.freeze('t', *dirs, root=base / 'refs', expected=('m',), size=(20, 10))
            root = self.freeze(base, {'m': (GREY, GREY, GREY, GREY)})
            dirs = reference_runs(base / 'again', {'m': (GREY, GREY, GREY, GREY)})
            with self.assertRaisesRegex(ValueError, 'never replaced'):
                iced_compare.freeze('t', *dirs, root=root, expected=('m',), size=(20, 10))

    def test_tampered_reference_fails(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            root = self.freeze(base, {'m': (GREY, GREY, GREY, GREY)})
            manifest = icref.load_manifest(root / 'manifest.json')
            a = root / manifest['exercises']['t']['milestones']['m']['files']['a']['path']
            a.write_bytes(icref.png_bytes(20, 10, [bytes([90] * 60)] * 10))
            self.assertTrue(icref.verify_hashes(manifest, root))
            with self.assertRaisesRegex(ValueError, 'does not match its hash'):
                self.gate(base, root, {'m': (GREY, GREY)})

    def test_missing_live_milestone_fails(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            root = self.freeze(base, {'m': (GREY, GREY, GREY, GREY), 'n': (TEXT, TEXT, GREY, GREY)})
            rep = self.gate(base, root, {'m': (GREY, GREY)})
            self.assertFalse(rep['passed'])
            self.assertIn('missing in the live run', rep['milestones']['n']['issues'])

    def test_in_game_milestone_compares_its_ui_regions_only(self):
        """A difference in the world (outside the HUD's panels and the top screen's widgets) is reported, not
        failed; one inside a panel fails."""
        hud = 'iced_drawn 9 Hud\niced 0 hud_food 400 300 200 40\niced 1 hud_minimap 860 560 160 160\n'
        regions, holes = icref.ui_regions(True, False, hud)
        self.assertIn([400, 300, 600, 340], regions)
        self.assertNotIn([860, 560, 1020, 720], regions)
        # a dialog over the world: its widgets' box grown by the panel's margin
        dialog = 'iced_drawn 9 Hud PauseMenu\niced 0 a 400 300 200 40\niced 1 b 400 360 200 40\n'
        self.assertIn([376, 276, 624, 424], icref.ui_regions(True, False, dialog)[0])
        # all UI: the post-game, a screen covering the frame, a milestone not in game
        self.assertEqual(icref.ui_regions(True, True, '')[0], None)
        self.assertEqual(icref.ui_regions(True, False, 'iced_drawn 9 Hud SaveGame\n')[0], None)
        self.assertEqual(icref.ui_regions(False, False, 'iced 0 x 1 1 1 1\n')[0], None)
        regions, holes = icref.ui_regions(True, False, hud)
        w, h = 1024, 768
        mask = icref.region_mask(w, h, regions, holes)
        self.assertEqual(mask[10 * w + 500], 1)      # the top bar
        self.assertEqual(mask[300 * w + 100], 0)     # the world
        self.assertEqual(mask[320 * w + 500], 1)     # the dialog's button
        self.assertEqual(mask[600 * w + 900], 0)     # the minimap's picture
        self.assertEqual(mask[600 * w + 840], 1)     # the minimap's frame
        diff = bytearray(w * h)
        diff[300 * w + 100] = diff[10 * w + 500] = 1
        st = icref.split_stats(diff, bytearray(w * h), mask, float(w * h))
        self.assertEqual(st['total_pct'], round(100.0 / (w * h), 4))
        self.assertEqual(st['world_pct'], round(100.0 / (w * h), 4))


def manifest_of(**milestones):
    files = lambda tag: {k: dict(path=f'{k}.png', sha256=f'{k}-{tag}', bytes=1) for k in   # noqa: E731
                         ('a', 'a_ink', 'b_delta', 'b_ink')}
    ms = {}
    for name, spec in milestones.items():
        spec = dict(spec)
        f = files('0')
        for k in ('a', 'b_delta'):
            if k in spec:
                f[k]['sha256'] = spec.pop(k)
        ms[name] = dict(files=f, measured=dict(non_text_pct=spec.pop('non_text', 0.1)), state_a={},
                        text_exception=spec.pop('exception', False), ui_regions=spec.pop('regions', None),
                        ui_holes=None)
    return dict(format=1, limits=dict(icref.LIMITS), exercises=dict(iced=dict(milestones=ms)))


class IcedReferenceRatchetTests(unittest.TestCase):
    """The gate cannot be loosened silently."""

    def test_unchanged_manifest_has_no_violation(self):
        m = manifest_of(x={})
        self.assertEqual(icref.ratchet_violations(m, m), [])

    def test_each_loosening_is_a_violation(self):
        old = manifest_of(x={}, y={})
        cases = []
        grown = manifest_of(x={}, y={})
        grown['limits']['max_diff_pct'] = 2.5
        cases.append((grown, 'limit max_diff_pct grew'))
        gone = manifest_of(x={})
        cases.append((gone, 'milestone iced/y removed'))
        noisy = manifest_of(x={'non_text': 0.3}, y={})
        cases.append((noisy, 'frozen non-text grew'))
        excepted = manifest_of(x={'exception': True}, y={})
        cases.append((excepted, 'text-only exception added'))
        narrowed = manifest_of(x={'regions': [[0, 0, 10, 10]]}, y={})
        cases.append((narrowed, 'UI regions changed'))
        rebased = manifest_of(x={'b_delta': 'new'}, y={})
        cases.append((rebased, 'frozen B (b_delta) changed'))
        for new, text in cases:
            v = icref.ratchet_violations(old, new)
            self.assertTrue(any(kind == 'approval' and text in t for kind, t in v), (text, v))
        tighter = manifest_of(x={}, y={})
        tighter['limits']['drift_text_pct'] = 0.1
        self.assertEqual(icref.ratchet_violations(old, tighter), [])

    def test_frozen_a_is_never_replaced(self):
        v = icref.ratchet_violations(manifest_of(x={}), manifest_of(x={'a': 'other'}))
        self.assertEqual([k for k, _ in v], ['never'])

    def test_overrides_region_limits_and_expected_milestones(self):
        m = manifest_of(x={})
        v = icref.ratchet_violations(m, m, overrides_old={}, overrides_new={'x': dict(max_diff=3.0, reason='r')})
        self.assertTrue(any('override added' in t for _, t in v))
        rl = {'editor': (('tab body', (0, 0, 1, 1), 5.0),)}
        v = icref.ratchet_violations(m, m, region_limits_old=rl,
                                     region_limits_new={'editor': (('tab body', (0, 0, 1, 1), 6.0),)})
        self.assertTrue(any('region limit editor/tab body' in t for _, t in v))
        v = icref.ratchet_violations(m, m, expected_old={'iced': ('a', 'b')}, expected_new={'iced': ('a',)})
        self.assertTrue(any('expected milestone iced/b removed' in t for _, t in v))

    def test_default_overrides_stay_empty(self):
        self.assertEqual(iced_compare.DEFAULT_OVERRIDES, {})

    def test_archived_toolkit_evidence_is_never_synthesized(self):
        with patch.object(iced_compare, 'run') as run, patch.object(iced_compare, 'freeze') as freeze:
            for args in ([], ['--a', 'a'], ['--b', 'b'], ['--a', 'a', '--b', 'b', '--text-mask'],
                         ['--a', 'a', '--b', 'b', '--b-blank', 'bb'], ['--reference', '--a', 'a'],
                         ['--freeze'], ['--freeze', '--a', 'a'], ['--freeze', '--a-blank', 'ab'],
                         ['--reference', '--all-switches'], ['--reference', '--switch', 'old']):
                with self.subTest(args=args), patch('sys.stderr'), self.assertRaises(SystemExit) as cm:
                    iced_compare.main(['--exercise', 'iced', *args])
                self.assertEqual(cm.exception.code, 2)
            run.assert_not_called()
            freeze.assert_not_called()
            iced_compare.main(['--exercise', 'iced', '--freeze', '--a', 'a', '--a-blank', 'ab',
                               '--b', 'b', '--b-blank', 'bb'])
            run.assert_not_called()
            freeze.assert_called_once_with('iced', pathlib.Path('a'), [pathlib.Path('b')],
                                           pathlib.Path('ab'), [pathlib.Path('bb')], source='', add=None)

    def test_xvfb_does_not_connect_to_the_parent_wayland_session(self):
        desktop = {'WAYLAND_DISPLAY': 'wayland-0', 'WAYLAND_SOCKET': '5', 'EE_HARNESS_SLOT': '0'}
        with patch.dict(os.environ, desktop, clear=True), patch.object(sys, 'platform', 'linux'), \
                patch.object(iced_compare.shutil, 'which', return_value='/usr/bin/xvfb-run'), \
                patch.object(iced_compare.subprocess, 'run') as launch:
            launch.return_value = iced_compare.subprocess.CompletedProcess([], 0, 'EVIDENCE live\nRESULT PASS iced\n', '')
            iced_compare.run('iced', None, [], 'test')
            self.assertEqual(launch.call_args.args[0][0], 'xvfb-run')
            for name in ('WAYLAND_DISPLAY', 'WAYLAND_SOCKET'):
                self.assertNotIn(name, launch.call_args.kwargs['env'])
                self.assertEqual(os.environ[name], desktop[name])
            os.environ['DISPLAY'] = ':0'
            iced_compare.run('iced', None, [], 'test')
            self.assertNotIn('xvfb-run', launch.call_args.args[0])
            for name in ('WAYLAND_DISPLAY', 'WAYLAND_SOCKET'):
                self.assertEqual(launch.call_args.kwargs['env'][name], desktop[name])

    def test_live_reference_uses_only_normal_and_blank_iced_captures(self):
        with patch.object(iced_compare, 'reference_gate', return_value={'passed': False}) as gate, \
                patch.object(iced_compare.subprocess, 'run') as launch, patch.dict(os.environ, {'EE_HARNESS_SLOT': '0'}):
            launch.side_effect = [iced_compare.subprocess.CompletedProcess([], 0, f'EVIDENCE {folder}\nRESULT PASS iced\n', '')
                                  for folder in ('live', 'blank')]
            self.assertEqual(iced_compare.main(['--exercise', 'iced', '--reference', '--out', 'out']), 1)
            self.assertEqual(launch.call_count, 2)
            normal, blank = launch.call_args_list
            self.assertEqual(normal.args, blank.args)
            self.assertFalse(any('ui_iced.' in arg for arg in normal.args[0]))
            self.assertNotIn(iced_compare.BLANK_GLYPHS_ENV, normal.kwargs['env'])
            self.assertEqual(blank.kwargs['env'][iced_compare.BLANK_GLYPHS_ENV], '1')
            gate.assert_called_once_with('iced', pathlib.Path('live'), pathlib.Path('blank'), pathlib.Path('out'))

    def test_reference_mode_takes_no_limit_from_the_command_line(self):
        for flags in (['--max-diff', '3'], ['--tolerance', '12'], ['--override', 'x=5:why'], ['--mask-pad', '3']):
            with self.assertRaises(SystemExit) as cm, open(os.devnull, 'w') as null:
                stderr, sys.stderr = sys.stderr, null
                try:
                    iced_compare.main(['--reference', '--exercise', 'iced', '--b', '.', '--b-blank', '.'] + flags)
                finally:
                    sys.stderr = stderr
            self.assertEqual(cm.exception.code, 2, flags)

    def test_committed_references_match_the_manifest(self):
        self.assertTrue(icref.MANIFEST.is_file(), f'{icref.MANIFEST_REL} missing')
        manifest = icref.load_manifest()
        self.assertEqual(icref.verify_hashes(manifest), [])
        self.assertEqual(manifest['limits'], icref.LIMITS)
        for exercise, ex in manifest['exercises'].items():
            self.assertEqual(sorted(ex['milestones']), sorted(iced_compare.EXPECTED_MILESTONES[exercise]), exercise)

    def test_ratchet_against_the_branches(self):
        """The committed manifest and iced_compare's limits against origin/main's and origin/rust's (each that has a
        manifest): a loosening fails unless a commit since that base carries an `Owner-approved:` line; a changed
        frozen A always fails. EE_ICED_RATCHET_BASES names other bases (comma-separated)."""
        bases = [b for b in os.environ.get('EE_ICED_RATCHET_BASES', 'origin/main,origin/rust').split(',') if b]
        manifest = icref.load_manifest()
        checked = 0
        for base in bases:
            text = icref.file_at(base, icref.MANIFEST_REL)
            if text is None:
                continue
            checked += 1
            # (its __file__ is this checkout's: the base's module finds its folder, and only its constants are read)
            ns = {'__name__': 'iced_compare_base', '__file__': iced_compare.__file__}
            source = icref.file_at(base, 'tools/iced_compare.py')
            if source:
                exec(compile(source, f'{base}:tools/iced_compare.py', 'exec'), ns)
            v = icref.ratchet_violations(
                json.loads(text), manifest, overrides_old=ns.get('DEFAULT_OVERRIDES', {}),
                overrides_new=iced_compare.DEFAULT_OVERRIDES, region_limits_old=ns.get('REGION_LIMITS'),
                region_limits_new=iced_compare.REGION_LIMITS, expected_old=ns.get('EXPECTED_MILESTONES'),
                expected_new=iced_compare.EXPECTED_MILESTONES)
            never = [t for k, t in v if k == 'never']
            self.assertEqual(never, [], f'against {base}')
            approved = icref.owner_approved(base)
            if v and not approved:
                self.fail(f'against {base}: the gate loosened without an Owner-approved: line: '
                          + '; '.join(t for _, t in v))
        if not checked:
            self.skipTest(f'no base with {icref.MANIFEST_REL} among {bases}')


if __name__ == '__main__':
    unittest.main()
