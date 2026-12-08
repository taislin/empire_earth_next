"""Side by side: the toolkit's screens against their iced versions (docs/progress/iced-migration-plan.md, "Playbook").

  python -I tools/iced_compare.py --switch ui_iced.main_menu [--switch ...] [--exercise tour] [--data TREE]
  python -I tools/iced_compare.py --a EVIDENCE_DIR --b EVIDENCE_DIR        # two runs already made

Runs the fixture driver's exercise twice through a harness slot (tools/harness/slot.py): A with the switches off
(the toolkit draws), B with them on (iced draws), extra fixture_game.py options after `--`. Then, for every
milestone capture (`<name>.bmp`) the two runs share, writes `<name>.png` into the output folder: A | B | the
difference (black where equal, brighter where they differ), and `report.md` / `report.json`: each milestone's
share of differing pixels (any channel off by more than --tolerance), its limit (--max-diff or per-milestone
override with a reason), gameplay state match (PT and selection), PASS/FAIL verdict, and the box around differing
pixels.

With --text-mask it also runs both sides with EE_TEST_BLANK_GLYPHS=1 (every glyph empty, the layout unchanged):
the pixels where a capture differs from its blank one are text, and the report splits each milestone's difference
into the part inside that text mask and the part outside it (non-text), plus the blank captures' own difference.

Exits non-zero when any milestone exceeds its allowed threshold or any gameplay milestone has mismatched state
(PT or selection) between A and B. Pure Python: no image library.
"""

import argparse
import json
import math
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import time
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
GAME_FORM = 11

# All 29 ui_iced config switches (crates/ee_game/src/app/settings.rs).
ALL_ICED_SWITCHES = (
    'ui_iced.main_menu',
    'ui_iced.single_player',
    'ui_iced.settings',
    'ui_iced.random_map',
    'ui_iced.campaign',
    'ui_iced.load_save',
    'ui_iced.scenario_picker',
    'ui_iced.pause_menu',
    'ui_iced.chat_log',
    'ui_iced.post_game',
    'ui_iced.civ_builder',
    'ui_iced.hud',
    'ui_iced.save_game',
    'ui_iced.game_tools',
    'ui_iced.scenario_intro',
    'ui_iced.diplomacy',
    'ui_iced.scenario_editor',
    'ui_iced.custom_campaign',
    'ui_iced.campaign_scenario',
    'ui_iced.civ_choice',
    'ui_iced.chat_input',
    'ui_iced.splash',
    'ui_iced.editor_subscreens',
    'ui_iced.campaign_editor',
    'ui_iced.editor_triggers',
    'ui_iced.lan_lobby',
    'ui_iced.won_internet',
    'ui_iced.won_dialogs',
    'ui_iced.won_staging',
)

# Built-in per-milestone overrides: {milestone_name: {"max_diff": float_percent, "reason": str}}.
# Empty by default so --max-diff (2.0%) is enforced on every milestone unless explicitly overridden with a reason.
DEFAULT_OVERRIDES = {}

# Expected milestones per exercise. Any expected milestone missing from either or both runs is a hard FAIL.
EXPECTED_MILESTONES = {
    'tour': (
        'gameplay',
        'main-menu',
        'random-map-setup',
        'settings-audio',
        'settings-closed',
        'settings-interface',
        'settings-video',
        'single-player',
    ),
    'iced': (
        'campaign-editor',
        'campaign-picker',
        'campaign-scenario',
        'chat-input',
        'chat-log',
        'civ-builder',
        'civ-choice',
        'civ-save',
        'custom-campaign',
        'diplomacy',
        'editor',
        'editor-map-tab',
        'editor-players-tab',
        'editor-terrain-tab',
        'editor-triggers-areas',
        'editor-triggers-conditions',
        'editor-triggers-effects',
        'editor-triggers-tab',
        'game-tools',
        'hud',
        'hud-selected',
        'load-game',
        'main-menu',
        'pause-menu',
        'post-game',
        'random-map-setup',
        'save-game',
        'scenario-intro',
        'scenario-picker',
        'settings-audio',
        'settings-interface',
        'settings-video',
        'single-player',
        'splash',
    ),
    'won': (
        'host-create-dialog',
        'host-lan-screen',
        'host-lobby-open',
        'host-staging-host',
        'host-staging-ready',
        'joiner-lan-list',
        'joiner-lan-screen',
        'joiner-lobby-open',
        'joiner-staging-joiner',
    ),
}


