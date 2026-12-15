"""Calibrate tools/iced_compare.py REGION_LIMITS against real A/B side-by-side captures.

Usage:
  python3 -I tools/iced_region_calibrate.py \
      --captures build/gates/iced_compare/iced \
      --out docs/progress/iced-region-calibration.json

Reads the side-by-side PNGs (`A | 8px gap | B | 8px gap | diff`) produced by
`tools/iced_compare.py`, measures each `REGION_LIMITS` entry's right-view A vs B diff
and cross-milestone wrong-view A vs other-B diffs, and writes a JSON calibration table
(numbers only; no retail images) with the platform and commit it was measured on. Pure Python stdlib.
Commit its output as written: a limit is set in iced_compare.REGION_LIMITS just above the measured right view, the
script run again, and its unedited output committed.
"""

import argparse
import json
import pathlib
import platform
import struct
import subprocess
import sys
import zlib

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import iced_compare

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT_OUT = ROOT / 'docs' / 'progress' / 'iced-region-calibration.json'

# Wrong-view peer milestones: iced_compare.WRONG_VIEW_PEERS (the gate checks them in every run too).
WRONG_VIEW_PEERS = iced_compare.WRONG_VIEW_PEERS


def read_png_rgb(path):
    """Decode an 8-bit RGB PNG into (width, height, [bytes_row, ...])."""
    data = path.read_bytes()
    if data[:8] != b'\x89PNG\r\n\x1a\n':
        raise ValueError(f'{path}: not a PNG')
    pos = 8
    w = h = 0
    idat = bytearray()
    while pos < len(data):
        length = struct.unpack('>I', data[pos:pos + 4])[0]
        ctype = data[pos + 4:pos + 8]
        chunk = data[pos + 8:pos + 8 + length]
        pos += 12 + length
        if ctype == b'IHDR':
            w, h, bit_depth, color_type, _, _, interlace = struct.unpack('>IIBBBBB', chunk)
            if (bit_depth, color_type, interlace) != (8, 2, 0):
                raise ValueError(f'{path}: unsupported PNG format {(bit_depth, color_type, interlace)}')
        elif ctype == b'IDAT':
            idat.extend(chunk)
        elif ctype == b'IEND':
            break
    raw = zlib.decompress(bytes(idat))
    stride = w * 3
    rows = []
    prev = bytes(stride)
    idx = 0
    for _ in range(h):
        flt = raw[idx]
        idx += 1
        scan = bytearray(raw[idx:idx + stride])
        idx += stride
        if flt == 0:
            pass
        elif flt == 1:
            for i in range(3, stride):
                scan[i] = (scan[i] + scan[i - 3]) & 0xff
        elif flt == 2:
            for i in range(stride):
                scan[i] = (scan[i] + prev[i]) & 0xff
        elif flt == 3:
            for i in range(stride):
                left = scan[i - 3] if i >= 3 else 0
                scan[i] = (scan[i] + ((left + prev[i]) >> 1)) & 0xff
        elif flt == 4:
            for i in range(stride):
                a = scan[i - 3] if i >= 3 else 0
                b = prev[i]
                c = prev[i - 3] if i >= 3 else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pr = a if (pa <= pb and pa <= pc) else (b if pb <= pc else c)
                scan[i] = (scan[i] + pr) & 0xff
        else:
            raise ValueError(f'{path}: unsupported PNG filter {flt}')
        row_bytes = bytes(scan)
        rows.append(row_bytes)
        prev = row_bytes
    return w, h, rows


def split_side_by_side(png_path, gap_px=8):
    """Split an iced_compare side-by-side PNG (`A | gap | B | gap | diff`) into `(img_a, img_b)`."""
    total_w, h, rows = read_png_rgb(png_path)
    if (total_w - 2 * gap_px) % 3 != 0:
        raise ValueError(f'{png_path}: unexpected side-by-side width {total_w} for gap {gap_px}')
    w = (total_w - 2 * gap_px) // 3
    b_x0 = w + gap_px
    rows_a = [r[:w * 3] for r in rows]
    rows_b = [r[b_x0 * 3:(b_x0 + w) * 3] for r in rows]
    return (w, h, rows_a), (w, h, rows_b)


