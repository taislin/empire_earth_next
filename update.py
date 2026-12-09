"""Update a checkout of empire_earth_next.

  python -I update.py [--no-pull] [--no-toolchain] [--no-build] [--no-data] [--4x] [-j N]
                     [--remote NAME] [--branch NAME] [--force]

What it does, in order:
  1. pulls the current branch from its upstream (merge, never rebase; --remote/--branch override);
  2. refreshes the pinned SDL3 sources and Liberation and Noto CJK fonts (tools/fetch_posix.py sdl3 fonts
     fonts-cjk);
  3. if a converted data tree exists (build/open_data/tree), copies the checkout's data/db and data/ai into it;
  4. rebuilds the game (tools/build_game.py on Windows, tools/xbuild.py game elsewhere);
  5. fetches only the media release parts that are newer than the ones already in data/
     (tools/fetch_data.py; --4x also takes the optional 1.3 GB textures).

The db tables, rules documents and AI scripts come with the pull; nothing is copied for a run that uses data/
directly. A dirty working tree stops the pull unless --force is given. `python -I setup.py` is the first-time
install; this script assumes the tools are already there.
"""
from __future__ import annotations

import argparse
import os
import pathlib
import platform
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent


def env():
    """Child processes see the per-user tool directories (rustup's cargo, winget's LLVM)."""
    e = os.environ.copy()
    extra = [str(pathlib.Path.home() / ".cargo" / "bin")]
    if os.name == "nt":
        extra += [r"C:\Program Files\LLVM\bin", r"C:\Program Files\CMake\bin", r"C:\Program Files\Ninja",
                  r"C:\Program Files\7-Zip", r"C:\Program Files\Git\cmd", r"C:\Program Files\GitHub CLI"]
    else:
        extra += ["/usr/local/bin", "/opt/homebrew/bin", "/opt/homebrew/opt/python@3.12/bin"]
    e["PATH"] = os.pathsep.join(extra + [e.get("PATH", "")])
    return e


def which(name):
    return shutil.which(name, path=env().get("PATH"))


def run(cmd, check=True):
    cmd = [str(c) for c in cmd]
    print("+", " ".join(cmd), flush=True)
    r = subprocess.run(cmd, cwd=ROOT, env=env())
    if check and r.returncode:
        sys.exit(f"command failed ({r.returncode}): {' '.join(cmd)}")
    return r.returncode


def git(*args, check=True):
    return run(["git", *args], check=check)


def current_branch():
    r = subprocess.run(["git", "rev-parse", "--abbrev-ref", "HEAD"], cwd=ROOT, capture_output=True, text=True,
                       env=env())
    return r.stdout.strip() if r.returncode == 0 else ""


def upstream():
    r = subprocess.run(["git", "rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"], cwd=ROOT,
                       capture_output=True, text=True, env=env())
    return r.stdout.strip() if r.returncode == 0 else ""


def dirty():
    r = subprocess.run(["git", "status", "--porcelain", "--untracked-files=no"], cwd=ROOT, capture_output=True,
                       text=True, env=env())
    return r.stdout.strip()


def pull(remote, branch, force):
    if dirty() and not force:
        sys.exit("the working tree has local changes: commit or stash them, or pass --force")
    git("fetch", "--all", "--prune", check=False)
    if remote or branch:
        target = branch or current_branch()
        if not target or target == "HEAD":
            sys.exit("HEAD is detached: check out a branch first (or use --branch NAME)")
        git("pull", "--no-rebase", "--no-edit", remote or "origin", target)
    else:
        if not current_branch() or current_branch() == "HEAD":
            sys.exit("HEAD is detached: check out a branch first")
        up = upstream()
        if not up:
            sys.exit(f"branch {current_branch()} has no upstream: use --remote NAME --branch NAME")
        print(f"branch {current_branch()} tracks {up}", flush=True)
        git("pull", "--no-rebase", "--no-edit")


def fetch_toolchain():
    run([sys.executable, "-I", ROOT / "tools" / "fetch_posix.py", "sdl3", "fonts", "fonts-cjk"])


def sync_tree():
    tree = ROOT / "build" / "open_data" / "tree"
    if (tree / "open_data.json").exists():
        run([sys.executable, "-I", ROOT / "tools" / "open_data.py", "sync", tree])
    else:
        print(f"note: no converted tree at {tree} (data/ is the game's Data folder)", flush=True)


def build(jobs, system):
    if system == "Windows":
        run([sys.executable, "-I", ROOT / "tools" / "build_game.py", "-j", str(jobs)])
    else:
        run([sys.executable, "-I", ROOT / "tools" / "xbuild.py", "game", "-j", str(jobs)])


def fetch_data(with_4x):
    if which("gh"):
        auth = subprocess.run([which("gh"), "auth", "status"], capture_output=True, text=True, env=env())
        if auth.returncode:
            print("note: gh is not logged in (run `gh auth login` if the download fails)", flush=True)
    args = [sys.executable, "-I", ROOT / "tools" / "fetch_data.py"]
    if not with_4x:
        args += ["--without", "textures-4x"]
    run(args)


def report(system):
    print()
    print("up to date.", flush=True)
    if system == "Windows":
        print(r"  run:   build\game\EE-AOC.exe")
        print(r'  data:  set EE_DATA_ROOT=%CD%\build\data-root   (PowerShell: $env:EE_DATA_ROOT = "$PWD\build\data-root")')
    else:
        print("  run:   EE_DATA_ROOT=$PWD/build/data-root build/xbuild/<target>/game/ee-aoc")


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter, epilog=__doc__)
    ap.add_argument("--no-pull", action="store_true", help="skip git pull")
    ap.add_argument("--no-toolchain", action="store_true", help="skip fetching the pinned SDL3 and fonts")
    ap.add_argument("--no-build", action="store_true", help="skip the build")
    ap.add_argument("--no-data", action="store_true", help="skip the media download")
    ap.add_argument("--4x", dest="textures_4x", action="store_true", help="also fetch the optional 1.3 GB 4x textures")
    ap.add_argument("-j", "--jobs", type=int, default=os.cpu_count() or 4)
    ap.add_argument("--remote", help="the remote to pull (default: the branch's upstream)")
    ap.add_argument("--branch", help="the branch to pull (default: the current branch)")
    ap.add_argument("--force", action="store_true", help="pull even with local changes")
    a = ap.parse_args()

    if not (ROOT / ".git").exists():
        sys.exit(f"{ROOT} is not a git checkout")
    if not a.no_pull:
        pull(a.remote, a.branch, a.force)
    if not a.no_toolchain:
        fetch_toolchain()
    sync_tree()
    system = platform.system()
    if not a.no_build:
        build(a.jobs, system)
    if not a.no_data:
        fetch_data(a.textures_4x)
    report(system)
    return 0


if __name__ == "__main__":
    sys.exit(main())