def read_bmp(path):
    """(width, height, rows of RGB bytes, top first) of a 24- or 32-bit BMP (the fixture's frames)."""
    d = path.read_bytes()
    off = struct.unpack('<I', d[10:14])[0]
    w, h = struct.unpack('<ii', d[18:26])
    bpp = struct.unpack('<H', d[28:30])[0]
    if bpp not in (24, 32):
        raise ValueError(f'{path}: {bpp}-bit BMP')
    bp = bpp // 8
    stride = (w * bp + 3) & ~3
    rows = []
    for y in range(abs(h)):
        src = (abs(h) - 1 - y) if h > 0 else y
        r = d[off + src * stride: off + src * stride + w * bp]
        row = bytearray(w * 3)
        row[0::3] = r[2::bp]
        row[1::3] = r[1::bp]
        row[2::3] = r[0::bp]
        rows.append(bytes(row))
    return w, abs(h), rows


def write_png(path, w, h, rows):
    def chunk(t, b):
        return struct.pack('>I', len(b)) + t + b + struct.pack('>I', zlib.crc32(t + b))
    raw = b''.join(b'\x00' + r for r in rows)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(raw, 6)) + chunk(b'IEND', b''))


def compare(a, b, tolerance):
    """The side-by-side rows and the difference's statistics of two captures (B padded or cut to A's size)."""
    wa, ha, ra = a
    wb, hb, rb = b
    w, h = wa, ha
    gap = bytes([40, 40, 40]) * 8
    rows, differ, box = [], 0, None
    for y in range(h):
        row_a = ra[y]
        row_b = (rb[y] if y < hb else b'')[:w * 3].ljust(w * 3, b'\x00')
        diff = bytearray(w * 3)
        for x in range(w):
            i = x * 3
            d = max(abs(row_a[i] - row_b[i]), abs(row_a[i + 1] - row_b[i + 1]), abs(row_a[i + 2] - row_b[i + 2]))
            if d > tolerance:
                differ += 1
                v = min(255, 64 + d * 4)
                diff[i] = v
                diff[i + 1] = v // 3
                diff[i + 2] = v // 3
                box = (x, y, x, y) if box is None else (min(box[0], x), min(box[1], y), max(box[2], x), max(box[3], y))
        rows.append(row_a + gap + row_b + gap + bytes(diff))
    share = differ / (w * h)
    return rows, w * 3 + 16, h, dict(share=share, diff_pct=round(share * 100.0, 4), pixels=differ, box=box,
                                     size_a=[wa, ha], size_b=[wb, hb])


BLANK_GLYPHS_ENV = 'EE_TEST_BLANK_GLYPHS'


def _padded(rows, hb, w, h):
    return [((rows[y] if y < hb else b'')[:w * 3].ljust(w * 3, b'\x00')) for y in range(h)]


def differing(a, b, tolerance):
    """The mask (bytearray, 1 per pixel, A's size) of the pixels where B differs from A by more than tolerance."""
    wa, ha, ra = a
    _, hb, rb = b
    w, h = wa, ha
    pb = _padded(rb, hb, w, h)
    mask = bytearray(w * h)
    for y in range(h):
        row_a, row_b = ra[y], pb[y]
        base = y * w
        for x in range(w):
            i = x * 3
            if max(abs(row_a[i] - row_b[i]), abs(row_a[i + 1] - row_b[i + 1]),
                   abs(row_a[i + 2] - row_b[i + 2])) > tolerance:
                mask[base + x] = 1
    return mask


def dilate(mask, w, h, pad):
    """mask grown by pad pixels in every direction (a square neighbourhood). Rows as integers, one byte a pixel."""
    if pad <= 0:
        return bytearray(mask)
    full = (1 << (8 * w)) - 1
    rows = []
    for y in range(h):
        v = int.from_bytes(mask[y * w:(y + 1) * w], 'big')
        g = v
        for k in range(1, pad + 1):
            g |= (v << (8 * k)) | (v >> (8 * k))
        rows.append(g & full)
    out = bytearray()
    for y in range(h):
        g = 0
        for yy in range(max(0, y - pad), min(h, y + pad + 1)):
            g |= rows[yy]
        out += g.to_bytes(w, 'big')
    return out