def calibrate(captures_dir, tolerance=8, commit=None):
    """Compute right-view and wrong-view region diffs for every entry in `iced_compare.REGION_LIMITS`."""
    captures_dir = pathlib.Path(captures_dir)
    needed = set(iced_compare.REGION_LIMITS.keys())
    for peers in WRONG_VIEW_PEERS.values():
        needed.update(peers)

    imgs_a = {}
    imgs_b = {}
    size = None
    for name in sorted(needed):
        png_path = captures_dir / f'{name}.png'
        if not png_path.is_file():
            raise FileNotFoundError(f'missing capture {png_path}')
        img_a, img_b = split_side_by_side(png_path)
        if size is None:
            size = (img_a[0], img_a[1])
        imgs_a[name] = img_a
        imgs_b[name] = img_b

    entries = []
    for milestone, regions in iced_compare.REGION_LIMITS.items():
        peers = WRONG_VIEW_PEERS[milestone]
        for label, box_frac, limit_pct in regions:
            right_pct = round(
                iced_compare._region_diff_pct(imgs_a[milestone], imgs_b[milestone], box_frac, tolerance),
                2,
            )
            wrong = {}
            for peer in peers:
                wrong[peer] = round(
                    iced_compare._region_diff_pct(imgs_a[milestone], imgs_b[peer], box_frac, tolerance),
                    2,
                )
            min_wrong = min(wrong.values())
            w_px, h_px = size
            box_px = [
                int(round(box_frac[0] * w_px)),
                int(round(box_frac[1] * h_px)),
                int(round(box_frac[2] * w_px)),
                int(round(box_frac[3] * h_px)),
            ]
            entries.append({
                'milestone': milestone,
                'region': label,
                'box_px': box_px,
                'box_frac': [round(v, 6) for v in box_frac],
                'limit_pct': limit_pct,
                'right_view_diff_pct': right_pct,
                'wrong_view_diffs_pct': wrong,
                'min_wrong_view_diff_pct': min_wrong,
                'headroom_above_right_pct': round(limit_pct - right_pct, 2),
                'margin_below_wrong_pct': round(min_wrong - limit_pct, 2),
                'catches_all_wrong_views': bool(limit_pct < min_wrong),   # this region alone
            })

    # each wrong view must be caught by at least one of the milestone's regions
    caught = {}
    for milestone, peers in WRONG_VIEW_PEERS.items():
        mine = [e for e in entries if e['milestone'] == milestone]
        caught[milestone] = {peer: [e['region'] for e in mine if e['wrong_view_diffs_pct'][peer] > e['limit_pct']]
                             for peer in peers}
    return {
        'platform': f'{platform.system()} {platform.release()} {platform.machine()}',
        'commit': commit or _commit(),
        'resolution': [size[0], size[1]],
        'tolerance': tolerance,
        'all_limits_pass_right_view': all(e['right_view_diff_pct'] <= e['limit_pct'] for e in entries),
        'all_wrong_views_caught': all(regions for peers in caught.values() for regions in peers.values()),
        'wrong_views_caught_by': caught,
        'regions': entries,
    }


def _commit():
    """The checkout's commit (with '+dirty' when it has changes), or 'unknown' without git."""
    try:
        sha = subprocess.run(['git', 'rev-parse', '--short=9', 'HEAD'], cwd=ROOT, capture_output=True, text=True,
                             check=True).stdout.strip()
        dirty = subprocess.run(['git', 'status', '--porcelain', '--untracked-files=no'], cwd=ROOT,
                               capture_output=True, text=True, check=True).stdout.strip()
        return sha + ('+dirty' if dirty else '')
    except (OSError, subprocess.CalledProcessError):
        return 'unknown'


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument('--captures', required=True, help='Path to build/gates/iced_compare/iced directory')
    parser.add_argument('--out', default=str(DEFAULT_OUT), help='Output calibration JSON path')
    parser.add_argument('--tolerance', type=int, default=8, help='Per-channel pixel tolerance (default: 8)')
    parser.add_argument('--commit', help='the commit the captures were made with (default: the checkout)')
    args = parser.parse_args()

    data = calibrate(args.captures, tolerance=args.tolerance, commit=args.commit)
    out_path = pathlib.Path(args.out)
    out_path.parent.mkdir(parents=True, exist_ok=True)
    out_path.write_text(json.dumps(data, indent=2) + '\n', encoding='utf-8', newline='\n')
    print(f'Wrote {len(data["regions"])} calibrated regions to {out_path}')
    for e in data['regions']:
        status = 'OK' if e['right_view_diff_pct'] <= e['limit_pct'] else 'WARN'
        print(
            f'  [{status}] {e["milestone"]:28s} {e["region"]:14s} '
            f'right={e["right_view_diff_pct"]:5.2f}% limit={e["limit_pct"]:5.2f}% '
            f'min_wrong={e["min_wrong_view_diff_pct"]:5.2f}% ({e["wrong_view_diffs_pct"]})'
        )
    uncaught = [f'{m} vs {p}' for m, peers in data['wrong_views_caught_by'].items() for p, r in peers.items() if not r]
    print('every wrong view caught' if not uncaught else f'UNCAUGHT wrong views: {uncaught}')
    return 0


if __name__ == '__main__':
    raise SystemExit(main())
