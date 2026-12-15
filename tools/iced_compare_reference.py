"""The frozen parity references (docs/progress/iced-phase3-plan.md, "The parity gate after the toolkit").

The toolkit's screens (run A of tools/iced_compare.py) go away screen by screen in Phase 3, so the parity gate compares
the live iced screens against references frozen once from a full `iced_compare --text-mask` run:

  python -I tools/iced_compare.py --freeze --exercise iced --a A --b B --a-blank AB --b-blank BB   # once, at P3-0
  python -I tools/iced_compare.py --reference --exercise iced [--data TREE]                       # the gate

The references live in git, under tests/iced_references/ (the owner's decision, 2026-12-10): per milestone the
toolkit's capture (`<name>.a.png`), its text pixels (`<name>.a-ink.png`: where it differs from its blank-glyph
capture), iced's approved capture as a difference from A (`<name>.b-delta.png`, B - A per channel, mod 256: mostly
zero) and iced's text pixels (`<name>.b-ink.png`). `manifest.json` holds each file's SHA-256, the state of A at the
milestone, the values measured at the freeze, the UI regions of the in-game milestones and the limits.

The gate runs iced live (B, and B with blank glyphs for its text pixels) and checks each milestone twice:
1. parity against frozen A, with the limits unchanged: total at most `max_diff_pct`, or (an exception approved at the
   freeze: over the total, text only) non-text at most `text_exception_non_text_pct`; and non-text at most its frozen
   value + `non_text_noise_pct`; plus the region limits, the hollow-view checks and the state checks of iced_compare;
2. drift against frozen B: non-text at most `drift_non_text_pct`, text at most `drift_text_pct`.
In-game milestones compare their UI regions only (the HUD's panels and the dialog over the world, never the 3D world
or the minimap's picture); a difference outside them is reported, not failed.

Nothing on the command line changes a limit: they are the manifest's, and the ratchet (`ratchet_violations`, run by
tools/iced_compare_tests.py) fails a commit range that loosens one, adds an override, drops a milestone or changes a
reference unless a commit in it carries an `Owner-approved:` line. Frozen A never changes. Pure Python.
"""

import hashlib
import json
import pathlib
import struct
import subprocess
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
REFERENCE_DIR = ROOT / 'tests' / 'iced_references'
MANIFEST = REFERENCE_DIR / 'manifest.json'
MANIFEST_REL = 'tests/iced_references/manifest.json'
FORMAT = 1

# The limits at the freeze (the entry check's, docs/progress/iced-phase3-plan.md). The ratchet never lets one grow.
LIMITS = dict(
    tolerance=8,
    mask_pad=1,
    max_diff_pct=2.0,
    text_exception_non_text_pct=0.60,
    non_text_noise_pct=0.10,
    drift_non_text_pct=0.10,
    drift_text_pct=0.20,
)
# A larger value of these is a looser gate; of these, a smaller one.
LOOSER_WHEN_LARGER = ('tolerance', 'mask_pad', 'max_diff_pct', 'text_exception_non_text_pct', 'non_text_noise_pct',
                      'drift_non_text_pct', 'drift_text_pct')

# The HUD's opaque panels at 1024 x 768 (dbuiback.csv, form 11: the top bar, the resource bar and the panel left of
# it, the unit icons strip, the minimap's frame), in pixels [x0, y0, x1, y1); the minimap's picture (the world) is a
# hole in them.
HUD_PANELS = (
    (0, 0, 1024, 23),        # srm_top_bar_tileable (0 .. 0.0292)
    (0, 694, 845, 723),      # srm_no_unit_info_background + srm_resource_bar (0.9042 .. 0.9417)
    (0, 723, 1024, 768),     # srm_unit_icons_* + srm_saved_groups* (0.9417 .. 1)
    (833, 549, 1024, 768),   # the minimap's frame (0.81375 .. 1, 0.715 .. 1)
)
HUD_HOLES = (
    (859, 558, 1023, 722),   # the minimap's picture (0.83875 .. 0.99875, 0.7258 .. 0.9392): the world
)
# probed widgets that show the world, never a UI region
WORLD_WIDGET_KEYS = ('minimap', 'game_view', 'gameview', 'world')


# ---- PNG (8-bit RGB or grey, the five filters)