def text_mask_stats(a, b, a_blank, b_blank, tolerance, pad=1):
    """The A/B difference split by a real text mask.

    a_blank / b_blank are the same screens captured with EE_TEST_BLANK_GLYPHS (every glyph empty, the layout
    unchanged). The text pixels of each side are where its capture differs from its blank capture; the mask is their
    union grown by pad pixels. Returns the shares (percent of the screen) of: the A/B difference inside and outside
    the mask, the mask itself, and the blank captures' own difference (the screens with all text gone: chrome).
    """
    w, h = a[0], a[1]
    n = float(w * h) or 1.0
    ink_a = differing(a, a_blank, tolerance)
    ink_b = differing(b, b_blank, tolerance)
    union = bytearray(x | y for x, y in zip(ink_a, ink_b))
    mask = dilate(union, w, h, pad)
    diff = differing(a, b, tolerance)
    chrome = differing(a_blank, b_blank, tolerance)
    total = sum(diff)
    inside = sum(1 for d, m in zip(diff, mask) if d and m)
    outside = total - inside
    return dict(
        pad=pad,
        total_pixels=total,
        text_pixels=inside,
        non_text_pixels=outside,
        chrome_pixels=sum(chrome),
        total_pct=round(total * 100.0 / n, 4),
        text_pct=round(inside * 100.0 / n, 4),
        non_text_pct=round(outside * 100.0 / n, 4),
        chrome_pct=round(sum(chrome) * 100.0 / n, 4),
        mask_pct=round(sum(mask) * 100.0 / n, 4),
        ink_a_pct=round(sum(ink_a) * 100.0 / n, 4),
        ink_b_pct=round(sum(ink_b) * 100.0 / n, 4),
    ), mask


def masked_rows(a, b, mask, tolerance):
    """A | B | the difference outside the text mask (text pixels dimmed blue), for looking at the non-text residue."""
    wa, ha, ra = a
    w, h = wa, ha
    pb = _padded(b[2], b[1], w, h)
    gap = bytes([40, 40, 40]) * 8
    rows = []
    for y in range(h):
        row_a, row_b = ra[y], pb[y]
        out = bytearray(w * 3)
        for x in range(w):
            i = x * 3
            d = max(abs(row_a[i] - row_b[i]), abs(row_a[i + 1] - row_b[i + 1]), abs(row_a[i + 2] - row_b[i + 2]))
            if mask[y * w + x]:
                out[i + 2] = 60 if d > tolerance else 24
            elif d > tolerance:
                v = min(255, 64 + d * 4)
                out[i], out[i + 1], out[i + 2] = v, v // 3, v // 3
        rows.append(row_a + gap + row_b + gap + bytes(out))
    return rows, w * 3 + 16, h


def _parse_ids(count_str, ids_str):
    if ids_str == '-':
        return []
    return [int(v) for v in ids_str.split(',')][:int(count_str)]


def parse_ui_state(text):
    """Extract form, stack, PT (ticks), and selection from a fixture <milestone>.txt dump."""
    info = dict(form=None, stack=None, pt=None, selection=None)
    for line in text.splitlines():
        p = line.split()
        try:
            if p[:1] == ['form'] and len(p) >= 2:
                info['form'] = int(p[1])
            elif p[:1] == ['stack'] and len(p) >= 2:
                info['stack'] = [int(v) for v in p[1:]]
            elif p[:2] == ['game', 'ms'] and len(p) >= 5 and p[3] == 'ticks':
                info['pt'] = int(p[4])
            elif p[:1] == ['selection'] and len(p) == 3:
                info['selection'] = _parse_ids(p[1], p[2])
        except (IndexError, ValueError):
            pass
    return info


def load_summary_milestones(ev_dir):
    """Load per-milestone metadata from summary.json (or milestones.json fallback) -> {name: row}."""
    for fname in ('summary.json', 'milestones.json'):
        p = ev_dir / fname
        if not p.is_file():
            continue
        try:
            data = json.loads(p.read_text(encoding='utf-8'))
        except (OSError, ValueError):
            continue
        rows = data.get('milestones', []) if isinstance(data, dict) else data
        if isinstance(rows, list):
            return {r['milestone']: r for r in rows if isinstance(r, dict) and 'milestone' in r}
    return {}


def find_bmps(ev_dir):
    """Collect milestone BMPs in ev_dir (and host/joiner subdirs for lan_game/won runs) -> {stem: Path}."""
    found = {}
    for p in sorted(ev_dir.glob('*.bmp')):
        found[p.stem] = p
    for sub in ('host', 'joiner'):
        sub_dir = ev_dir / sub
        if sub_dir.is_dir():
            for p in sorted(sub_dir.glob('*.bmp')):
                found.setdefault(p.stem, p)
    return found


