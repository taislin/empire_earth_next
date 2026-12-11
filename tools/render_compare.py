"""The renderer's reference scenes (docs/progress/renderer-simplification-plan.md R1): play a set, compare two runs.

  python -I tools/render_compare.py run --set core [--label A] [--config block.key=VALUE ...] [--data TREE]
                                        [--only SESSION ...] [--into RUN] [--iced]
  python -I tools/render_compare.py compare RUN_A RUN_B [--out DIR] [--tolerance 8]
  python -I tools/render_compare.py ab --set core [--a-config KEY=VAL ...] [--b-config KEY=VAL ...] [--data TREE]
                                       [--iced]

`run` plays every session of a set (tools/harness/render_scenes.py SETS) through the fixture driver
(fixture_game.py --exercise scenes, each through a harness slot: tools/harness/slot.py) into
build/render_compare/runs/<time>-<label>/<session>/: one <shot>.bmp per shot, taken with the simulation halted at
the shot's PT, the graphics thread's clock frozen and the pointer held, so the same build, data and seed give the
same frames. `compare` writes, for every shot the two runs share, <shot>.png (A | B | the difference: black where
equal, brighter where they differ) and report.md / report.json (each shot's share of differing pixels, any channel
off by more than --tolerance, their box and the largest channel difference). `ab` runs A and B and compares them.

Stability: two runs of one build (`ab` with no configs) must differ nowhere; a shot whose two captures in one run
differed is flagged "unsteady" (the frame moved while everything was held: a time source not yet pinned).
The iced switches: every run pins the in-game iced screens off (RENDERER_PINS: the HUD and the scenario editor's;
the game's default since iced Phase 3 is every switch on), so a renderer comparison draws the old UI the references
(build/render_compare/runs/20261208-*) show and compares the world, not the toolkit. `--iced` leaves the game's
defaults (the re-baseline before P3-7: docs/progress/renderer-simplification-plan.md "render_compare and the iced
switches"). A session's own or a --config pin of the same switch comes later and wins.
Pure Python: no image library (tools/iced_compare.py's BMP reader and PNG writer).
"""

import argparse
import json
import pathlib
import re
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
sys.path.insert(0, str(ROOT / 'tools'))
sys.path.insert(0, str(ROOT / 'tools' / 'harness'))
import iced_compare  # noqa: E402  (read_bmp, write_png)
import render_scenes  # noqa: E402


# the in-game iced screens pinned off in every renderer run (crates/ee_game/src/app/settings.rs `ui_iced`): the
# HUD (iced Phase 3 turned it on: the references show the old one, and `ui-world2d`'s box select does not settle under
# it) and the scenario editor's shell, subscreens and triggers, and the campaign editor
RENDERER_PINS = (
    'ui_iced.hud=false',
    'ui_iced.scenario_editor=false',
    'ui_iced.editor_subscreens=false',
    'ui_iced.editor_triggers=false',
    'ui_iced.campaign_editor=false',
)


def session_configs(session, configs, iced=False):
    """A session's --config pins: the renderer pins (none with `iced`), the session's own, then the run's (the last
    pin of a switch wins, as in the config file)."""
    return ([] if iced else list(RENDERER_PINS)) + list(session.get('config', ())) + list(configs)


