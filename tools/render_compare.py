"""The renderer's reference scenes (docs/progress/renderer-simplification-plan.md R1): play a set, compare two runs.

  python -I tools/render_compare.py run --set core [--label A] [--config block.key=VALUE ...] [--data TREE]
                                        [--only SESSION ...] [--into RUN]
  python -I tools/render_compare.py compare RUN_A RUN_B [--out DIR] [--tolerance 8]
  python -I tools/render_compare.py ab --set core [--a-config KEY=VAL ...] [--b-config KEY=VAL ...] [--data TREE]

`run` plays every session of a set (tools/harness/render_scenes.py SETS) through the fixture driver
(fixture_game.py --exercise scenes, each through a harness slot: tools/harness/slot.py) into
build/render_compare/runs/<time>-<label>/<session>/: one <shot>.bmp per shot, taken with the simulation halted at
the shot's PT, the graphics thread's clock frozen and the pointer held, so the same build, data and seed give the
same frames. `compare` writes, for every shot the two runs share, <shot>.png (A | B | the difference: black where
equal, brighter where they differ) and report.md / report.json (each shot's share of differing pixels, any channel
off by more than --tolerance, their box and the largest channel difference). `ab` runs A and B and compares them.

Stability: two runs of one build (`ab` with no configs) must differ nowhere; a shot whose two captures in one run
differed is flagged "unsteady" (the frame moved while everything was held: a time source not yet pinned).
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


def run_set(set_name, label, configs, data, extra, owner, only=(), into=None):
    """Every session of the set (or those named in `only`) played into one run folder (a new one, or `into`: an
    earlier run's, its other sessions kept) -> the folder."""
    sessions = [s for s in render_scenes.SETS[set_name] if not only or s['name'] in only]
    out = into or ROOT / 'build' / 'render_compare' / 'runs' / f'{time.strftime("%Y%m%d-%H%M%S")}-{label}'
    out.mkdir(parents=True, exist_ok=True)
    meta = dict(set=set_name, label=label, configs=configs, data=data, sessions={})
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
        for c in list(session.get('config', ())) + list(configs):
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


# Named per-shot region assertions: {shot: [(label, (x0, y0, x1, y1), max_share), ...]}.
# `stone-volcano-later` crater: catches Effects-pass UV-scroll / static-entry regressions
# (e.g. pale-grey crater fill) whose differing area is too small for whole-frame thresholds.
REGION_CHECKS = {
    'stone-volcano-later': [
        ('crater', (385, 200, 505, 282), 0.005),
    ],
}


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
        region_notes = []
        for label, rbox, max_share in REGION_CHECKS.get(name, ()):
            rstat = region_diff(img_a, img_b, rbox, tolerance)
            rstat['max_share'] = max_share
            rstat['passed'] = rstat['share'] <= max_share
            stats.setdefault('regions', {})[label] = rstat
            status = 'PASS' if rstat['passed'] else 'FAIL'
            region_notes.append(f'  {label} {rstat["share"]:.4%} ({status}, max {max_share:.2%})')
            if not rstat['passed']:
                region_failures.append(
                    f'{name} region {label} {rstat["box"]}: {rstat["share"]:.4%} > {max_share:.2%} '
                    f'(max delta {rstat["max_delta"]})'
                )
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
        p.add_argument('extra', nargs='*', help='after --: more fixture_game.py options')
    for p in (c, b):
        p.add_argument('--out', type=pathlib.Path, help='default build/render_compare/<time>')
        p.add_argument('--tolerance', type=int, default=8, help='a channel difference counted as equal (default 8)')
    a = ap.parse_args()
    if a.cmd == 'run':
        run_set(a.set, a.label, a.config, a.data, a.extra, a.owner, a.only, a.into)
        return
    if a.cmd == 'ab':
        run_a = run_set(a.set, 'A', a.a_config, a.data, a.extra, a.owner)
        run_b = run_set(a.set, 'B', a.b_config, a.data, a.extra, a.owner)
    else:
        run_a, run_b = a.a, a.b
    out = a.out or ROOT / 'build' / 'render_compare' / time.strftime('%Y%m%d-%H%M%S')
    compare_runs(run_a, run_b, out, a.tolerance)


if __name__ == '__main__':
    main()
