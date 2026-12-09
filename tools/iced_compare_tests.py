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
                txt = f'form {20 + idx} controls 5\nstack 12 {20 + idx}\n'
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

    def test_per_region_diff_limits_catch_wrong_region_under_global_threshold(self):
        with tempfile.TemporaryDirectory() as td:
            base = pathlib.Path(td)
            w, h = 100, 100
            ev_a, ev_b = base / 'a', base / 'b'
            ev_a.mkdir()
            ev_b.mkdir()

            # 1. Trigger conditions detail pane (x=0..74, y=78..91 -> 74x13 = 962 px = 9.6% of screen):
            #    Make 18.9% of the detail pane differ (1.82% full-screen, PASSES 2.0% global limit)
            #    but EXCEEDS the 10.0% per-region detail pane limit -> FAIL!
            txt_a = 'form 4294967295 controls 5\nstack 12 9 4294967295\neditor tab 4 trigger_sub 1\n'
            txt_b = txt_a + 'iced_editor_tab 4 iced_trigger_sub 1\n'
            write_bmp24(ev_a / 'editor-triggers-conditions.bmp', w, h, lambda x, y: (30, 40, 50))
            write_bmp24(
                ev_b / 'editor-triggers-conditions.bmp', w, h,
                lambda x, y: (220, 40, 50) if (0 <= x < 14 and 78 <= y < 91) else (30, 40, 50),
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
        """Swapping any calibrated milestone with a distinct wrong-view peer capture must fail every REGION_LIMITS entry.

        Each milestone is rendered as a realistic synthetic UI layout (distinct control boxes, list frames,
        headers, and text rows on the same parchment/chrome backdrop — never parameterized by `max_pct`).
        """
        import iced_region_calibrate

        w, h = 256, 192
        parchment = (232, 220, 185)
        frame_dark = (72, 56, 36)
        panel_fill = (212, 196, 158)
        list_bg = (36, 44, 62)
        accent_fill = (166, 128, 64)
        ink = (28, 22, 16)
        ink_light = (238, 232, 210)

        def new_canvas(bg=parchment):
            return [bytearray(bytes(bg) * w) for _ in range(h)]

        def fill_rect(rows, fx0, fy0, fx1, fy1, color):
            x0, y0 = max(0, int(fx0 * w)), max(0, int(fy0 * h))
            x1, y1 = min(w, int(fx1 * w)), min(h, int(fy1 * h))
            r, g, b = color
            for y in range(y0, y1):
                row = rows[y]
                for x in range(x0, x1):
                    i = x * 3
                    row[i], row[i + 1], row[i + 2] = r, g, b

        def draw_box(rows, fx0, fy0, fx1, fy1, fill, border=frame_dark):
            fill_rect(rows, fx0, fy0, fx1, fy1, border)
            fill_rect(rows, fx0 + 1 / w, fy0 + 1 / h, fx1 - 1 / w, fy1 - 1 / h, fill)

        def draw_text_rows(rows, fx0, fy0, fx1, fy1, color, step_px=5, bar_px=2):
            x0, y0 = max(0, int(fx0 * w)), max(0, int(fy0 * h))
            x1, y1 = min(w, int(fx1 * w)), min(h, int(fy1 * h))
            r, g, b = color
            for y in range(y0 + 2, y1 - 1):
                if (y - y0) % step_px < bar_px:
                    row = rows[y]
                    for x in range(x0 + 3, max(x0 + 3, x1 - 3)):
                        i = x * 3
                        row[i], row[i + 1], row[i + 2] = r, g, b

        def finish(rows):
            return (w, h, [bytes(r) for r in rows])

        # Build distinct, realistic synthetic captures for every milestone and wrong-view peer.
        def build_editor_map(variant=0):
            rows = new_canvas((48, 72, 42))
            draw_box(rows, 0.0, 598 / 768, 1.0, 1.0, parchment)
            if variant == 0:
                draw_box(rows, 0.03, 0.80, 0.36, 0.96, panel_fill)
                draw_text_rows(rows, 0.04, 0.81, 0.35, 0.95, ink)
                draw_box(rows, 0.40, 0.80, 0.78, 0.96, accent_fill)
            else:
                draw_box(rows, 0.03, 0.80, 0.24, 0.96, accent_fill)
                draw_box(rows, 0.28, 0.80, 0.56, 0.96, list_bg)
                draw_text_rows(rows, 0.29, 0.81, 0.55, 0.95, ink_light)
                draw_box(rows, 0.60, 0.80, 0.80, 0.96, panel_fill)
            return finish(rows)

        def build_editor_terrain():
            rows = new_canvas((48, 72, 42))
            draw_box(rows, 0.0, 598 / 768, 1.0, 1.0, parchment)
            draw_box(rows, 0.02, 0.79, 0.44, 0.98, list_bg)
            draw_text_rows(rows, 0.03, 0.80, 0.43, 0.97, ink_light, step_px=4, bar_px=2)
            draw_box(rows, 0.48, 0.79, 0.82, 0.98, accent_fill)
            draw_text_rows(rows, 0.50, 0.80, 0.80, 0.97, ink, step_px=6, bar_px=3)
            return finish(rows)

        def build_editor_players():
            rows = new_canvas(parchment)
            draw_box(rows, 0.02, 0.04, 0.76, 0.76, panel_fill)
            draw_box(rows, 0.04, 0.08, 0.74, 0.16, accent_fill)
            draw_text_rows(rows, 0.05, 0.18, 0.72, 0.74, ink, step_px=7, bar_px=3)
            return finish(rows)

        def build_triggers_base():
            rows = new_canvas((48, 72, 42))
            draw_box(rows, 0.0, 456 / 768, 1.0, 1.0, parchment)
            draw_box(rows, 0.01, 0.61, 0.30, 0.95, list_bg)
            return rows

        def build_triggers_tab():
            rows = build_triggers_base()
            draw_text_rows(rows, 0.02, 0.63, 0.28, 0.78, ink_light)
            return finish(rows)

        def build_triggers_conditions():
            rows = build_triggers_base()
            draw_box(rows, 0.33, 0.60, 0.98, 0.77, panel_fill)
            draw_text_rows(rows, 0.35, 0.62, 0.96, 0.75, ink)
            # Lower condition detail panel (x=0..760, y=602..700): player attribute form
            draw_box(rows, 0.02, 0.79, 0.42, 0.90, list_bg)
            draw_text_rows(rows, 0.03, 0.80, 0.40, 0.89, ink_light)
            draw_box(rows, 0.46, 0.79, 0.72, 0.90, accent_fill)
            return finish(rows)

        def build_triggers_effects():
            rows = build_triggers_base()
            draw_box(rows, 0.33, 0.60, 0.98, 0.77, panel_fill)
            draw_text_rows(rows, 0.35, 0.62, 0.96, 0.75, ink)
            # Lower effect detail panel (x=0..760, y=602..700): object effect controls shifted right
            draw_box(rows, 0.02, 0.79, 0.26, 0.90, accent_fill)
            draw_box(rows, 0.30, 0.79, 0.73, 0.90, list_bg)
            draw_text_rows(rows, 0.32, 0.80, 0.71, 0.89, ink_light, step_px=4, bar_px=2)
            return finish(rows)

        def build_triggers_areas():
            rows = build_triggers_base()
            draw_box(rows, 0.33, 0.60, 0.64, 0.77, accent_fill)
            draw_box(rows, 0.67, 0.60, 0.98, 0.77, list_bg)
            draw_text_rows(rows, 0.68, 0.62, 0.96, 0.75, ink_light)
            draw_box(rows, 0.02, 0.79, 0.72, 0.90, panel_fill)
            return finish(rows)

        def build_civ_builder():
            rows = new_canvas((42, 34, 28))
            draw_box(rows, 0.50, 0.26, 0.76, 0.82, list_bg)
            draw_text_rows(rows, 0.52, 0.28, 0.74, 0.80, ink_light, step_px=5, bar_px=2)
            return finish(rows)

        def build_civ_save():
            rows = new_canvas((42, 34, 28))
            draw_box(rows, 0.30, 0.20, 0.70, 0.80, panel_fill)
            draw_box(rows, 0.34, 0.30, 0.66, 0.62, accent_fill)
            return finish(rows)

        def build_civ_choice():
            rows = new_canvas((42, 34, 28))
            draw_box(rows, 0.12, 0.16, 0.88, 0.84, parchment)
            draw_text_rows(rows, 0.16, 0.22, 0.84, 0.78, ink, step_px=6, bar_px=3)
            return finish(rows)

        def build_main_menu():
            rows = new_canvas((24, 30, 52))
            draw_box(rows, 0.35, 0.25, 0.65, 0.75, accent_fill)
            return finish(rows)

        captures = {
            'editor': build_editor_map(variant=0),
            'editor-map-tab': build_editor_map(variant=1),
            'editor-terrain-tab': build_editor_terrain(),
            'editor-players-tab': build_editor_players(),
            'editor-triggers-tab': build_triggers_tab(),
            'editor-triggers-conditions': build_triggers_conditions(),
            'editor-triggers-effects': build_triggers_effects(),
            'editor-triggers-areas': build_triggers_areas(),
            'civ-builder': build_civ_builder(),
            'civ-save': build_civ_save(),
            'civ-choice': build_civ_choice(),
            'main-menu': build_main_menu(),
        }

        for milestone, regions in iced_compare.REGION_LIMITS.items():
            img_a = captures[milestone]
            # Right view passes
            failures_ok = iced_compare.check_content_assertions({milestone: img_a}, {milestone: img_a}, tolerance=8)
            self.assertNotIn(milestone, failures_ok, f'right view for {milestone!r} should pass, got {failures_ok}')

            # Every wrong-view peer must fail every region limit configured on this milestone
            for peer in iced_region_calibrate.WRONG_VIEW_PEERS[milestone]:
                img_wrong_b = captures[peer]
                failures = iced_compare.check_content_assertions(
                    {milestone: img_a}, {milestone: img_wrong_b}, tolerance=8,
                )
                self.assertIn(
                    milestone, failures,
                    f'wrong view {peer!r} for {milestone!r} must fail REGION_LIMITS',
                )
                for label, box_frac, max_pct in regions:
                    pct = iced_compare._region_diff_pct(img_a, img_wrong_b, box_frac, tolerance=8)
                    self.assertGreater(
                        pct, max_pct,
                        f'wrong view {peer!r} for {milestone!r} region {label!r}: diff {pct:.2f}% <= limit {max_pct:.2f}%',
                    )
                    self.assertTrue(
                        any(f"region {label!r} diff" in reason and 'exceeds limit' in reason
                            for reason in failures[milestone]),
                        f'expected region {label!r} failure for {milestone!r} vs {peer!r}, got {failures[milestone]}',
                    )

    def test_calibration_json_matches_region_limits_and_catches_all_wrong_views(self):
        """Committed docs/progress/iced-region-calibration.json must cover every REGION_LIMITS entry
        and prove every limit is strictly below its real wrong-view diff."""
        cal_path = iced_compare.ROOT / 'docs' / 'progress' / 'iced-region-calibration.json'
        self.assertTrue(cal_path.is_file(), f'missing calibration data {cal_path}')
        cal = json.loads(cal_path.read_text(encoding='utf-8'))
        self.assertTrue(cal['all_limits_pass_right_view'], 'calibration reports right-view failure')
        self.assertTrue(cal['all_limits_catch_wrong_views'], 'calibration reports uncaught wrong view')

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
                self.assertLess(
                    limit_pct, entry['min_wrong_view_diff_pct'],
                    f'{milestone}/{label}: limit {limit_pct}% is not strictly below real wrong-view diff '
                    f'{entry["min_wrong_view_diff_pct"]}%',
                )
                self.assertTrue(
                    entry['catches_all_wrong_views'],
                    f'{milestone}/{label}: calibration entry did not catch all wrong views',
                )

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
            self.assertTrue(data['all_limits_catch_wrong_views'])
            self.assertEqual(len(data['regions']), sum(len(v) for v in iced_compare.REGION_LIMITS.values()))
            for e in data['regions']:
                self.assertEqual(e['right_view_diff_pct'], 0.0)
                self.assertEqual(e['min_wrong_view_diff_pct'], 100.0)


if __name__ == '__main__':
    unittest.main()