def run_set(set_name, label, configs, data, extra, owner, only=(), into=None, iced=False):
    """Every session of the set (or those named in `only`) played into one run folder (a new one, or `into`: an
    earlier run's, its other sessions kept) -> the folder. The iced screens are pinned off (RENDERER_PINS) unless
    `iced`."""
    sessions = [s for s in render_scenes.SETS[set_name] if not only or s['name'] in only]
    out = into or ROOT / 'build' / 'render_compare' / 'runs' / f'{time.strftime("%Y%m%d-%H%M%S")}-{label}'
    out.mkdir(parents=True, exist_ok=True)
    meta = dict(set=set_name, label=label, configs=configs, data=data, iced=iced, sessions={})
    if into and (into / 'run.json').exists():
        meta = json.loads((into / 'run.json').read_text())
    for session in sessions:
        folder = out / session['name']
        cmd = [sys.executable, '-I', 'tools/harness/slot.py', 'run', '--owner', owner, '--',
               sys.executable, '-I', 'tools/harness/fixture_game.py', '--exercise', 'scenes',
               '--scenes', f'{set_name}:{session["name"]}', '--seed', str(session.get('seed', render_scenes.SEED)),
               '--pt-rate', str(render_scenes.PT_RATE), '--time-factor', render_scenes.TIME_FACTOR,
               '--timeout', '1200', '--out', str(folder)]
        if data:
            cmd += ['--data', data]
        for c in session_configs(session, configs, iced):
            cmd += ['--config', c]
        cmd += extra
        print(f'run {label} {session["name"]}: {" ".join(cmd[9:])}', flush=True)
        text = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, errors='replace').stdout
        result = re.findall(r'^RESULT .*', text, re.M)
        print('  ', result[-1] if result else 'no RESULT line', flush=True)
        meta['sessions'][session['name']] = result[-1] if result else None
        if not result or not result[-1].startswith('RESULT PASS'):
            (out / 'run.json').write_text(json.dumps(meta, indent=2) + '\n')
            sys.exit(f'{session["name"]}: the run failed; evidence {folder}\n{text[-3000:]}')
    (out / 'run.json').write_text(json.dumps(meta, indent=2) + '\n')
    print(f'RUN {out}', flush=True)
    return out


def shots_of(run):
    """{shot name: (bmp path, summary row)} of a run folder (every session's shots)."""
    found = {}
    for summary in sorted(run.glob('*/summary.json')):
        rows = {r['milestone']: r for r in json.loads(summary.read_text()).get('shots', [])}
        for name, row in rows.items():
            path = summary.parent / f'{name}.bmp'
            if path.exists():
                found[name] = (path, row)
    return found


def difference(a, b, tolerance):
    """iced_compare.compare plus the largest channel difference."""
    rows, w, h, stats = iced_compare.compare(a, b, tolerance)
    worst = 0
    wa, ha, ra = a
    _, hb, rb = b
    for y in range(min(ha, hb)):
        if ra[y] != rb[y]:
            worst = max(worst, max(abs(p - q) for p, q in zip(ra[y], rb[y])))
    stats['max_delta'] = worst
    return rows, w, h, stats


def region_diff(a, b, box, tolerance):
    """Differing pixel share and max channel delta inside box (x0, y0, x1, y1)."""
    wa, ha, ra = a
    wb, hb, rb = b
    x0, y0, x1, y1 = max(0, box[0]), max(0, box[1]), min(wa, wb, box[2]), min(ha, hb, box[3])
    diff, total, worst = 0, 0, 0
    for y in range(y0, y1):
        row_a, row_b = ra[y], rb[y]
        for x in range(x0, x1):
            i = x * 3
            d = max(abs(row_a[i] - row_b[i]), abs(row_a[i + 1] - row_b[i + 1]), abs(row_a[i + 2] - row_b[i + 2]))
            if d > worst:
                worst = d
            if d > tolerance:
                diff += 1
            total += 1
    return dict(box=[x0, y0, x1, y1], differing=diff, total=total, share=diff / total if total else 0.0, max_delta=worst)


def glow_mask(img, band=(0.05, 0.80), min_red=90, min_excess=30):
    """The largest 8-connected patch of glowing red pixels (R >= min_red and R - max(G, B) >= min_excess) inside the
    frame's vertical band (fractions of the height: the HUD's top bar and bottom panel kept out) -> its pixels
    [(x, y), ...] (empty when none). Found from the picture itself, so the region follows the scene at any capture
    size or aspect."""
    w, h, rows = img
    y0, y1 = int(h * band[0]), int(h * band[1])
    glow = set()
    for y in range(y0, y1):
        row = rows[y]
        for x in range(w):
            r, g, b = row[3 * x], row[3 * x + 1], row[3 * x + 2]
            if r >= min_red and r - max(g, b) >= min_excess:
                glow.add((x, y))
    best = []
    while glow:
        stack = [glow.pop()]
        patch = []
        while stack:
            x, y = stack.pop()
            patch.append((x, y))
            for dy in (-1, 0, 1):
                for dx in (-1, 0, 1):
                    n = (x + dx, y + dy)
                    if n in glow:
                        glow.remove(n)
                        stack.append(n)
        if len(patch) > len(best):
            best = patch
    return best


