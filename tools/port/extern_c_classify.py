"""Classifier and burn-down tracker for `extern "C" fn` definitions (Phase H1b Step 1).

    python -I tools/port/extern_c_classify.py          # print summary table
    python -I tools/port/extern_c_classify.py --check  # fail if any extern "C" fn is unclassified
    python -I tools/port/extern_c_classify.py --strict # also fail if any listed entry is stale
    python -I tools/port/extern_c_classify.py --json OUT

Scans `crates/*/**/*.rs` using the same non-test file filter and `extern "C" fn` regex as
`tools/port/unsafe_census.py` so counts match the census 1-to-1, and checks every definition
against `docs/progress/h1b-extern-c-list.md`.
"""
import argparse
import collections
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
LIST_PATH = ROOT / "docs" / "progress" / "h1b-extern-c-list.md"
EXTERN_C_FN = re.compile(r'\bextern\s+"C"\s+fn\s+(\w+)\s*\(')
ROW_RX = re.compile(r"^\|\s*`([^`]+)`\s*\|\s*`([^`]+)`\s*\|\s*(.*?)\s*\|$")

# Crates / subtrees slated for iced Phase 3 or legacy WON / render burn-down vs active core crates.
LEGACY_UI_CRATES = {"ee_ui", "ee_won_gui", "ee_won_lobby", "ee_won_net", "ee_render"}


def is_test(p: pathlib.PurePath) -> bool:
    return p.name.endswith("_tests.rs") or "tests" in p.parts or p.name == "tests.rs"


def scan_worktree() -> list[tuple[str, str, int]]:
    """Return sorted list of (rel_path_from_crates, fn_name, lineno)."""
    found = []
    for p in sorted((ROOT / "crates").glob("*/**/*.rs")):
        rel = p.relative_to(ROOT / "crates")
        if is_test(rel):
            continue
        rel_posix = rel.as_posix()
        text = p.read_text(encoding="utf-8", errors="replace")
        for lineno, line in enumerate(text.splitlines(), 1):
            for m in EXTERN_C_FN.finditer(line):
                found.append((rel_posix, m.group(1), lineno))
    return found


def parse_list(path: pathlib.Path) -> tuple[collections.Counter, dict[tuple[str, str], str], list[str]]:
    """Parse docs/progress/h1b-extern-c-list.md -> (counts, category_by_key, conflicts)."""
    counts: collections.Counter = collections.Counter()
    categories: dict[tuple[str, str], str] = {}
    conflicts: list[str] = []
    section: str | None = None

    for lineno, raw in enumerate(path.read_text(encoding="utf-8").splitlines(), 1):
        line = raw.strip()
        if line.startswith("## (a)"):
            section = "foreign"
            continue
        if line.startswith("## (b)"):
            section = "rust-only"
            continue
        if line.startswith("## "):
            section = None
            continue
        if section is None:
            continue
        m = ROW_RX.match(line)
        if not m:
            continue
        rel_path, fn_name, _note = m.groups()
        key = (rel_path, fn_name)
        prev = categories.get(key)
        if prev is not None and prev != section:
            conflicts.append(f"line {lineno}: {rel_path}::{fn_name} listed as both {prev} and {section}")
        categories[key] = section
        counts[key] += 1

    return counts, categories, conflicts


def bucket_of(rel_path: str) -> str:
    crate = rel_path.split("/", 1)[0]
    if rel_path.startswith("ee_game/src/screens/"):
        return "ee_game/screens"
    return crate


def bucket_group(bucket: str) -> str:
    if bucket == "ee_game/screens" or bucket in LEGACY_UI_CRATES:
        return "legacy-ui/won/render"
    return "active-core"


def main() -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--list", type=pathlib.Path, default=LIST_PATH, help="path to classification markdown")
    ap.add_argument("--check", action="store_true", help="fail if any extern \"C\" fn is unclassified")
    ap.add_argument("--strict", action="store_true", help="also fail if any listed entry is stale")
    ap.add_argument("--json", help="write summary JSON here")
    args = ap.parse_args()

    found = scan_worktree()
    actual = collections.Counter((p, fn) for p, fn, _ in found)
    listed, categories, conflicts = parse_list(args.list)

    unclassified: list[tuple[str, str, int]] = []
    for key, count in sorted(actual.items()):
        missing = count - listed.get(key, 0)
        if missing > 0:
            unclassified.append((key[0], key[1], missing))

    stale: list[tuple[str, str, int]] = []
    for key, count in sorted(listed.items()):
        extra = count - actual.get(key, 0)
        if extra > 0:
            stale.append((key[0], key[1], extra))

    # Build per-bucket summary from actual occurrences
    by_bucket: dict[str, dict[str, int]] = {}
    tot_foreign = 0
    tot_rust = 0
    tot_unclassified = 0
    for (rel_path, fn_name), count in sorted(actual.items()):
        b = bucket_of(rel_path)
        row = by_bucket.setdefault(b, {"foreign": 0, "rust_only": 0, "unclassified": 0})
        cat = categories.get((rel_path, fn_name))
        covered = min(count, listed.get((rel_path, fn_name), 0))
        missing = count - covered
        if cat == "foreign":
            row["foreign"] += covered
            tot_foreign += covered
        elif cat == "rust-only":
            row["rust_only"] += covered
            tot_rust += covered
        if missing > 0:
            row["unclassified"] += missing
            tot_unclassified += missing

    w = max((len(b) for b in by_bucket), default=10)
    print(f"{'bucket':<{w}} {'group':<22} {'foreign(a)':>10} {'rust_only(b)':>12} {'unclass':>8} {'total':>6}")
    for b in sorted(by_bucket, key=lambda k: (bucket_group(k), -by_bucket[k]["rust_only"], k)):
        r = by_bucket[b]
        tot = r["foreign"] + r["rust_only"] + r["unclassified"]
        print(
            f"{b:<{w}} {bucket_group(b):<22} {r['foreign']:>10} {r['rust_only']:>12} {r['unclassified']:>8} {tot:>6}"
        )
    print(
        f"{'TOTAL':<{w}} {'':<22} {tot_foreign:>10} {tot_rust:>12} {tot_unclassified:>8} {len(found):>6}"
    )

    if conflicts:
        print("\nCONFLICTS:")
        for c in conflicts:
            print(f"  {c}")
    if unclassified:
        print(f"\nUNCLASSIFIED ({sum(n for _, _, n in unclassified)}):")
        for p, fn, n in unclassified:
            suffix = f" (x{n})" if n > 1 else ""
            print(f"  {p}::{fn}{suffix}")
    if stale:
        print(f"\nSTALE ({sum(n for _, _, n in stale)}):")
        for p, fn, n in stale:
            suffix = f" (x{n})" if n > 1 else ""
            print(f"  {p}::{fn}{suffix}")

    if args.json:
        out = {
            "total": len(found),
            "foreign": tot_foreign,
            "rust_only": tot_rust,
            "unclassified": tot_unclassified,
            "stale": sum(n for _, _, n in stale),
            "by_bucket": by_bucket,
        }
        pathlib.Path(args.json).write_text(json.dumps(out, indent=2, sort_keys=True) + "\n", encoding="utf-8")

    if args.check or args.strict:
        failed = bool(conflicts or unclassified or (args.strict and stale))
        print("extern_c_classify: " + ("FAIL" if failed else "PASS"))
        return 1 if failed else 0
    return 0


if __name__ == "__main__":
    sys.exit(main())