def milestone_state(ev_dir, name, summary_map, bmp_path=None):
    """Combine summary.json metadata and <name>.txt dump for a single milestone -> dict(form, stack, pt, selection)."""
    state = dict(form=None, stack=None, pt=None, selection=None)
    txt = bmp_path.with_suffix('.txt') if bmp_path is not None else (ev_dir / f'{name}.txt')
    if txt.is_file():
        state.update(parse_ui_state(txt.read_text(encoding='latin-1', errors='replace')))
    row = summary_map.get(name)
    if isinstance(row, dict):
        if row.get('form') is not None:
            state['form'] = int(row['form'])
        if row.get('stack') is not None:
            state['stack'] = [int(v) for v in row['stack']]
        if row.get('pt') is not None:
            state['pt'] = int(row['pt'])
        if row.get('selection') is not None:
            state['selection'] = [int(v) for v in row['selection']]
    return state


def is_gameplay_milestone(state_a, state_b):
    """True when the milestone is on the game form (11) or an in-game dialog stacked over form 11."""
    for st in (state_a, state_b):
        if st.get('form') == GAME_FORM:
            return True
        stack = st.get('stack')
        if stack and GAME_FORM in stack:
            return True
    return False


def check_gameplay_state(state_a, state_b):
    """Verify PT and selection match between A and B -> (matched: bool, reason: str or None)."""
    pt_a, pt_b = state_a.get('pt'), state_b.get('pt')
    sel_a, sel_b = state_a.get('selection'), state_b.get('selection')
    issues = []
    if pt_a is None or pt_b is None:
        issues.append(f'missing PT (A={pt_a}, B={pt_b})')
    elif pt_a != pt_b:
        issues.append(f'PT mismatch (A={pt_a}, B={pt_b})')
    if sel_a is None or sel_b is None:
        issues.append(f'missing selection (A={sel_a}, B={sel_b})')
    elif sorted(sel_a) != sorted(sel_b):
        issues.append(f'selection mismatch (A={sorted(sel_a)}, B={sorted(sel_b)})')
    if issues:
        return False, '; '.join(issues)
    return True, None


def validate_override_entry(name, entry):
    if not isinstance(entry, dict):
        raise ValueError(f'override for {name!r} must be an object with max_diff and reason')
    if 'max_diff' not in entry or 'reason' not in entry:
        raise ValueError(f'override for {name!r} must specify both max_diff and reason')
    val = float(entry['max_diff'])
    if not math.isfinite(val) or val < 0.0:
        raise ValueError(f'override for {name!r} has invalid max_diff: {entry["max_diff"]!r}')
    reason = str(entry['reason']).strip()
    if not reason:
        raise ValueError(f'override for {name!r} must include a non-empty reason')
    return dict(max_diff=val, reason=reason)


def parse_cli_override(spec):
    """Parse MILESTONE=MAX_DIFF:REASON into (name, {max_diff, reason})."""
    if '=' not in spec:
        raise ValueError(f'invalid --override {spec!r}: expected MILESTONE=MAX_DIFF:REASON')
    name, rest = spec.split('=', 1)
    name = name.strip()
    if not name or ':' not in rest:
        raise ValueError(f'invalid --override {spec!r}: expected MILESTONE=MAX_DIFF:REASON')
    val_str, reason = rest.split(':', 1)
    return name, validate_override_entry(name, dict(max_diff=float(val_str), reason=reason))


def load_overrides(overrides_path=None, cli_overrides=()):
    """Build the merged per-milestone override table: DEFAULT_OVERRIDES <- JSON file <- CLI --override flags."""
    table = {k: validate_override_entry(k, v) for k, v in DEFAULT_OVERRIDES.items()}
    if overrides_path is not None:
        raw = json.loads(pathlib.Path(overrides_path).read_text(encoding='utf-8'))
        if not isinstance(raw, dict):
            raise ValueError(f'{overrides_path}: expected a JSON object mapping milestone -> {{max_diff, reason}}')
        for k, v in raw.items():
            table[k] = validate_override_entry(k, v)
    for spec in cli_overrides:
        k, v = parse_cli_override(spec)
        table[k] = v
    return table


DEFAULT_SIZE = (1024, 768)


