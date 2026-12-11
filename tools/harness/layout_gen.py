"""Record layouts of a build, by member name (the harness's offsets, and the exe link's member aliases).

  python -I tools/harness/layout_gen.py [--out build/clang]      (tools/build.py runs it before the exe link)

clang dumps the record layout of every class a translation unit sees (-fdump-record-layouts-complete, private members
and STL internals included). The dumps of the units in UNITS (together they see every class the harness and the
member table read) are parsed into

  <out>/layout.json   {class: {"size": n, "fields": {"member.sub.sub": offset}}}

read through layout.py: the x86_64 layouts, as the build's clang flags saw them (no C++ unit is left: the file is empty). The VC6 layout the original image and ee's harness offsets use is frozen in
tools/harness/vc6_layout.json.gz (the last Dinkum/VC6-compatible build's dump; it reproduced all 3,386 member
offsets documented in include/), and layout.translate maps a VC6 offset to this build's by member name.
"""
import argparse
import json
import pathlib
import re

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parent.parent
# All C++ translation units have been ported to Rust (0 C++ units remain): there is no unit to dump, so layout.json
# is empty. The clang dump (clang_build, units, verify: deleted with the C++ build) went with them.
UNITS = []
LINE = re.compile(r"^\s*(\d+)(?::(\d+)-(\d+))? \|( *)(.*)$")


def parse(text, into):
    """Every '*** Dumping AST Record Layout' block -> into[class] = {size, fields: {dotted path: offset}}."""
    for block in text.split("*** Dumping AST Record Layout")[1:]:
        lines = block.strip("\n").splitlines()
        m = LINE.match(lines[0])
        if not m:
            continue
        name = re.sub(r"^(class|struct|union) ", "", m.group(5).strip())
        if name in into:
            continue
        fields, stack, size = {}, [], None
        for l in lines[1:]:
            if "[sizeof=" in l:
                size = int(re.search(r"sizeof=(\d+)", l).group(1))
                break
            m = LINE.match(l)
            if not m:
                continue
            off, depth, decl = int(m.group(1)), (len(m.group(4)) - 1) // 2, m.group(5).strip()
            del stack[max(depth - 1, 0):]   # (the class's own members are depth 1: stack[0])
            if decl.endswith(("(base)", "(base) (empty)", "(primary base)")) or "vftable pointer" in decl \
                    or "vbtable pointer" in decl or "(virtual base)" in decl:
                stack.append(None)   # base subobject: its members join the derived class's names
                continue
            stack.append(re.split(r"\s", decl)[-1])
            fields.setdefault(".".join(s for s in stack if s), off)
        into[name] = {"size": size, "fields": fields}


def generate(out, overlays=None, extra=()):
    """Write <out>/layout.json for the build in <out> (overlays, extra: accepted for the build's options; layouts do
    not depend on them)."""
    layout = {}
    path = pathlib.Path(out) / "layout.json"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(json.dumps(layout, indent=0, sort_keys=True))
    print(f"layout: {len(layout)} records -> {path}", flush=True)
    return path


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("--out", default=str(ROOT / "build" / "clang"))
    ap.add_argument("--x64", action="store_true", help=argparse.SUPPRESS)   # x86_64 is the only target
    a = ap.parse_args()
    generate(pathlib.Path(a.out).resolve())


if __name__ == "__main__":
    main()
