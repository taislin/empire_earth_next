"""Side by side: the toolkit's screens against their iced versions (docs/progress/iced-migration-plan.md, "Playbook").

  python -I tools/iced_compare.py --switch ui_iced.main_menu [--switch ...] [--exercise tour] [--data TREE]
  python -I tools/iced_compare.py --a EVIDENCE_DIR --b EVIDENCE_DIR        # two runs already made

Runs the fixture driver's exercise twice through a harness slot (tools/harness/slot.py): A with the switches off
(the toolkit draws), B with them on (iced draws), extra fixture_game.py options after `--`. Then, for every
milestone capture (`<name>.bmp`) the two runs share, writes `<name>.png` into the output folder: A | B | the
difference (black where equal, brighter where they differ), and `report.md` / `report.json`: each milestone's
share of differing pixels (any channel off by more than --tolerance) and the box around them.

Read the report for the screens the switches move: they should differ only where the iced version is meant to
(text rendering, the hover help line). Gameplay milestones differ in every run (the game moves); they are listed
for completeness. Pure Python: no image library.
"""

import argparse
import json
import pathlib
import re
import struct
import subprocess
import sys
import time
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent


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
    return rows, w * 3 + 16, h, dict(share=differ / (w * h), pixels=differ, box=box,
                                    size_a=[wa, ha], size_b=[wb, hb])


def run(exercise, switches, on, data, extra, owner):
    cmd = [sys.executable, '-I', 'tools/harness/slot.py', 'run', '--owner', owner, '--',
           sys.executable, '-I', 'tools/harness/fixture_game.py', '--exercise', exercise, '--timeout', '900']
    if data:
        cmd += ['--data', data]
    for s in switches:
        cmd += ['--config', f'{s}={"true" if on else "false"}']
    cmd += extra
    print('run', 'B (iced)' if on else 'A (toolkit)', ' '.join(cmd[9:]), flush=True)
    out = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, errors='replace').stdout
    result = re.findall(r'^RESULT .*', out, re.M)
    evidence = re.findall(r'^EVIDENCE (.*)$', out, re.M)
    print('  ', result[-1] if result else 'no RESULT line', flush=True)
    if not evidence:
        sys.exit(f'no EVIDENCE line; the run said:\n{out[-3000:]}')
    return pathlib.Path(evidence[-1].strip())


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--switch', action='append', default=[], help='a ui_iced config key (block.key), e.g. ui_iced.main_menu')
    ap.add_argument('--exercise', default='tour')
    ap.add_argument('--data', help='the data tree (fixture_game.py --data)')
    ap.add_argument('--a', type=pathlib.Path, help='evidence folder of a toolkit run (skips running A)')
    ap.add_argument('--b', type=pathlib.Path, help='evidence folder of an iced run (skips running B)')
    ap.add_argument('--out', type=pathlib.Path, help='default build/iced_compare/<time>')
    ap.add_argument('--tolerance', type=int, default=8, help='a channel difference counted as equal (default 8)')
    ap.add_argument('--owner', default='iced-compare', help='the harness slot owner')
    ap.add_argument('extra', nargs='*', help='after --: more fixture_game.py options')
    a = ap.parse_args()
    if (a.a is None or a.b is None) and not a.switch:
        ap.error('--switch is needed to run A or B')
    out = a.out or ROOT / 'build' / 'iced_compare' / time.strftime('%Y%m%d-%H%M%S')
    out.mkdir(parents=True, exist_ok=True)
    ev_a = a.a or run(a.exercise, a.switch, False, a.data, a.extra, a.owner)
    ev_b = a.b or run(a.exercise, a.switch, True, a.data, a.extra, a.owner)
    names = sorted({p.stem for p in ev_a.glob('*.bmp')} & {p.stem for p in ev_b.glob('*.bmp')})
    if not names:
        sys.exit(f'no capture in both {ev_a} and {ev_b}')
    report = dict(a=str(ev_a), b=str(ev_b), switches=a.switch, tolerance=a.tolerance, milestones={})
    lines = ['# iced compare', '', f'- A (toolkit): `{ev_a}`', f'- B (iced, {", ".join(a.switch) or "?"}): `{ev_b}`',
             f'- tolerance {a.tolerance}; images: A | B | difference', '',
             '| milestone | differing | box (x0, y0, x1, y1) | image |', '|---|---|---|---|']
    for name in names:
        rows, w, h, stats = compare(read_bmp(ev_a / f'{name}.bmp'), read_bmp(ev_b / f'{name}.bmp'), a.tolerance)
        write_png(out / f'{name}.png', w, h, rows)
        report['milestones'][name] = stats
        box = ', '.join(map(str, stats['box'])) if stats['box'] else '-'
        lines.append(f'| {name} | {stats["share"]:.2%} | {box} | [{name}.png]({name}.png) |')
        print(f'{name:24} {stats["share"]:7.2%}  box {box}', flush=True)
    (out / 'report.json').write_text(json.dumps(report, indent=2) + '\n')
    (out / 'report.md').write_text('\n'.join(lines) + '\n')
    print(f'COMPARE {out}')


if __name__ == '__main__':
    main()
