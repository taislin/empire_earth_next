"""cem2gltf: convert the game's .cem models (SSMF) to glTF 2.0, or to a single-file GLB.

  python -I tools/cem2gltf.py FILE.cem [FILE.cem ...] [--out DIR] [--glb] [--texture STEM]
  python -I tools/cem2gltf.py DIR [--recursive] [--out DIR] [--glb]

A .cem (version 1.x or 2.0) becomes <stem>.gltf + <stem>.bin, or <stem>.glb with --glb; the conversion is the
model's exact glTF form (tools/eemodel/gltf.py, docs/MODEL_FORMATS.md section 4): the Z-up wrapper, one node per
model and tag point, one primitive per material, frames as morph targets and the "frames" animation, and the
EE_model node extension for everything glTF's core cannot hold. --texture STEM makes the images point at
../Textures/<STEM>.png, the texture dbgraphics draws the model with.
"""
import argparse
import pathlib
import sys

HERE = pathlib.Path(__file__).resolve().parent
sys.path.insert(0, str(HERE / 'eemodel'))
import cem        # noqa: E402
import gltf       # noqa: E402


def cem_files(paths, recursive):
    """The .cem files named by the arguments (directories: their .cem files, recursively or not)."""
    for name in paths:
        p = pathlib.Path(name)
        if p.is_dir():
            it = p.rglob('*') if recursive else p.glob('*')
            for f in sorted(it):
                if f.is_file() and f.suffix.lower() == '.cem':
                    yield f
        elif p.is_file():
            yield p
        else:
            raise SystemExit(f'cem2gltf: no such file or directory: {p}')


def convert(src, dst, glb, texture):
    """A .cem file -> (the path written, its Model). Raises cem.CemError where the game's reader fails."""
    root = cem.read(src.read_bytes())
    doc, binary = gltf.export(root, display_texture=texture)
    if glb:
        path = dst.with_suffix('.glb')
        path.write_bytes(gltf.glb(doc, binary))
    else:
        path = dst.with_suffix('.gltf')
        gltf.write_files(doc, binary, path)
    return path, root


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0], epilog=__doc__,
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('inputs', nargs='+', metavar='FILE|DIR', help='.cem files, or folders of them')
    ap.add_argument('-o', '--out', metavar='DIR', help='write the models here (default: next to each .cem)')
    ap.add_argument('-r', '--recursive', action='store_true', help='search folders recursively')
    ap.add_argument('--glb', action='store_true', help='write one binary .glb instead of .gltf + .bin')
    ap.add_argument('--texture', metavar='STEM',
                    help='the dbgraphics texture the game draws the model with (../Textures/<STEM>.png)')
    ap.add_argument('-q', '--quiet', action='store_true', help='print nothing but errors')
    a = ap.parse_args()

    out_dir = pathlib.Path(a.out) if a.out else None
    if out_dir is not None:
        out_dir.mkdir(parents=True, exist_ok=True)

    status = 0
    taken = {}
    for src in cem_files(a.inputs, a.recursive):
        dst = out_dir / src.stem if out_dir is not None else src
        if dst in taken:
            print(f'cem2gltf: error: {src}: {dst} is also the output of {taken[dst]}; use --out or rename',
                  file=sys.stderr)
            status = 1
            continue
        taken[dst] = src
        try:
            out, root = convert(src, dst, a.glb, a.texture)
            if not a.quiet:
                tris = len(root.lods[0]) // 3 if root.lods else 0
                print(f'{src} -> {out}: {tris} triangles, {root.vertex_count} vertices, '
                      f'{len(root.materials)} materials, {len(root.frames)} frames')
        except (OSError, cem.CemError, gltf.GltfError, ValueError) as e:
            print(f'cem2gltf: error: {src}: {e}', file=sys.stderr)
            status = 1
    return status


if __name__ == '__main__':
    sys.exit(main())