def glow_diff(a, b, tolerance, min_area):
    """The volcano crater's glow, located in A (the reference: glow_mask) and compared in B: the share of the patch's
    pixels B draws off by more than `tolerance` in any channel. A patch smaller than `min_area` (a share of A's frame)
    means the reference shows no crater glow: reported as not found (a failure, so the check never passes vacuously)."""
    wa, ha, ra = a
    wb, hb, rb = b
    patch = glow_mask(a)
    if (wa, ha) != (wb, hb) or len(patch) < min_area * wa * ha:
        return dict(found=False, pixels=len(patch), size=[wa, ha], size_b=[wb, hb], differing=0, share=1.0,
                    box=None, max_delta=0)
    diff, worst = 0, 0
    for x, y in patch:
        i = 3 * x
        pa, pb = ra[y], rb[y]
        d = max(abs(pa[i] - pb[i]), abs(pa[i + 1] - pb[i + 1]), abs(pa[i + 2] - pb[i + 2]))
        worst = max(worst, d)
        diff += d > tolerance
    xs, ys = [p[0] for p in patch], [p[1] for p in patch]
    return dict(found=True, pixels=len(patch), size=[wa, ha], differing=diff, share=diff / len(patch),
                box=[min(xs), min(ys), max(xs) + 1, max(ys) + 1], max_delta=worst)


# Named per-shot region assertions: {shot: [(label, max_share, min_area), ...]}, each region located from the
# reference picture (glow_mask), so they hold at any capture size (the Windows harness captures 1382x866, Linux
# 1280x1024). `stone-volcano-later` crater: the lava glow (an additive red sprite in the crater, clipped by its rim)
# that Effects-pass regressions lose (the pale grey crater of 0acc2ec91..b4df9ea1a and of 36b992b3f..d94d72fd4 on
# Windows), whose area is too small for whole-frame thresholds.
REGION_CHECKS = {
    'stone-volcano-later': [
        ('crater', 0.05, 0.001),
    ],
}


def region_failures_of(name, img_a, img_b, tolerance, stats):
    """Runs the shot's REGION_CHECKS into stats['regions'] -> (printed notes, failure lines)."""
    notes, failures = [], []
    for label, max_share, min_area in REGION_CHECKS.get(name, ()):
        rstat = glow_diff(img_a, img_b, tolerance, min_area)
        rstat['max_share'] = max_share
        rstat['passed'] = rstat['found'] and rstat['share'] <= max_share
        stats.setdefault('regions', {})[label] = rstat
        status = 'PASS' if rstat['passed'] else 'FAIL'
        found = '' if rstat['found'] else ' not found in A'
        notes.append(f'  {label} {rstat["share"]:.4%} ({status}{found}, max {max_share:.2%})')
        if not rstat['passed']:
            failures.append(f'{name} region {label} {rstat["box"]} ({rstat["pixels"]} px{found}): '
                            f'{rstat["share"]:.4%} > {max_share:.2%} (max delta {rstat["max_delta"]})')
    return notes, failures


