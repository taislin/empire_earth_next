#!/usr/bin/env python3
"""POSIX cargo build and macOS app bundle helper.

  python3 -I tools/xbuild.py game [--target T] [-j N] [--debug] [--smoke]
  python3 -I tools/xbuild.py sim  [--target T] [-j N] [--debug] [--smoke]
  python3 -I tools/xbuild.py bundle-macos [--exe PATH] [--out DIR]
  python3 -I tools/xbuild.py targets

Builds `ee-aoc` and `ee-sim` via cargo (SDL3 is built by `ee_base/build.rs` from `sdl3-src`),
stages them to `build/game/` and `build/xbuild/<target>/game/`, and on macOS creates
`Empire Earth AoC.app` (Info.plist, AppIcon.icns, binary).
"""

from __future__ import annotations

import argparse
import os
import pathlib
import platform
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = pathlib.Path(os.environ.get("EE_XBUILD_OUT", ROOT / "build" / "xbuild"))
GAME_ICON = ROOT / "src" / "Empire Earth" / "res" / "icon102.ico"

TARGETS: dict[str, str] = {
    "linux-x86_64": "x86_64-unknown-linux-gnu",
    "macos-arm64": "aarch64-apple-darwin",
    "macos-x86_64": "x86_64-apple-darwin",
    "windows-x86_64": "x86_64-pc-windows-msvc",
}

MACOS_INFO_PLIST = """<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>CFBundleExecutable</key><string>ee-aoc</string>
    <key>CFBundleIconFile</key><string>AppIcon</string>
    <key>CFBundleIdentifier</key><string>net.empire-earth-next.aoc</string>
    <key>CFBundleName</key><string>Empire Earth AoC</string>
    <key>CFBundlePackageType</key><string>APPL</string>
    <key>CFBundleShortVersionString</key><string>1.0</string>
    <key>LSMinimumSystemVersion</key><string>11.0</string>
    <key>NSHighResolutionCapable</key><false/>
</dict>
</plist>
"""


def host_target_name() -> str:
    arch = "arm64" if platform.machine().lower() in ("arm64", "aarch64") else "x86_64"
    if sys.platform == "win32":
        return "windows-x86_64"
    if sys.platform == "darwin":
        return f"macos-{arch}"
    return f"linux-{arch}"


def icon_bgra() -> tuple[int, bytes]:
    """The game icon's largest 32-bit image -> (size, BGRA rows top-down)."""
    data = GAME_ICON.read_bytes()
    best = None
    for i in range(struct.unpack_from("<H", data, 4)[0]):
        w, _h, _, _, _, bpp, _size, off = struct.unpack_from("<BBBBHHII", data, 6 + 16 * i)
        w = w or 256
        if bpp == 32 and data[off : off + 4] != b"\x89PNG" and (best is None or w > best[0]):
            best = (w, off)
    if best is None:
        sys.exit(f"{GAME_ICON}: no 32-bit image")
    w, off = best
    header = struct.unpack_from("<I", data, off)[0]
    pixels = data[off + header : off + header + w * w * 4]
    rows = [pixels[(w - 1 - y) * w * 4 : (w - y) * w * 4] for y in range(w)]
    return w, b"".join(rows)


def macos_icns(out_file: pathlib.Path) -> None:
    """AppIcon.icns for the app bundle: the 32x32 icon enlarged nearest-neighbour; iconutil makes the .icns."""
    size, bgra = icon_bgra()

    def png(n: int) -> bytes:
        raw = bytearray()
        for y in range(n):
            raw.append(0)
            sy = y * size // n
            for x in range(n):
                sx = x * size // n
                b, g, r, a = bgra[(sy * size + sx) * 4 : (sy * size + sx) * 4 + 4]
                raw += bytes((r, g, b, a))

        def chunk(kind: bytes, body: bytes) -> bytes:
            return struct.pack(">I", len(body)) + kind + body + struct.pack(">I", zlib.crc32(kind + body) & 0xFFFFFFFF)

        return (
            b"\x89PNG\r\n\x1a\n"
            + chunk(b"IHDR", struct.pack(">IIBBBBB", n, n, 8, 6, 0, 0, 0))
            + chunk(b"IDAT", zlib.compress(bytes(raw), 9))
            + chunk(b"IEND", b"")
        )

    with tempfile.TemporaryDirectory() as temp:
        iconset = pathlib.Path(temp) / "AppIcon.iconset"
        iconset.mkdir()
        for n in (16, 32, 128, 256, 512):
            (iconset / f"icon_{n}x{n}.png").write_bytes(png(n))
            (iconset / f"icon_{n}x{n}@2x.png").write_bytes(png(n * 2))
        subprocess.run(["iconutil", "-c", "icns", str(iconset), "-o", str(out_file)], check=True)


