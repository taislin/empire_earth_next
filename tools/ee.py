"""Shared repository paths and toolchain locations (LLVM, MSVC STL, Windows SDK)."""
import os
import pathlib

ROOT = pathlib.Path(__file__).resolve().parent.parent


def _main_checkout(root):
    """The main checkout of a git worktree (its .git file names <main>/.git/worktrees/<name>), else root."""
    dot_git = root / ".git"
    if dot_git.is_file():
        line = dot_git.read_text(encoding="utf-8").strip()
        if line.startswith("gitdir:"):
            gitdir = pathlib.Path(line[len("gitdir:"):].strip())
            if gitdir.parent.name == "worktrees":
                return gitdir.parent.parent.parent
    return root


def _toolchain():
    """The downloaded toolchain parts (fonts, sysroot): EE_TOOLCHAIN, this checkout's toolchain/, or, in a worktree
    without one, the main checkout's (toolchain/ is not in git; a worktree that compiled without it embedded empty
    fonts, PORT_LEARNINGS "Empty fonts in a worktree")."""
    if "EE_TOOLCHAIN" in os.environ:
        return pathlib.Path(os.environ["EE_TOOLCHAIN"])
    own = ROOT / "toolchain"
    if own.is_dir():
        return own
    shared = _main_checkout(ROOT) / "toolchain"
    return shared if shared.is_dir() else own


TOOLCHAIN = _toolchain()

# ---- toolchain (LLVM, the MSVC STL and the Windows SDK of VS 2022 Build Tools; env overrides) ----
LLVM = pathlib.Path(os.environ.get("EE_LLVM", r"C:\Program Files\LLVM\bin"))
CLANG = LLVM / "clang-cl.exe"
LLD_LINK = LLVM / "lld-link.exe"


def _newest(d):
    subs = [p for p in pathlib.Path(d).iterdir() if p.is_dir()] if pathlib.Path(d).exists() else []
    if not subs:
        raise SystemExit(f"nothing in {d}: install VS 2022 Build Tools with the C++ workload (see README)")
    return max(subs, key=lambda p: [int(x) if x.isdigit() else 0 for x in p.name.split(".")])


_VS = None


def _vs_install():
    """The newest Visual Studio installation with the x86/x64 C++ tools (vswhere; any edition: Build Tools here,
    Enterprise on CI runners)."""
    global _VS
    if _VS is None:
        import subprocess
        vswhere = pathlib.Path(r"C:\Program Files (x86)\Microsoft Visual Studio\Installer\vswhere.exe")
        path = ""
        if vswhere.exists():
            path = subprocess.run([str(vswhere), "-latest", "-products", "*", "-requires",
                                   "Microsoft.VisualStudio.Component.VC.Tools.x86.x64", "-property", "installationPath"],
                                  capture_output=True, text=True).stdout.strip()
        if not path:
            raise SystemExit("no Visual Studio with the C++ x86/x64 tools: install VS 2022 Build Tools with the C++ "
                             "workload (README), or set EE_MSVC_DIR")
        _VS = pathlib.Path(path.splitlines()[0])
    return _VS


def modern_dirs():
    """(MSVC tools dir, Windows SDK include dir, Windows SDK lib dir, Windows SDK bin dir)."""
    msvc = os.environ.get("EE_MSVC_DIR")
    if not msvc:
        msvc = _newest(_vs_install() / "VC" / "Tools" / "MSVC")
    msvc = pathlib.Path(msvc)
    kits = pathlib.Path(os.environ.get("EE_WINSDK_ROOT", r"C:\Program Files (x86)\Windows Kits\10"))
    sdk_inc = pathlib.Path(os.environ.get("EE_WINSDK_DIR") or _newest(kits / "Include"))
    return msvc, sdk_inc, kits / "Lib" / sdk_inc.name, kits / "bin" / sdk_inc.name


ARCH = "x64"


def lib_paths():
    """The /LIBPATH: arguments for the x64 MSVC runtime and Windows SDK libraries."""
    msvc, _, sdk_lib, _ = modern_dirs()
    return [f"/LIBPATH:{msvc / 'lib' / ARCH}", f"/LIBPATH:{sdk_lib / 'ucrt' / ARCH}",
            f"/LIBPATH:{sdk_lib / 'um' / ARCH}"]


# the static runtime: MSVC CRT + vcruntime + UCRT + the MSVC STL (+ kernel32, which their startup code imports)
RUNTIME_LIBS = ["libcmt.lib", "libvcruntime.lib", "libucrt.lib", "legacy_stdio_definitions.lib",
                "legacy_stdio_wide_specifiers.lib", "libcpmt.lib", "oldnames.lib", "kernel32.lib"]
