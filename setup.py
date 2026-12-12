"""One-shot setup for empire_earth_next.

  python -I setup.py [--check] [--no-install] [--no-build] [--no-data] [--4x] [-j N]
                     [--play-dir DIR] [--force-play-dir]

Run this once after cloning. It:
  1. checks Python 3.12+ and the build tools (LLVM, the VS C++ tools, 7-Zip, Rust, gh);
  2. installs what is missing with the platform's package manager (skip with --no-install);
  3. fetches the pinned Liberation and Noto CJK fonts (tools/fetch_posix.py fonts fonts-cjk);
  4. builds the game (tools/build_game.py on Windows, tools/xbuild.py game elsewhere);
  5. fetches the media releases into data/ (tools/fetch_data.py; --4x also takes the 1.3 GB textures);
  6. with --play-dir, makes a stand-alone play folder (tools/make_play_dir.py).

`--check` only reports what is missing and exits 1 if anything is. The game itself needs no retail install:
data/db and data/ai are in git and the media arrive from this repository's GitHub releases.

To update later, use `python -I update.py`.
"""
from __future__ import annotations

import argparse
import ctypes
import os
import pathlib
import platform
import shutil
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parent
MIN_PYTHON = (3, 12)

# Visual Studio 2022 Build Tools: the MSVC standard library, UCRT and Windows SDK (README "Building")
VS_OVERRIDE = ("--quiet --wait --add Microsoft.VisualStudio.Workload.VCTools "
               "--add Microsoft.VisualStudio.Component.VC.Tools.x86.x64 "
               "--add Microsoft.VisualStudio.Component.Windows11SDK.22621")
