#!/usr/bin/env python3
"""Cross-platform cargo wrapper that builds ee-aoc and ee-sim and stages them to build/game/."""

from __future__ import annotations

import argparse
import os
import shutil
import subprocess
import sys
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent

BINS = (
    ("ee-aoc", "EE-AOC"),
    ("ee-sim", "EE-SIM"),
)


def find_cargo() -> str:
    exe = "cargo.exe" if sys.platform == "win32" else "cargo"
    found = shutil.which(exe)
    if found:
        return found
    home_cargo = Path.home() / ".cargo" / "bin" / exe
    if home_cargo.is_file():
        return str(home_cargo)
    return exe


def stage_binary(src_dir: Path, dst_dir: Path, cargo_name: str, win_name: str, is_windows: bool) -> Path:
    if is_windows:
        src_exe = src_dir / f"{cargo_name}.exe"
        dst_exe = dst_dir / f"{win_name}.exe"
    else:
        src_exe = src_dir / cargo_name
        dst_exe = dst_dir / cargo_name

    if not src_exe.is_file():
        raise SystemExit(f"build_game: expected binary not found: {src_exe}")

    dst_dir.mkdir(parents=True, exist_ok=True)
    shutil.copy2(src_exe, dst_exe)

    if is_windows:
        pdb_stem = cargo_name.replace("-", "_")
        for candidate in (src_dir / f"{pdb_stem}.pdb", src_dir / f"{cargo_name}.pdb"):
            if candidate.is_file():
                shutil.copy2(candidate, dst_dir / f"{win_name}.pdb")
                break

    return dst_exe


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    mode = parser.add_mutually_exclusive_group()
    mode.add_argument("--release", action="store_true", default=True, help="Build release profile (default)")
    mode.add_argument("--debug", action="store_true", help="Build debug profile")
    parser.add_argument(
        "--test-profile",
        action="store_true",
        help="Enable ee_game/test_profile feature into build/cargo-test and stage to build/game-test/",
    )
    parser.add_argument("--target", help="Optional Rust target triple (passed to cargo --target)")
    parser.add_argument("-j", "--jobs", type=int, help="Parallel build jobs (passed to cargo -j)")
    parser.add_argument(
        "--bin",
        dest="bins",
        action="append",
        choices=[name for name, _ in BINS],
        help="Build only the named binary (repeatable; default: both ee-aoc and ee-sim)",
    )
    parser.add_argument("--out", type=Path, help="Override output staging directory")
    args = parser.parse_args(argv)

    release = not args.debug
    profile_dir = "release" if release else "debug"
    selected = [(c, w) for c, w in BINS if not args.bins or c in args.bins]

    cmd = [find_cargo(), "build", "-p", "ee_game"]
    for cargo_name, _ in selected:
        cmd.extend(["--bin", cargo_name])
    if release:
        cmd.append("--release")
    if args.test_profile:
        cmd.extend(["--features", "ee_game/test_profile", "--target-dir", str(ROOT / "build" / "cargo-test")])
    if args.target:
        cmd.extend(["--target", args.target])
    if args.jobs:
        cmd.extend(["-j", str(args.jobs)])

    env = os.environ.copy()
    env.pop("CARGO_TARGET_DIR", None)

    print("build_game:", " ".join(cmd), flush=True)
    res = subprocess.run(cmd, cwd=ROOT, env=env)
    if res.returncode != 0:
        return res.returncode

    target_root = ROOT / "build" / ("cargo-test" if args.test_profile else "rust")
    src_dir = target_root / args.target / profile_dir if args.target else target_root / profile_dir
    dst_dir = args.out if args.out else ROOT / "build" / ("game-test" if args.test_profile else "game")
    is_windows = ("windows" in args.target) if args.target else (sys.platform == "win32")

    for cargo_name, win_name in selected:
        dst = stage_binary(src_dir, dst_dir, cargo_name, win_name, is_windows)
        print(f"build_game: staged {dst.relative_to(ROOT) if dst.is_relative_to(ROOT) else dst}", flush=True)

    return 0


if __name__ == "__main__":
    raise SystemExit(main())