def make_macos_bundle(exe: pathlib.Path, out_dir: pathlib.Path) -> pathlib.Path:
    app = out_dir / "Empire Earth AoC.app" / "Contents"
    if app.parent.exists():
        shutil.rmtree(app.parent)
    (app / "MacOS").mkdir(parents=True)
    (app / "Resources").mkdir()
    shutil.copy2(exe, app / "MacOS" / "ee-aoc")
    (app / "MacOS" / "ee-aoc").chmod(0o755)
    (app / "Info.plist").write_text(MACOS_INFO_PLIST, encoding="utf-8")
    macos_icns(app / "Resources" / "AppIcon.icns")
    print(f"app bundle {app.parent}", flush=True)
    return app.parent


def cmd_game(a: argparse.Namespace) -> int:
    if a.sanitize:
        sys.exit(
            f"--sanitize {a.sanitize}: stable Rust does not support -Zsanitizer={a.sanitize}; "
            f"use nightly cargo with RUSTFLAGS='-Zsanitizer={a.sanitize}' directly"
        )
    host = host_target_name()
    target = a.target
    if target.startswith("windows"):
        sys.exit("for Windows, use: python -I tools/build_game.py")

    out_dir = OUT / target / "game"
    cmd = [sys.executable, "-I", str(ROOT / "tools" / "build_game.py")]
    if a.debug:
        cmd.append("--debug")
    if a.j:
        cmd.extend(["-j", str(a.j)])
    if target != host:
        cmd.extend(["--target", TARGETS[target]])
    cmd.extend(["--out", str(out_dir)])

    res = subprocess.run(cmd, cwd=ROOT)
    if res.returncode != 0:
        return res.returncode

    # Also mirror into build/game/ for native builds so default tool paths stay up to date.
    if target == host:
        game_dir = ROOT / "build" / "game"
        game_dir.mkdir(parents=True, exist_ok=True)
        for name in ("ee-aoc", "ee-sim"):
            src = out_dir / name
            if src.is_file():
                shutil.copy2(src, game_dir / name)

    exe = out_dir / "ee-aoc"
    sim = out_dir / "ee-sim"
    if a.cmd == "sim":
        if a.smoke and target == host:
            return subprocess.run([str(sim), "--help"]).returncode
        return 0

    if target.startswith("macos"):
        make_macos_bundle(exe, out_dir)
    if a.smoke and target == host:
        return subprocess.run([str(exe), "--smoke-test"]).returncode
    return 0


def cmd_bundle_macos(a: argparse.Namespace) -> int:
    exe = a.exe.resolve()
    if not exe.is_file():
        sys.exit(f"{exe} does not exist: build it first (python3 -I tools/build_game.py)")
    make_macos_bundle(exe, a.out.resolve())
    return 0


def cmd_targets(_a: argparse.Namespace) -> int:
    host = host_target_name()
    for name, triple in TARGETS.items():
        mark = "host" if name == host else "    "
        print(f"{name:16} {mark}  {triple}")
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    for name in ("game", "sim"):
        p = sub.add_parser(name)
        p.add_argument("--target", default=host_target_name(), choices=sorted(TARGETS))
        p.add_argument("-j", type=int, default=None)
        p.add_argument("--debug", action="store_true", help="Build debug profile")
        p.add_argument("--smoke", action="store_true", help="Run --smoke-test (game) or --help (sim)")
        p.add_argument("--sanitize", choices=["address", "undefined"], help="Unsupported on stable Rust")
    b = sub.add_parser("bundle-macos")
    b.add_argument("--exe", type=pathlib.Path, default=ROOT / "build" / "game" / "ee-aoc")
    b.add_argument("--out", type=pathlib.Path, default=ROOT / "build" / "game")
    sub.add_parser("targets")

    a = ap.parse_args(argv)
    handlers = {
        "game": cmd_game,
        "sim": cmd_game,
        "bundle-macos": cmd_bundle_macos,
        "targets": cmd_targets,
    }
    return handlers[a.cmd](a)


if __name__ == "__main__":
    raise SystemExit(main())