VSWHERE = pathlib.Path(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe")

# Debian/Ubuntu packages the Linux build needs (tools/setup_linux_bench.sh has the bench-only additions)
LINUX_PACKAGES = [
    "git", "python3", "clang", "lld", "llvm", "pkg-config", "libasound2-dev",
    "libx11-6", "libx11-xcb1", "libxcursor1", "libxi6", "libxkbcommon-x11-0",
    "libwayland-client0", "libxkbcommon0", "mesa-vulkan-drivers", "libvulkan1", "gh",
]


def env():
    """The environment for child processes, with the usual per-user tool directories on PATH (a tool installed
    by winget/rustup is not on this process's PATH yet)."""
    e = os.environ.copy()
    extra = [str(pathlib.Path.home() / ".cargo" / "bin")]
    if os.name == "nt":
        extra += [r"C:\Program Files\LLVM\bin", r"C:\Program Files\7-Zip",
                  r"C:\Program Files\Git\cmd", r"C:\Program Files\GitHub CLI"]
    else:
        extra += ["/usr/local/bin", "/opt/homebrew/bin", "/opt/homebrew/opt/python@3.12/bin"]
    e["PATH"] = os.pathsep.join(extra + [e.get("PATH", "")])
    return e


def which(name):
    p = shutil.which(name, path=env().get("PATH"))
    return p


def run(cmd, check=True):
    cmd = [str(c) for c in cmd]
    print("+", " ".join(cmd), flush=True)
    r = subprocess.run(cmd, cwd=ROOT, env=env())
    if check and r.returncode:
        sys.exit(f"command failed ({r.returncode}): {' '.join(cmd)}")
    return r.returncode


def sevenzip():
    for c in (os.environ.get("EE_7Z"), which("7z"), r"C:\Program Files\7-Zip\7z.exe"):
        if c and pathlib.Path(c).exists():
            return str(c)
    return None


def vs_tools_ok():
    if not VSWHERE.exists():
        return False
    r = subprocess.run([str(VSWHERE), "-latest", "-products", "*", "-requires",
                        "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationPath"],
                       capture_output=True, text=True, env=env())
    return r.returncode == 0 and bool(r.stdout.strip())


def linux_libs_ok(*libraries):
    """Check the versioned libraries loaded at runtime, including their dependencies."""
    try:
        for name in libraries:
            ctypes.CDLL(name)
    except OSError:
        return False
    return True


def winit_ok():
    """Check the active display backend, or either backend when setting up without a display."""
    wayland = linux_libs_ok("libwayland-client.so.0", "libxkbcommon.so.0")
    if os.environ.get("WAYLAND_DISPLAY") or os.environ.get("WAYLAND_SOCKET"):
        return wayland
    x11 = linux_libs_ok("libX11.so.6", "libX11-xcb.so.1", "libXcursor.so.1", "libXi.so.6",
                        "libxkbcommon-x11.so.0")
    return x11 if os.environ.get("DISPLAY") else x11 or wayland


def vulkan_ok():
    return which("vulkaninfo") is not None or any(pathlib.Path(p).exists() for p in (
        "/usr/lib/x86_64-linux-gnu/libvulkan.so.1", "/usr/lib/aarch64-linux-gnu/libvulkan.so.1"))


def prerequisites(system):
    """[(label, present, install key)]; the key selects the install action."""
    if system == "Windows":
        checks = [
            ("LLVM (clang-cl, lld-link, llvm-lib)",
             all(which(n) for n in ("clang-cl", "lld-link", "llvm-lib")), "LLVM"),
            ("Visual Studio 2022 Build Tools (C++ workload)", vs_tools_ok(), "VS"),
            ("7-Zip", sevenzip() is not None, "7zip"),
            ("Rust (rustup, cargo)", which("rustup") is not None and which("cargo") is not None, "Rust"),
            ("GitHub CLI (gh)", which("gh") is not None, "gh"),
        ]
    elif system == "Linux":
        checks = [
            ("clang", which("clang") is not None, "apt"),
            ("lld", (which("ld.lld") or which("lld")) is not None, "apt"),
            ("pkg-config and ALSA development files for cpal",
             which("pkg-config") is not None and
             subprocess.run(["pkg-config", "--exists", "alsa"], env=env()).returncode == 0, "apt"),
            ("winit display libraries (Wayland or X11)", winit_ok(), "apt"),
            ("Vulkan loader (Mesa lavapipe on a machine without a GPU)", vulkan_ok(), "apt"),
            ("Rust (rustup, cargo)", which("rustup") is not None and which("cargo") is not None, "rustup"),
            ("GitHub CLI (gh)", which("gh") is not None, "apt"),
        ]
    elif system == "Darwin":
        checks = [
            ("Xcode command line tools", which("xcrun") is not None or pathlib.Path("/usr/bin/xcrun").exists(),
             "xcode"),
            ("Rust (rustup, cargo)", which("rustup") is not None and which("cargo") is not None, "rustup"),
            ("GitHub CLI (gh)", which("gh") is not None, "brew"),
        ]
    else:
        sys.exit(f"unsupported platform: {system}")
    return checks


def install(system, missing):
    """Install the missing prerequisite keys. Missing names are safe to install piecemeal."""
    if system == "Windows":
        if not which("winget"):
            sys.exit("winget is missing: install App Installer from the Microsoft Store, then run this again")
        winget = ["winget", "install", "-e", "--accept-source-agreements", "--accept-package-agreements",
                  "--silent"]
        ids = {"LLVM": "LLVM.LLVM", "7zip": "7zip.7zip", "Rust": "Rustlang.Rustup", "gh": "GitHub.cli"}
        for key, package in ids.items():
            if key in missing:
                run([*winget, "--id", package])
        if "VS" in missing:
            print("Visual Studio Build Tools: this download is large and may ask for elevation", flush=True)
            run([*winget, "--id", "Microsoft.VisualStudio.2022.BuildTools", "--override", VS_OVERRIDE])
    elif system == "Linux":
        if missing & {"apt"}:
            if not which("apt-get"):
                sys.exit(f"apt-get is missing: install {' '.join(LINUX_PACKAGES)} with your package manager")
            sudo = [] if os.geteuid() == 0 else ["sudo"]
            run([*sudo, "apt-get", "update"])
            run([*sudo, "apt-get", "install", "-y", "--no-install-recommends", *LINUX_PACKAGES])
        if "rustup" in missing:
            install_rustup()
    elif system == "Darwin":
        if "xcode" in missing:
            print("installing the Xcode command line tools (a dialog may open)", flush=True)
            run(["xcode-select", "--install"], check=False)
        if "brew" in missing:
            if not which("brew"):
                sys.exit("Homebrew is missing: install it from https://brew.sh, then run this again")
        packages = []
        if "brew" in missing:
            packages.append("gh")
        if "rustup" in missing:
            packages += ["rustup"]
        if packages:
            run(["brew", "install", *packages])
        if "rustup" in missing:
            install_rustup()
    missing_after = {key for _, ok, key in prerequisites(system) if not ok}
    if missing_after:
        sys.exit("still missing: " + ", ".join(sorted(missing_after)) +
                 " (open a new terminal if a package manager just changed PATH)")


def install_rustup():
    if which("cargo"):
        return
    if which("rustup"):
        run(["rustup", "toolchain", "install", "stable"])
        run(["rustup", "default", "stable"])
        return
    print("installing Rust with rustup (https://rustup.rs)", flush=True)
    if os.name == "nt":
        sys.exit("rustup is missing: install it with `winget install Rustlang.Rustup`, then run this again")
    run(["sh", "-c", "curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --profile minimal"])


def fetch_toolchain():
    run([sys.executable, "-I", ROOT / "tools" / "fetch_posix.py", "fonts", "fonts-cjk"])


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


def make_play_dir(dest, force):
    args = [sys.executable, "-I", ROOT / "tools" / "make_play_dir.py", dest]
    if force:
        args.append("--force")
    run(args)


def newer_python():
    """A command for a Python >= 3.12 to run this script again with, or None."""
    candidates = []
    for name in ("python3.13", "python3.12", "python3"):
        p = which(name)
        if p:
            candidates.append([p])
    if os.name == "nt":
        local = pathlib.Path(os.environ.get("LOCALAPPDATA", "")) / "Programs" / "Python"
        for version in ("313", "312"):
            p = local / f"Python{version}" / "python.exe"
            if p.exists():
                candidates.append([str(p)])
        launcher = which("py")
        if launcher:
            for version in ("3.13", "3.12"):
                candidates.append([launcher, f"-{version}"])
    for cmd in candidates:
        r = subprocess.run([*cmd, "-I", "-c", "import sys; sys.exit(0 if sys.version_info >= (3, 12) else 1)"],
                           capture_output=True, env=env())
        if r.returncode == 0:
            return cmd
    return None


def report(system):
    print()
    print("ready.", flush=True)
    if system == "Windows":
        print(r"  game:  build\game\EE-AOC.exe")
        print(r'  data:  set EE_DATA_ROOT=%CD%\build\data-root   (PowerShell: $env:EE_DATA_ROOT = "$PWD\build\data-root")')
    else:
        print("  game:  build/xbuild/<target>/game/ee-aoc")
        print("  data:  EE_DATA_ROOT=$PWD/build/data-root build/xbuild/<target>/game/ee-aoc")
    print("  update later: python -I update.py", flush=True)


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter, epilog=__doc__)
    ap.add_argument("--check", action="store_true", help="only check the prerequisites")
    ap.add_argument("--no-install", action="store_true", help="do not install missing system packages")
    ap.add_argument("--no-build", action="store_true", help="fetch the toolchain and data, do not build")
    ap.add_argument("--no-data", action="store_true", help="do not download the media")
    ap.add_argument("--4x", dest="textures_4x", action="store_true", help="also fetch the optional 1.3 GB 4x textures")
    ap.add_argument("-j", "--jobs", type=int, default=os.cpu_count() or 4)
    ap.add_argument("--play-dir", type=pathlib.Path, help="also make a stand-alone play folder")
    ap.add_argument("--force-play-dir", action="store_true", help="replace an existing play folder")
    a = ap.parse_args()

    if sys.version_info < MIN_PYTHON:
        newer = newer_python()
        if newer:
            print(f"note: {sys.executable} is older than Python {MIN_PYTHON[0]}.{MIN_PYTHON[1]}; "
                  f"running with {' '.join(newer)}", flush=True)
            r = subprocess.run([*newer, "-I", str(ROOT / "setup.py"), *sys.argv[1:]], env=env())
            return r.returncode
        sys.exit(f"Python {MIN_PYTHON[0]}.{MIN_PYTHON[1]} or newer is required (this is "
                 f"{sys.version_info[0]}.{sys.version_info[1]}); install it, then run `setup.py` with it")
    system = platform.system()
    checks = prerequisites(system)
    missing = {key for _, ok, key in checks if not ok}
    if a.check:
        for label, ok, _ in checks:
            print(("ok    " if ok else "MISSING ") + label)
        return 1 if missing else 0
    if missing:
        if a.no_install:
            sys.exit("missing: " + ", ".join(label for label, ok, _ in checks if not ok))
        install(system, missing)

    fetch_toolchain()
    if not a.no_build:
        build(a.jobs, system)
    if not a.no_data:
        fetch_data(a.textures_4x)
    if a.play_dir:
        make_play_dir(a.play_dir, a.force_play_dir)
    report(system)
    return 0


if __name__ == "__main__":
    sys.exit(main())
