"""tga2png: convert the game's .tga textures to PNG, then compress them losslessly with oxipng.

  python -I tools/tga2png.py FILE.tga [FILE.tga ...] [--out DIR] [--oxipng-level N|max]
  python -I tools/tga2png.py DIR [--recursive] [--out DIR]

The reader is the game's (GESurface::LoadTGA, sst.py): an uncompressed 24/32-bit true-colour Targa, stored as an
8-bit RGB/RGBA PNG, top row first, with the descriptor's top-down and right-to-left bits applied (docs/MODEL_FORMATS.md
sections 3 and 5). Every PNG is then optimized in place with oxipng (default -o 4); the optimization is lossless and
keeps the tEXt chunks (`--no-oxipng` skips it, and a missing oxipng is only a warning).
"""
import argparse
import pathlib
import shutil
import subprocess
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / 'eemodel'))
import png        # noqa: E402
import sst        # noqa: E402


def tga_files(paths, recursive):
    """The .tga files named by the arguments (directories: their .tga files, recursively or not)."""
    for name in paths:
        p = pathlib.Path(name)
        if p.is_dir():
            it = p.rglob('*') if recursive else p.glob('*')
            for f in sorted(it):
                if f.is_file() and f.suffix.lower() == '.tga':
                    yield f
        elif p.is_file():
            yield p
        else:
            raise SystemExit(f'tga2png: no such file or directory: {p}')


def convert(src):
    """A .tga file -> PNG bytes. Raises sst.TextureError where the game's reader fails."""
    tex = sst.read(src.read_bytes(), src.name)
    img = tex.frames[0]
    return png.write(img.width, img.height, img.channels, img.pixels)


def optimize(path, exe, level):
    """Run oxipng on a PNG in place -> its new size."""
    cmd = [exe, '-o', str(level), '--quiet', str(path)]
    r = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE)
    if r.returncode != 0:
        raise RuntimeError(f'oxipng failed: {r.stderr.decode("utf-8", "replace").strip()}')
    return path.stat().st_size


def human(n):
    return f'{n / 1024:.1f} KiB' if n >= 1024 else f'{n} B'


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0], epilog=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('inputs', nargs='+', metavar='FILE|DIR', help='.tga files, or folders of them')
    ap.add_argument('-o', '--out', metavar='DIR', help='write the PNGs here (default: next to each .tga)')
    ap.add_argument('-r', '--recursive', action='store_true', help='search folders recursively')
    ap.add_argument('--oxipng-level', default='4', metavar='N|max',
                    help='oxipng optimization level 0-6 or max (default: 4)')
    ap.add_argument('--no-oxipng', action='store_true', help='write the PNGs without optimizing them')
    ap.add_argument('-q', '--quiet', action='store_true', help='print nothing but errors')
    a = ap.parse_args()

    out_dir = pathlib.Path(a.out) if a.out else None
    if out_dir is not None:
        out_dir.mkdir(parents=True, exist_ok=True)

    oxipng = None if a.no_oxipng else shutil.which('oxipng')
    if not a.no_oxipng and oxipng is None and not a.quiet:
        print('tga2png: oxipng not found, writing the PNGs uncompressed', file=sys.stderr)

    status = 0
    taken = {}
    for src in tga_files(a.inputs, a.recursive):
        dst = out_dir / (src.stem + '.png') if out_dir is not None else src.with_suffix('.png')
        if dst in taken:
            print(f'tga2png: error: {src}: {dst} is also the output of {taken[dst]}; use --out or rename',
                  file=sys.stderr)
            status = 1
            continue
        taken[dst] = src
        try:
            data = convert(src)
            dst.write_bytes(data)
            before = len(data)
            after = before if oxipng is None else optimize(dst, oxipng, a.oxipng_level)
            if not a.quiet:
                saved = '' if after in (None, before) else f' ({human(before)} -> {human(after)})'
                print(f'{src} -> {dst}: {human(after or before)}{saved}')
        except (OSError, sst.TextureError, png.PngError, RuntimeError) as e:
            print(f'tga2png: error: {src}: {e}', file=sys.stderr)
            status = 1
    return status


if __name__ == '__main__':
    sys.exit(main())