def parse_size(spec):
    """Parse WxH (e.g. '1024x768') into (width, height) positive integers."""
    m = re.fullmatch(r'\s*(\d+)[xX](\d+)\s*', str(spec))
    if not m:
        raise ValueError(f'invalid --size {spec!r}: expected WxH (e.g. 1024x768)')
    w, h = int(m.group(1)), int(m.group(2))
    if w <= 0 or h <= 0:
        raise ValueError(f'invalid --size {spec!r}: width and height must be positive')
    return (w, h)


def run(exercise, switches, on, data, extra, owner, size=DEFAULT_SIZE, blank=False):
    if exercise == 'won':
        driver_cmd = [sys.executable, '-I', 'tools/harness/lan_game.py', '--lobby-only', '--timeout', '900']
    else:
        driver_cmd = [sys.executable, '-I', 'tools/harness/fixture_game.py', '--exercise', exercise, '--timeout', '900']
        if exercise == 'tour' and '--seed' not in extra:
            driver_cmd += ['--seed', '2']
    if data:
        driver_cmd += ['--data', data]
    w, h = size
    if not any('display.window_width' in x or 'display.window_height' in x for x in extra):
        driver_cmd += ['--config', f'display.window_width={w}', '--config', f'display.window_height={h}']
    if not any('display.resolution.' in x for x in extra):
        driver_cmd += ['--config', f'display.resolution.width={w}', '--config', f'display.resolution.height={h}']
    for s in switches:
        driver_cmd += ['--config', f'{s}={"true" if on else "false"}']
    driver_cmd += extra
    if os.environ.get('EE_HARNESS_SLOT'):
        cmd = driver_cmd
    else:
        cmd = [sys.executable, '-I', 'tools/harness/slot.py', 'run', '--owner', owner, '--'] + driver_cmd
    if sys.platform.startswith('linux') and not os.environ.get('DISPLAY') and shutil.which('xvfb-run'):
        cmd = ['xvfb-run', '-a', '-s', '-screen 0 1280x960x24'] + cmd
    label = ('B (iced)' if on else 'A (toolkit)') + (' blank glyphs' if blank else '')
    env = dict(os.environ)
    if blank:
        env[BLANK_GLYPHS_ENV] = '1'
    else:
        env.pop(BLANK_GLYPHS_ENV, None)
    print('run', label, ' '.join(cmd), flush=True)
    res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, errors='replace', env=env)
    out = res.stdout + ('\n' + res.stderr if res.stderr else '')
    result = re.findall(r'^RESULT .*', out, re.M)
    evidence = re.findall(r'^EVIDENCE (.*)$', out, re.M)
    print('  ', result[-1] if result else 'no RESULT line', flush=True)
    if res.returncode != 0 or not evidence or (result and not result[-1].startswith('RESULT PASS')):
        sys.exit(f'run {label} failed (rc={res.returncode}); tail:\n{out[-3000:]}')
    return pathlib.Path(evidence[-1].strip())