def _paeth(a, b, c):
    p = a + b - c
    pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
    return a if pa <= pb and pa <= pc else (b if pb <= pc else c)


def _chunk(kind, body):
    return struct.pack('>I', len(body)) + kind + body + struct.pack('>I', zlib.crc32(kind + body))


def png_bytes(w, h, rows, channels=3):
    """A PNG of `rows` (top first, `w * channels` bytes each), each row with the PNG filter of the least sum."""
    bpp = channels
    out = bytearray()
    prev = bytes(w * channels)
    for row in rows:
        row = bytes(row)
        sub = bytes([row[i] for i in range(bpp)]) + bytes(
            (row[i] - row[i - bpp]) & 0xff for i in range(bpp, len(row)))
        up = bytes((a - b) & 0xff for a, b in zip(row, prev))

        def cost(data):
            return sum(v if v < 128 else 256 - v for v in data)

        avg = bytes((row[i] - ((row[i - bpp] if i >= bpp else 0) + prev[i]) // 2) & 0xff for i in range(len(row)))
        paeth = bytes((row[i] - _paeth(row[i - bpp] if i >= bpp else 0, prev[i], prev[i - bpp] if i >= bpp else 0))
                      & 0xff for i in range(len(row)))
        best = min(((0, row), (1, sub), (2, up), (3, avg), (4, paeth)), key=lambda c: cost(c[1]))
        out.append(best[0])
        out += best[1]
        prev = row
    colour = 2 if channels == 3 else 0
    return (b'\x89PNG\r\n\x1a\n' + _chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, colour, 0, 0, 0))
            + _chunk(b'IDAT', zlib.compress(bytes(out), 9)) + _chunk(b'IEND', b''))


def read_png(data):
    """(width, height, channels, rows) of an 8-bit RGB or grey PNG's bytes."""
    if data[:8] != b'\x89PNG\r\n\x1a\n':
        raise ValueError('not a PNG')
    pos, idat, w = 8, bytearray(), None
    while pos < len(data):
        n = struct.unpack('>I', data[pos:pos + 4])[0]
        kind = data[pos + 4:pos + 8]
        body = data[pos + 8:pos + 8 + n]
        pos += 12 + n
        if kind == b'IHDR':
            w, h, depth, colour = struct.unpack('>IIBB', body[:10])
            if depth != 8 or colour not in (0, 2) or body[12] != 0:
                raise ValueError(f'unsupported PNG: depth {depth}, colour {colour}, interlace {body[12]}')
            channels = 3 if colour == 2 else 1
        elif kind == b'IDAT':
            idat += body
        elif kind == b'IEND':
            break
    if w is None:
        raise ValueError('PNG without IHDR')
    raw = zlib.decompress(bytes(idat))
    stride = w * channels
    rows, prev = [], bytearray(stride)
    for y in range(h):
        f = raw[y * (stride + 1)]
        line = bytearray(raw[y * (stride + 1) + 1:(y + 1) * (stride + 1)])
        if f == 1:
            for i in range(channels, stride):
                line[i] = (line[i] + line[i - channels]) & 0xff
        elif f == 2:
            line = bytearray((a + b) & 0xff for a, b in zip(line, prev))
        elif f == 3:
            for i in range(stride):
                left = line[i - channels] if i >= channels else 0
                line[i] = (line[i] + ((left + prev[i]) >> 1)) & 0xff
        elif f == 4:
            for i in range(stride):
                a = line[i - channels] if i >= channels else 0
                b = prev[i]
                c = prev[i - channels] if i >= channels else 0
                p = a + b - c
                pa, pb, pc = abs(p - a), abs(p - b), abs(p - c)
                pred = a if pa <= pb and pa <= pc else (b if pb <= pc else c)
                line[i] = (line[i] + pred) & 0xff
        elif f != 0:
            raise ValueError(f'PNG filter {f}')
        rows.append(bytes(line))
        prev = line
    return w, h, channels, rows


def sha256(data):
    return hashlib.sha256(data).hexdigest()


# ---- masks and statistics (an image is iced_compare's (w, h, rows of RGB); a mask one byte a pixel, 0 or 1)

def mask_png(w, h, mask):
    return png_bytes(w, h, [bytes(255 if v else 0 for v in mask[y * w:(y + 1) * w]) for y in range(h)], 1)


