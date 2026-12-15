"""Inventory EE_UNITS_* first-argument sites in production ee_sim unit code.

This is a source metric. It counts each literal first argument, including
helper calls, once. A variable opcode, aliases, arguments in other positions,
and match arms are outside its scope. Use --arms for a separate count of
constants immediately before a match arrow. Some constants are data, so inspect
the sites before treating a family as dispatch. Removing a constant alone
is not evidence that an integer dispatch interface was retired.
"""
import argparse
import collections
import pathlib
import re
import sys

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import unsafe_census as census

FIRST = re.compile(r"\(\s*(?:[a-zA-Z_]\w*::)*(EE_UNITS_([A-Z0-9]+)_\w+)\s*[,)]")
ARM = re.compile(r"\b(EE_UNITS_([A-Z0-9]+)_\w+)\s*=>")
COMMENTS = re.compile(r'//[^\n]*|/\*.*?\*/|"(?:[^"\\]|\\.)*"', re.S)


# These first arguments are fallback values or an action ID stored on a
# unit. They cannot select a host operation. Keep the raw inventory available
# so future uses of a data constant in a call remain visible during review.
DATA = frozenset({"EE_UNITS_PLAYER_TECH_NONE", "EE_UNITS_WAYPOINTS_NONE", "EE_UNITS_ACTION_IDLE"})


def sites(files, *, dispatch=False, arms=False):
    pattern = ARM if arms else FIRST
    for crate, name, source in files:
        path = pathlib.PurePath(name)
        if crate != "ee_sim" or path.parts[1:3] != ("src", "units") or census.is_test(path):
            continue
        source = COMMENTS.sub(lambda m: "\n" * m[0].count("\n"), census.strip_cfg_test(source))
        for match in pattern.finditer(source):
            if dispatch and match[1] in DATA:
                continue
            yield match[2], name, source.count("\n", 0, match.start(1)) + 1, match[1]


def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dispatch", action="store_true", help="exclude reviewed data constants")
    parser.add_argument("--arms", action="store_true", help="count match arm endings instead of first arguments")
    parser.add_argument("--rev", help="git revision (default working tree)")
    parser.add_argument("--sites", action="store_true", help="show file and line for each site")
    parser.add_argument("--check", action="store_true", help="list remaining sites and fail if any are present")
    parser.add_argument("families", nargs="*", help="restrict to families, e.g. UC CU PLAYER DOP ACT")
    args = parser.parse_args(argv)
    counts = collections.Counter(dict.fromkeys(args.families, 0))
    files = census.revision_files(args.rev) if args.rev else census.worktree_files()
    for family, name, line, symbol in sites(files, dispatch=args.dispatch, arms=args.arms):
        if args.families and family not in args.families:
            continue
        counts[family] += 1
        if args.sites or args.check:
            print(f"crates/{name}:{line}: {symbol}")
    for family, count in counts.most_common():
        print(f"{family:12} {count:5}")
    print(f"{'TOTAL':12} {sum(counts.values()):5}")
    return int(args.check and any(counts.values()))


if __name__ == "__main__":
    sys.exit(main())