def compare_runs(ev_a, ev_b, out, switches=(), tolerance=8, max_diff=2.0, overrides=None, exercise=None,
                 expected_size=DEFAULT_SIZE, ev_a_blank=None, ev_b_blank=None, mask_pad=1,
                 expected_milestones=None):
    """Compare all BMP milestones in ev_a and ev_b, writing PNGs, report.json, and report.md -> report dict."""
    overrides = dict(overrides or {})
    ev_a, ev_b, out = pathlib.Path(ev_a), pathlib.Path(ev_b), pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    bmps_a = find_bmps(ev_a)
    bmps_b = find_bmps(ev_b)
    expected = tuple(EXPECTED_MILESTONES.get(exercise, ()) if expected_milestones is None else expected_milestones)
    all_names = sorted(set(bmps_a) | set(bmps_b) | set(expected))
    if not all_names:
        raise RuntimeError(f'no capture in {ev_a} or {ev_b}')

    with_mask = ev_a_blank is not None and ev_b_blank is not None
    blank_a = find_bmps(pathlib.Path(ev_a_blank)) if with_mask else {}
    blank_b = find_bmps(pathlib.Path(ev_b_blank)) if with_mask else {}
    sum_a = load_summary_milestones(ev_a)
    sum_b = load_summary_milestones(ev_b)

    size_label = f'{expected_size[0]}x{expected_size[1]}' if expected_size is not None else 'any'
    report = dict(
        exercise=exercise,
        a=str(ev_a),
        b=str(ev_b),
        switches=list(switches),
        tolerance=tolerance,
        max_diff=max_diff,
        expected_size=list(expected_size) if expected_size is not None else None,
        expected_milestones=list(expected),
        overrides=overrides,
        a_blank=str(ev_a_blank) if with_mask else None,
        b_blank=str(ev_b_blank) if with_mask else None,
        passed=True,
        failures=[],
        milestones={},
    )
    lines = [
        f'# iced compare{f" ({exercise})" if exercise else ""}',
        '',
        f'- A (toolkit): `{ev_a}`',
        f'- B (iced, {", ".join(switches) or "?"}): `{ev_b}`',
        f'- tolerance {tolerance}; max diff {max_diff:.2f}%; expected size {size_label}; images: A | B | difference',
        '',
        '| milestone | differing | limit | status | reason / notes | box (x0, y0, x1, y1) | image |',
        '|---|---|---|---|---|---|---|',
    ]

    state_mismatches = 0
    size_mismatches = 0
    missing_milestones = 0
    for name in all_names:
        ov = overrides.get(name)
        limit_pct = ov['max_diff'] if ov else max_diff
        override_reason = ov['reason'] if ov else None

        in_a = name in bmps_a
        in_b = name in bmps_b
        if not in_a or not in_b:
            missing_milestones += 1
            if not in_a and not in_b:
                missing_side = 'both'
                reason = 'missing in both runs'
            else:
                missing_side = 'A' if not in_a else 'B'
                reason = f'missing in run {missing_side}'
            report['passed'] = False
            report['failures'].append(f'{name}: {reason}')
            report['milestones'][name] = dict(
                share=None,
                diff_pct=None,
                pixels=None,
                box=None,
                size_a=None,
                size_b=None,
                size_match=None,
                size_mismatch_reason=None,
                missing=missing_side,
                missing_reason=reason,
                limit_pct=limit_pct,
                override_reason=override_reason,
                gameplay=False,
                state_a=None,
                state_b=None,
                state_match=None,
                state_mismatch_reason=None,
                status='FAIL',
            )
            lines.append(f'| {name} | - | {limit_pct:.2f}% | FAIL | {reason} | - | - |')
            print(f'{name:24}      - / {limit_pct:5.2f}%  FAIL  [{reason}]', flush=True)
            continue

        img_a = read_bmp(bmps_a[name])
        img_b = read_bmp(bmps_b[name])
        rows, w, h, stats = compare(img_a, img_b, tolerance)
        write_png(out / f'{name}.png', w, h, rows)
        tm = None
        if with_mask and name in blank_a and name in blank_b:
            tm, mask = text_mask_stats(img_a, img_b, read_bmp(blank_a[name]), read_bmp(blank_b[name]), tolerance,
                                       pad=mask_pad)
            mrows, mw, mh = masked_rows(img_a, img_b, mask, tolerance)
            write_png(out / f'{name}.nontext.png', mw, mh, mrows)
            crows, cw, ch, _ = compare(read_bmp(blank_a[name]), read_bmp(blank_b[name]), tolerance)
            write_png(out / f'{name}.blank.png', cw, ch, crows)

        state_a = milestone_state(ev_a, name, sum_a, bmp_path=bmps_a[name])
        state_b = milestone_state(ev_b, name, sum_b, bmp_path=bmps_b[name])
        gameplay = is_gameplay_milestone(state_a, state_b)
        state_match, state_mismatch_reason = (check_gameplay_state(state_a, state_b) if gameplay else (None, None))

        size_match = True
        size_mismatch_reason = None
        if expected_size is not None:
            ew, eh = expected_size
            wa, ha = stats['size_a']
            wb, hb = stats['size_b']
            if (wa, ha) != (ew, eh) or (wb, hb) != (ew, eh):
                size_match = False
                size_mismatch_reason = f'size mismatch: A={wa}x{ha} B={wb}x{hb} expected={ew}x{eh}'

        diff_pct = stats['share'] * 100.0
        milestone_failures = []
        if not size_match:
            size_mismatches += 1
            milestone_failures.append(size_mismatch_reason)
        if diff_pct > limit_pct:
            milestone_failures.append(f'diff {diff_pct:.2f}% > limit {limit_pct:.2f}%')
        if gameplay and not state_match:
            state_mismatches += 1
            milestone_failures.append(state_mismatch_reason)

        status = 'FAIL' if milestone_failures else 'PASS'
        if milestone_failures:
            report['passed'] = False
            report['failures'].append(f'{name}: {"; ".join(milestone_failures)}')

        stats.update(
            size_match=size_match,
            size_mismatch_reason=size_mismatch_reason,
            missing=None,
            missing_reason=None,
            limit_pct=limit_pct,
            override_reason=override_reason,
            gameplay=gameplay,
            state_a=state_a,
            state_b=state_b,
            state_match=state_match,
            state_mismatch_reason=state_mismatch_reason,
            status=status,
        )
        if tm is not None:
            stats['text_mask'] = tm
        report['milestones'][name] = stats

        notes = []
        if not size_match:
            notes.append(size_mismatch_reason)
        if override_reason:
            notes.append(f'override: {override_reason}')
        if gameplay:
            if state_match:
                notes.append(f'PT {state_a["pt"]}, sel {len(state_a["selection"])}')
            else:
                notes.append(state_mismatch_reason)
        notes_text = '; '.join(notes) if notes else '-'
        box = ', '.join(map(str, stats['box'])) if stats['box'] else '-'
        lines.append(
            f'| {name} | {diff_pct:.2f}% | {limit_pct:.2f}% | {status} | {notes_text} | {box} | [{name}.png]({name}.png) |'
        )
        print(f'{name:24} {diff_pct:6.2f}% / {limit_pct:5.2f}%  {status:4}  box {box}'
              + (f'  [{notes_text}]' if notes_text != '-' else ''), flush=True)

    passed_count = sum(1 for m in report['milestones'].values() if m['status'] == 'PASS')
    failed_count = len(report['milestones']) - passed_count
    report['summary'] = dict(
        total=len(report['milestones']),
        passed=passed_count,
        failed=failed_count,
        state_mismatches=state_mismatches,
        size_mismatches=size_mismatches,
        missing_milestones=missing_milestones,
    )

    if with_mask:
        rows_tm = [(n, m['text_mask']) for n, m in report['milestones'].items() if m.get('text_mask')]
        lines += [
            '',
            '## Text mask (informational; does not alter PASS/FAIL)',
            '',
            f'Text pixels: where a capture differs from the same screen drawn with `{BLANK_GLYPHS_ENV}=1` (every glyph',
            f'empty, the layout unchanged), A and B united, grown by {mask_pad} px. `non-text` is the A/B difference',
            'outside that mask; `blank A/B` compares the two blank captures (the screens with all text gone).',
            'Images: `<name>.nontext.png` (difference outside the mask; text dimmed blue), `<name>.blank.png`.',
            '',
            '| milestone | total | in text mask | non-text | blank A/B | mask | ink A | ink B |',
            '|---|---|---|---|---|---|---|---|',
        ]
        for n, t in rows_tm:
            lines.append(
                f'| {n} | {t["total_pct"]:.2f}% | {t["text_pct"]:.2f}% | {t["non_text_pct"]:.2f}% | '
                f'{t["chrome_pct"]:.2f}% | {t["mask_pct"]:.2f}% | {t["ink_a_pct"]:.2f}% | {t["ink_b_pct"]:.2f}% |'
            )
        missing = [n for n, m in report['milestones'].items() if not m.get('text_mask')]
        if missing:
            lines += ['', f'No blank capture for: {", ".join(missing)}']

    if overrides:
        lines += ['', '## Overrides', '', '| milestone | max_diff | reason |', '|---|---|---|']
        for k, v in sorted(overrides.items()):
            lines.append(f'| {k} | {v["max_diff"]:.2f}% | {v["reason"]} |')

    if report['failures']:
        lines += ['', '## Failures', ''] + [f'- {f}' for f in report['failures']]

    lines += [
        '',
        f'**Summary: {passed_count}/{len(report["milestones"])} passed, {failed_count} failed, '
        f'{state_mismatches} state mismatches, {size_mismatches} size mismatches, '
        f'{missing_milestones} missing (tolerance={tolerance}, max_diff={max_diff:.2f}%, size={size_label})**',
        '',
        f'**Gate: {"PASS" if report["passed"] else "FAIL"}**',
    ]

    with open(out / 'report.json', 'w', encoding='utf-8', newline='\n') as fh:
        fh.write(json.dumps(report, indent=2) + '\n')
    with open(out / 'report.md', 'w', encoding='utf-8', newline='\n') as fh:
        fh.write('\n'.join(lines) + '\n')
    return report


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--switch', action='append', default=[], help='a ui_iced config key (block.key), e.g. ui_iced.main_menu')
    ap.add_argument('--all-switches', action='store_true',
                    help='enable/disable all 29 ui_iced switches (instead of listing each --switch)')
    ap.add_argument('--exercise', default=None,
                    help='fixture_game exercise (tour, iced, ...) or won (lan_game); defaults to tour when running')
    ap.add_argument('--data', help='the data tree (fixture_game.py --data)')
    ap.add_argument('--a', type=pathlib.Path, help='evidence folder of a toolkit run (skips running A)')
    ap.add_argument('--b', type=pathlib.Path, help='evidence folder of an iced run (skips running B)')
    ap.add_argument('--out', type=pathlib.Path, help='default build/iced_compare/<time>')
    ap.add_argument('--tolerance', type=int, default=8, help='a channel difference counted as equal (default 8)')
    ap.add_argument('--max-diff', type=float, default=2.0,
                    help='maximum allowed percentage of differing pixels per milestone (default 2.0)')
    ap.add_argument('--size', default='1024x768', metavar='WxH',
                    help='required capture size WxH for both runs (default 1024x768)')
    ap.add_argument('--text-mask', action='store_true',
                    help=f'also run both sides with {BLANK_GLYPHS_ENV}=1 and report the difference outside the text '
                         'pixels (does not alter PASS/FAIL)')
    ap.add_argument('--a-blank', type=pathlib.Path, help='evidence folder of a blank-glyph toolkit run (--text-mask)')
    ap.add_argument('--b-blank', type=pathlib.Path, help='evidence folder of a blank-glyph iced run (--text-mask)')
    ap.add_argument('--mask-pad', type=int, default=1, help='pixels the text mask grows by (default 1)')
    ap.add_argument('--overrides', type=pathlib.Path,
                    help='JSON file mapping milestone -> {"max_diff": float, "reason": str}')
    ap.add_argument('--override', action='append', default=[], metavar='MILESTONE=MAX_DIFF:REASON',
                    help='per-milestone threshold override with required reason (repeatable)')
    ap.add_argument('--owner', default='iced-compare', help='the harness slot owner')
    ap.add_argument('extra', nargs='*', help='after --: more fixture_game.py / lan_game.py options')
    a = ap.parse_args(argv)
    switches = list(ALL_ICED_SWITCHES) if a.all_switches else list(a.switch)
    if a.all_switches and a.switch:
        for s in a.switch:
            if s not in switches:
                switches.append(s)
    if (a.a is None or a.b is None) and not switches:
        ap.error('--switch or --all-switches is needed to run A or B')
    if (a.text_mask or a.a_blank or a.b_blank) and (a.a_blank is None or a.b_blank is None) and not switches:
        ap.error('--switch or --all-switches is needed to run the blank-glyph captures')
    if not math.isfinite(a.max_diff) or a.max_diff < 0.0:
        ap.error('--max-diff must be a non-negative finite number')
    try:
        expected_size = parse_size(a.size)
    except ValueError as e:
        ap.error(str(e))
    try:
        overrides = load_overrides(a.overrides, a.override)
    except (OSError, ValueError) as e:
        ap.error(str(e))
    need_run = (a.a is None or a.b is None
                or ((a.text_mask or a.a_blank or a.b_blank) and (a.a_blank is None or a.b_blank is None)))
    exercise = a.exercise or ('tour' if need_run else None)
    out = a.out or ROOT / 'build' / 'iced_compare' / time.strftime('%Y%m%d-%H%M%S')
    ev_a = a.a or run(exercise, switches, False, a.data, a.extra, a.owner, size=expected_size)
    ev_b = a.b or run(exercise, switches, True, a.data, a.extra, a.owner, size=expected_size)
    ev_a_blank = ev_b_blank = None
    if a.text_mask or a.a_blank or a.b_blank:
        ev_a_blank = a.a_blank or run(exercise, switches, False, a.data, a.extra, a.owner, size=expected_size,
                                      blank=True)
        ev_b_blank = a.b_blank or run(exercise, switches, True, a.data, a.extra, a.owner, size=expected_size,
                                      blank=True)
    try:
        report = compare_runs(ev_a, ev_b, out, switches=switches, tolerance=a.tolerance,
                              max_diff=a.max_diff, overrides=overrides, exercise=exercise,
                              expected_size=expected_size, ev_a_blank=ev_a_blank, ev_b_blank=ev_b_blank,
                              mask_pad=a.mask_pad)
    except RuntimeError as e:
        sys.exit(str(e))
    print(f'COMPARE {out} {"PASS" if report["passed"] else "FAIL"}')
    return 0 if report['passed'] else 1


if __name__ == '__main__':
    sys.exit(main())