def mask_of_png(data):
    w, h, channels, rows = read_png(data)
    if channels != 1:
        raise ValueError('a mask PNG is grey')
    return w, h, bytearray(1 if v else 0 for row in rows for v in row)


def delta_rows(a, b):
    """B as a difference from A (B - A per channel, mod 256): zero wherever they are equal."""
    return [bytes((y - x) & 0xff for x, y in zip(ra, rb)) for ra, rb in zip(a[2], b[2])]


def undelta(a, rows):
    return a[0], a[1], [bytes((x + d) & 0xff for x, d in zip(ra, rd)) for ra, rd in zip(a[2], rows)]


def region_mask(w, h, regions, holes=()):
    """1 inside any of `regions` (pixel boxes [x0, y0, x1, y1)) and outside every hole; all 1 for None."""
    if regions is None:
        return bytearray([1]) * (w * h)
    mask = bytearray(w * h)
    for boxes, value in ((regions, 1), (holes, 0)):
        for x0, y0, x1, y1 in boxes:
            x0, x1 = max(0, x0), min(w, x1)
            if x1 <= x0:
                continue
            for y in range(max(0, y0), min(h, y1)):
                mask[y * w + x0:y * w + x1] = bytes([value]) * (x1 - x0)
    return mask


def split_stats(diff, text_mask, region, n):
    """The shares (percent of the frame, `n` pixels) of the differing pixels inside `region`: all, inside the text
    mask, outside it; and those outside the region (the world, reported only)."""
    total = text = outside = 0
    for d, t, r in zip(diff, text_mask, region):
        if not d:
            continue
        if r:
            total += 1
            text += t
        else:
            outside += 1
    pct = lambda v: round(v * 100.0 / n, 4)   # noqa: E731
    return dict(total_pct=pct(total), text_pct=pct(text), non_text_pct=pct(total - text), world_pct=pct(outside))


def union(a, b):
    return bytearray(x | y for x, y in zip(a, b))


# ---- the UI regions of an in-game milestone

def probed_rects(txt):
    """The top screen's probed widgets in a milestone's ui-state dump: [(key, x0, y0, x1, y1)]."""
    rects = []
    for line in txt.splitlines():
        p = line.split()
        if len(p) == 7 and p[0] == 'iced':
            try:
                x, y, w, h = (int(round(float(v))) for v in p[3:7])
            except ValueError:
                continue
            rects.append((p[2], x, y, x + w, y + h))
    return rects


# the iced screens that cover the whole frame (iced_ui ScreenId::covers_frame): over the world, they hide it
COVERS_FRAME = ('MainMenu', 'SinglePlayer', 'Settings', 'RandomMap', 'Campaign', 'LoadSave', 'InGameLoad',
                'ScenarioPicker', 'PostGame', 'CivBuilder', 'CivName', 'CivSave', 'CivLoad', 'SaveGame', 'GameTools',
                'ScenarioIntro', 'CampaignScenario', 'Splash', 'CampaignEditor', 'LanLobby', 'WonInternet',
                'WonStaging')
# a dialog over the world: its panel reaches this far past its widgets
DIALOG_MARGIN = 24


def top_screen(txt):
    """The top iced screen the milestone's frame drew (the ui-state's `iced_drawn <frames> <screen> ..`), or None."""
    for line in txt.splitlines():
        p = line.split()
        if len(p) >= 3 and p[0] == 'iced_drawn':
            return p[-1]
    return None


def ui_regions(in_game, full_ui, txt_b, size=(1024, 768)):
    """None (the whole frame) for a milestone that is all UI (not in game, the post-game, or a screen that covers the
    frame); for one over the world, boxes [x0, y0, x1, y1) and holes: the HUD's panels, and the top screen's probed
    widgets (not those showing the world): the HUD's each, a dialog's as one box grown by its panel's margin. The
    minimap's picture is a hole."""
    top = top_screen(txt_b)
    if not in_game or full_ui or top in COVERS_FRAME:
        return None, None
    boxes = [list(b) for b in HUD_PANELS]
    widgets = [[x0, y0, x1, y1] for key, x0, y0, x1, y1 in probed_rects(txt_b)
               if not any(k in key for k in WORLD_WIDGET_KEYS) and x1 > x0 and y1 > y0]
    if top not in (None, 'Hud') and widgets:
        m = DIALOG_MARGIN
        widgets = [[max(0, min(w[0] for w in widgets) - m), max(0, min(w[1] for w in widgets) - m),
                    min(size[0], max(w[2] for w in widgets) + m), min(size[1], max(w[3] for w in widgets) + m)]]
    for box in widgets:
        if box not in boxes:
            boxes.append(box)
    return boxes, [list(h) for h in HUD_HOLES]


