"""Compare Linux ee_game rustc -Wunsafe-code JSON with the latest per-file inventory."""
import argparse
import collections
import csv
import json
import pathlib

ROOT = pathlib.Path(__file__).resolve().parents[2]
INVENTORY = ROOT / "docs/progress/ee-game-unsafe-by-file.csv"


def counts(lines):
    sites = collections.defaultdict(set)
    reports = collections.Counter()
    finished = False
    for line in lines:
        item = json.loads(line)
        if item["reason"] == "build-finished":
            finished = item["success"]
        if item["reason"] != "compiler-message" or item["target"]["name"] != "ee_game":
            continue
        message = item["message"]
        if (message["code"] or {}).get("code") != "unsafe_code":
            continue
        span = next(s for s in message["spans"] if s["is_primary"])
        path = span["file_name"].replace("\\", "/").removeprefix("crates/ee_game/src/")
        reports[path] += 1
        sites[path].add((span["line_start"], span["column_start"]))
    if not finished or not reports:
        raise ValueError("expected a successful ee_game library build with -Wunsafe-code diagnostics")
    return {path: (len(points), reports[path]) for path, points in sites.items()}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("jsonl", type=pathlib.Path, help="cargo rustc --message-format=json output")
    parser.add_argument("--check", action="store_true", help="fail on any difference from the last snapshot")
    args = parser.parse_args()
    with INVENTORY.open(newline="", encoding="utf-8") as stream:
        rows = csv.reader(stream)
        header = next(rows)
        baseline = {row[0]: (int(row[-2]), int(row[-1])) for row in rows}
    try:
        with args.jsonl.open(encoding="utf-8") as stream:
            current = counts(stream)
    except (OSError, ValueError, KeyError, StopIteration) as error:
        parser.error(f"cannot read compiler output: {error}")

    print(f"Baseline: {header[-2]} / {header[-1]}")
    changed = False
    for path in sorted(baseline.keys() | current.keys()):
        old = baseline.get(path, (0, 0))
        new = current.get(path, (0, 0))
        if old != new:
            changed = True
            print(f"{path}: sites {old[0]} -> {new[0]}, reports {old[1]} -> {new[1]}")
    print(f"{sum(s for s, _ in current.values())} sites, "
          f"{sum(r for _, r in current.values())} reports, {len(current)} files")
    return int(args.check and changed)


if __name__ == "__main__":
    raise SystemExit(main())
