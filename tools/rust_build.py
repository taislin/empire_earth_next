"""The Rust workspace gates and cargo helpers.

  python -I tools/rust_build.py gate                   cargo test, clippy -D warnings, rustfmt --check

Outputs stay under this checkout's build/rust, so worktrees do not share them.
"""
import argparse
import os
import pathlib
import platform
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
RUST = ROOT
# Per checkout, always: cargo gives path crates the same hash in every worktree, so in a shared target directory a
# checkout can run or link what another checkout built (PORT_LEARNINGS "A shared CARGO_TARGET_DIR")
TARGET_DIR = ROOT / "build" / "rust"
TRIPLES = {"windows-x86_64": "x86_64-pc-windows-msvc", "linux-x86_64": "x86_64-unknown-linux-gnu",
           "macos-arm64": "aarch64-apple-darwin", "macos-x86_64": "x86_64-apple-darwin"}


def host_target():
    machine = platform.machine().lower()
    if sys.platform == "win32":
        return "windows-x86_64"
    if sys.platform == "darwin":
        return "macos-arm64" if machine in ("arm64", "aarch64") else "macos-x86_64"
    return "linux-x86_64"


def cargo():
    found = shutil.which("cargo")
    if found:
        return found
    home = pathlib.Path(os.environ.get("CARGO_HOME", pathlib.Path.home() / ".cargo"))
    candidate = home / "bin" / ("cargo.exe" if sys.platform == "win32" else "cargo")
    if candidate.exists():
        return str(candidate)
    sys.exit("cargo not found: install rustup (Windows: winget install Rustlang.Rustup; macOS: brew install rustup)")


def cargo_env(target=None):
    """The environment cargo runs in. Pure, so that tools/rust_build_test can check it."""
    env = dict(os.environ, CARGO_TARGET_DIR=str(TARGET_DIR))
    if target in ("macos-arm64", "macos-x86_64"):   # as the C++ (tools/xbuild.py)
        env.setdefault("MACOSX_DEPLOYMENT_TARGET", "11.0" if target == "macos-arm64" else "10.15")
    if target == "linux-x86_64" and sys.platform != "linux":
        # the library's one C part (Lua, compiled by mlua-sys's build script through the cc crate) needs the cross
        # compiler tools/xbuild.py uses for the C++: LLVM's clang against the Debian sysroot
        sys.path.insert(0, str(ROOT / "tools"))   # (python -I leaves the script's folder out)
        import ee
        triple = TRIPLES[target].replace("-", "_")
        exe = ".exe" if sys.platform == "win32" else ""
        llvm = ee.LLVM if sys.platform == "win32" else pathlib.Path()
        env.setdefault(f"CC_{triple}", str(llvm / f"clang{exe}"))
        env.setdefault(f"AR_{triple}", str(llvm / f"llvm-ar{exe}"))
        sysroot = (ee.TOOLCHAIN / "sysroot" / "debian_bullseye_amd64").as_posix()
        env.setdefault(f"CFLAGS_{triple}", f"--target=x86_64-linux-gnu --sysroot={sysroot}")
    return env


def lib_path(target):
    name = "ee_game.lib" if target.startswith("windows") else "libee_game.a"
    return TARGET_DIR / TRIPLES[target] / "release" / name


def run_cargo(args, target=None):
    return subprocess.run([cargo(), *args], cwd=RUST, env=cargo_env(target)).returncode


def ensure(target=None, features=()):
    """Builds ee_game for the target if it is out of date."""
    target = target or host_target()
    args = ["build", "--release", "-p", "ee_game", "--target", TRIPLES[target]]
    if features:
        args += ["--features", ",".join(features)]
    code = run_cargo(args, target)
    if code:
        sys.exit(f"cargo build for {target} failed ({code})")
    lib = lib_path(target)
    if not features:
        return lib
    kept = lib.with_name(f"{lib.stem}-{'-'.join(features)}{lib.suffix}")
    kept.unlink(missing_ok=True)
    try:
        os.link(lib, kept)
    except OSError:
        shutil.copy2(lib, kept)
    return kept


def fmt_packages():
    """rustfmt's -p list: the workspace's crates."""
    return [arg for crate in sorted(p.name for p in (RUST / "crates").iterdir() if p.is_dir()) for arg in ("-p", crate)]


# the gate's header test, and what `header` runs after writing: one command, so the two cannot disagree
HEADER_CHECK = ["run", "-q", "-p", "xtask", "--", "cbindgen", "--check"]
HEADER_WRITE = ["run", "-q", "-p", "xtask", "--", "cbindgen"]


def gate():
    steps = [("test", ["test", "--workspace"]),
             ("clippy", ["clippy", "--workspace", "--no-deps", "--all-targets", "--", "-D", "warnings"]),
             ("rustfmt", ["fmt", "--check", *fmt_packages()])]
    for name, args in steps:
        print(f"== {name}", flush=True)
        code = run_cargo(args)
        if code:
            sys.exit(f"rust gate: {name} failed ({code})")
    print("rust gate: PASS")
    return 0


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("command", choices=["build", "gate", "header"])
    ap.add_argument("--target", choices=sorted(TRIPLES))
    a = ap.parse_args()
    if a.command == "build":
        print(ensure(a.target))
        return 0
    if a.command == "gate":
        return gate()
    return header()


def header():
    """Regenerates the headers, then runs the gate's own check over them: `header` reports them current only when
    the gate would (it printed "current" after writing before, whatever the gate's check then found)."""
    code = run_cargo(HEADER_WRITE)
    if code:
        return code
    code = run_cargo(HEADER_CHECK)
    if code:
        print("rust_build header: the gate's header check still finds a header stale after writing it", file=sys.stderr)
    return code


if __name__ == "__main__":
    sys.exit(main())