# ---- the manifest

def load_manifest(path=MANIFEST):
    return json.loads(pathlib.Path(path).read_text(encoding='utf-8'))


def write_manifest(manifest, path=MANIFEST):
    pathlib.Path(path).parent.mkdir(parents=True, exist_ok=True)
    with open(path, 'w', encoding='utf-8', newline='\n') as fh:
        fh.write(json.dumps(manifest, indent=1, sort_keys=True) + '\n')


def reference_files(entry):
    return [(kind, entry['files'][kind]) for kind in ('a', 'a_ink', 'b_delta', 'b_ink')]


def verify_hashes(manifest, root=REFERENCE_DIR):
    """[problem] for every reference file missing or not matching the manifest's hash."""
    problems = []
    for exercise, ex in sorted(manifest.get('exercises', {}).items()):
        for name, entry in sorted(ex['milestones'].items()):
            for kind, f in reference_files(entry):
                p = pathlib.Path(root) / f['path']
                if not p.is_file():
                    problems.append(f'{exercise}/{name}: {kind} reference {f["path"]} missing')
                elif sha256(p.read_bytes()) != f['sha256']:
                    problems.append(f'{exercise}/{name}: {kind} reference {f["path"]} does not match its hash')
    return problems


def _checked(root, f):
    data = (pathlib.Path(root) / f['path']).read_bytes()
    if sha256(data) != f['sha256']:
        raise ValueError(f'reference {f["path"]} does not match its hash in the manifest')
    return data


def load_a(entry, root=REFERENCE_DIR, milestones=None):
    """A milestone's frozen A: its PNG, or, with `a_base`, its difference from that milestone's A (stored whole)."""
    w, h, _, rows = read_png(_checked(root, entry['files']['a']))
    base = entry.get('a_base')
    if base is None:
        return w, h, rows
    if not milestones or base not in milestones or milestones[base].get('a_base'):
        raise ValueError(f'the base {base!r} of frozen A is not a milestone stored whole')
    return undelta(load_a(milestones[base], root), rows)


def load_reference(entry, root=REFERENCE_DIR, milestones=None):
    """(A, A's ink, frozen B, B's ink) of a manifest milestone (`milestones`: its exercise's, for A's base), each
    file checked against its hash."""
    blobs = {kind: _checked(root, f) for kind, f in reference_files(entry)}
    a = load_a(entry, root, milestones)
    _, _, _, drows = read_png(blobs['b_delta'])
    b = undelta(a, drows)
    return a, mask_of_png(blobs['a_ink'])[2], b, mask_of_png(blobs['b_ink'])[2]


# ---- the ratchet

def _limits_of(manifest):
    return dict(manifest.get('limits', {}))