def compare_runs(run_a, run_b, out, tolerance):
    a_shots, b_shots = shots_of(run_a), shots_of(run_b)
    names = [n for n in a_shots if n in b_shots]
    if not names:
        sys.exit(f'no shot in both {run_a} and {run_b}')
    out.mkdir(parents=True, exist_ok=True)
    report = dict(a=str(run_a), b=str(run_b), tolerance=tolerance, shots={},
                  only_a=sorted(set(a_shots) - set(b_shots)), only_b=sorted(set(b_shots) - set(a_shots)))
    lines = ['# render compare', '', f'- A: `{run_a}`', f'- B: `{run_b}`',
             f'- tolerance {tolerance}; images: A | B | difference', '',
             '| shot | PT | differing | max delta | box (x0, y0, x1, y1) | steady A/B | image |',
             '|---|---|---|---|---|---|---|']
    region_failures = []
    for name in names:
        (path_a, row_a), (path_b, row_b) = a_shots[name], b_shots[name]
        img_a, img_b = iced_compare.read_bmp(path_a), iced_compare.read_bmp(path_b)
        rows, w, h, stats = difference(img_a, img_b, tolerance)
        iced_compare.write_png(out / f'{name}.png', w, h, rows)
        stats.update(pt_a=row_a.get('pt'), pt_b=row_b.get('pt'), steady_a=row_a.get('steady'),
                     steady_b=row_b.get('steady'))
        mm = row_a.get('minimap') or row_b.get('minimap')
        if mm and 'box' in mm:
            stats['minimap'] = region_diff(img_a, img_b, mm['box'], tolerance)
        region_notes, failures = region_failures_of(name, img_a, img_b, tolerance, stats)
        region_failures += failures
        report['shots'][name] = stats
        box = ', '.join(map(str, stats['box'])) if stats['box'] else '-'
        steady = f'{"yes" if stats["steady_a"] else "NO"}/{"yes" if stats["steady_b"] else "NO"}'
        pt = stats['pt_a'] if stats['pt_a'] == stats['pt_b'] else f'{stats["pt_a"]}/{stats["pt_b"]}'
        lines.append(f'| {name} | {pt} | {stats["share"]:.4%} | {stats["max_delta"]} | {box} | {steady} | '
                     f'[{name}.png]({name}.png) |')
        mm_note = f'  mm {stats["minimap"]["share"]:.4%}' if 'minimap' in stats else ''
        print(f'{name:28} {stats["share"]:8.4%}  max {stats["max_delta"]:3}  box {box}  steady {steady}{mm_note}'
              f'{"".join(region_notes)}', flush=True)
    for side in ('only_a', 'only_b'):
        if report[side]:
            lines.append(f'\n{side}: {", ".join(report[side])}')
    if region_failures:
        lines.append('\n## Region check failures\n')
        for f in region_failures:
            lines.append(f'- {f}')
    report['region_failures'] = region_failures
    (out / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    (out / 'report.md').write_text('\n'.join(lines) + '\n')
    print(f'COMPARE {out}', flush=True)
    if region_failures:
        sys.exit('REGION CHECK FAILED:\n  ' + '\n  '.join(region_failures))
    return report


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest='cmd', required=True)
    r = sub.add_parser('run', help='play a set')
    r.add_argument('--set', required=True, choices=sorted(render_scenes.SETS))
    r.add_argument('--label', default='run')
    r.add_argument('--config', action='append', default=[], help='block.key=VALUE in the fresh config.yaml')
    r.add_argument('--only', action='append', default=[], metavar='SESSION', help='play only these sessions')
    r.add_argument('--into', type=pathlib.Path, help="an earlier run's folder: the sessions played again into it")
    c = sub.add_parser('compare', help='compare two runs')
    c.add_argument('a', type=pathlib.Path)
    c.add_argument('b', type=pathlib.Path)
    b = sub.add_parser('ab', help='run A and B, then compare them')
    b.add_argument('--set', required=True, choices=sorted(render_scenes.SETS))
    b.add_argument('--a-config', action='append', default=[])
    b.add_argument('--b-config', action='append', default=[])
    for p in (r, b):
        p.add_argument('--data', help='the data tree (fixture_game.py --data)')
        p.add_argument('--owner', default='render-compare', help='the harness slot owner')
        p.add_argument('--iced', action='store_true',
                       help="the game's ui_iced defaults (every switch on), not RENDERER_PINS")
        p.add_argument('extra', nargs='*', help='after --: more fixture_game.py options')
    for p in (c, b):
        p.add_argument('--out', type=pathlib.Path, help='default build/render_compare/<time>')
        p.add_argument('--tolerance', type=int, default=8, help='a channel difference counted as equal (default 8)')
    a = ap.parse_args()
    if a.cmd == 'run':
        run_set(a.set, a.label, a.config, a.data, a.extra, a.owner, a.only, a.into, a.iced)
        return
    if a.cmd == 'ab':
        run_a = run_set(a.set, 'A', a.a_config, a.data, a.extra, a.owner, iced=a.iced)
        run_b = run_set(a.set, 'B', a.b_config, a.data, a.extra, a.owner, iced=a.iced)
    else:
        run_a, run_b = a.a, a.b
    out = a.out or ROOT / 'build' / 'render_compare' / time.strftime('%Y%m%d-%H%M%S')
    compare_runs(run_a, run_b, out, a.tolerance)


if __name__ == '__main__':
    main()