def ratchet_violations(old, new, overrides_old=None, overrides_new=None, region_limits_old=None,
                       region_limits_new=None, expected_old=None, expected_new=None):
    """What `new` loosens against `old` (the manifest, and iced_compare's DEFAULT_OVERRIDES, REGION_LIMITS and
    EXPECTED_MILESTONES of each side): [(kind, text)], kind 'never' (frozen A changed: no approval allows it) or
    'approval' (an `Owner-approved:` line allows it)."""
    out = []
    lo, ln = _limits_of(old), _limits_of(new)
    for key, value in sorted(lo.items()):
        if key not in ln:
            out.append(('approval', f'limit {key} removed'))
        elif key in LOOSER_WHEN_LARGER and ln[key] > value:
            out.append(('approval', f'limit {key} grew {value} -> {ln[key]}'))
    for exercise, ex_old in sorted(old.get('exercises', {}).items()):
        ex_new = new.get('exercises', {}).get(exercise)
        if ex_new is None:
            out.append(('approval', f'exercise {exercise} removed'))
            continue
        for name, e_old in sorted(ex_old['milestones'].items()):
            e_new = ex_new['milestones'].get(name)
            where = f'{exercise}/{name}'
            if e_new is None:
                out.append(('approval', f'milestone {where} removed'))
                continue
            if e_new['files']['a']['sha256'] != e_old['files']['a']['sha256'] or \
                    e_new['files']['a_ink']['sha256'] != e_old['files']['a_ink']['sha256']:
                out.append(('never', f'{where}: frozen A changed (frozen A is never replaced)'))
            for kind in ('b_delta', 'b_ink'):
                if e_new['files'][kind]['sha256'] != e_old['files'][kind]['sha256']:
                    out.append(('approval', f'{where}: frozen B ({kind}) changed'))
            m_old, m_new = e_old['measured'], e_new['measured']
            if m_new['non_text_pct'] > m_old['non_text_pct']:
                out.append(('approval', f'{where}: frozen non-text grew {m_old["non_text_pct"]} -> '
                                        f'{m_new["non_text_pct"]}'))
            if e_new.get('text_exception') and not e_old.get('text_exception'):
                out.append(('approval', f'{where}: text-only exception added'))
            if e_new.get('ui_regions') != e_old.get('ui_regions') or \
                    e_new.get('ui_holes') != e_old.get('ui_holes'):
                out.append(('approval', f'{where}: UI regions changed'))
    if overrides_new:
        added = sorted(set(overrides_new) - set(overrides_old or {}))
        grown = sorted(k for k in set(overrides_new) & set(overrides_old or {})
                       if overrides_new[k]['max_diff'] > overrides_old[k]['max_diff'])
        for k in added:
            out.append(('approval', f'override added: {k}'))
        for k in grown:
            out.append(('approval', f'override grew: {k}'))
    if region_limits_old is not None and region_limits_new is not None:
        for name, regions in sorted(region_limits_old.items()):
            new_regions = {label: (box, pct) for label, box, pct in region_limits_new.get(name, ())}
            for label, box, pct in regions:
                if label not in new_regions:
                    out.append(('approval', f'region limit {name}/{label} removed'))
                elif new_regions[label][1] > pct or tuple(new_regions[label][0]) != tuple(box):
                    out.append(('approval', f'region limit {name}/{label} loosened or moved'))
    if expected_old is not None and expected_new is not None:
        for exercise, names in sorted(expected_old.items()):
            for name in sorted(set(names) - set(expected_new.get(exercise, ()))):
                out.append(('approval', f'expected milestone {exercise}/{name} removed'))
    return out


def owner_approved(base, head='HEAD', cwd=ROOT):
    """The `Owner-approved:` lines of the commits in base..head."""
    res = subprocess.run(['git', 'log', '--format=%B', f'{base}..{head}'], cwd=cwd, capture_output=True, text=True)
    if res.returncode != 0:
        return []
    return [line.strip() for line in res.stdout.splitlines() if line.strip().startswith('Owner-approved:')]


def file_at(rev, rel, cwd=ROOT):
    """The text of `rel` at git revision `rev`, or None."""
    res = subprocess.run(['git', 'show', f'{rev}:{rel}'], cwd=cwd, capture_output=True, text=True,
                         encoding='utf-8', errors='replace')
    return res.stdout if res.returncode == 0 else None


def masked(img, keep):
    """`img` with the pixels outside `keep` black (the world of an in-game milestone: never compared, never stored)."""
    w, h, rows = img
    out = []
    for y, row in enumerate(rows):
        k = keep[y * w:(y + 1) * w]
        if all(k):
            out.append(row)
        elif not any(k):
            out.append(bytes(len(row)))
        else:
            out.append(bytes(v if k[i // 3] else 0 for i, v in enumerate(row)))
    return w, h, out


def best_base(img, candidates):
    """The name of the candidate image (name, image) sharing the most rows with `img` (any), or None: `img` may be
    stored as its difference from that one, mostly zero (kept when it is the smaller file)."""
    best, best_rows = None, 0
    for name, other in candidates:
        if other[:2] != img[:2]:
            continue
        same = sum(1 for r, o in zip(img[2], other[2]) if r == o)
        if same > best_rows:
            best, best_rows = name, same
    return best
