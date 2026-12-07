"""Update an existing play directory (made by tools/make_play_dir.py, or by hand) with the current
build: the exe (and its pdb) and the db/ai scripts, optionally the media. The play directory's own
settings are preserved:

  - OUT\\config.yaml (scenario_engine, window size, ...)
  - OUT\\Data\\ai\\ageofai\\settings.lua (the LLM key and per-player voice settings)

Everything else (Users, saves, logs, the media) is left alone unless --data refreshes it.

  python -I tools/update_play_dir.py OUT [--exe PATH] [--data TREE|ZIP ...] [--no-db] [--no-ai]

OUT must already contain a Data folder. The exe defaults to build\\game\\EE-AOC.exe.
"""
import argparse
import json
import pathlib
import shutil
import subprocess
import sys
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
TOOLS = ROOT / "tools"


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("out", type=pathlib.Path)
    ap.add_argument("--exe", type=pathlib.Path, help="the game exe (default build/game/EE-AOC.exe)")
    ap.add_argument("--data", type=pathlib.Path, action="append",
                    help="also refresh the media from a tree or bundle (repeatable, each over the ones before)")
    ap.add_argument("--no-db", action="store_true", help="do not refresh Data/db")
    ap.add_argument("--no-ai", action="store_true", help="do not refresh Data/ai")
    a = ap.parse_args()

    out = a.out.resolve()
    if not out.is_dir() or not (out / "Data").is_dir():
        # build the play directory from scratch, then update it in place
        print(f"{out}: not a play directory, building it first", flush=True)
        cmd = [sys.executable, "-I", str(ROOT / "tools" / "make_play_dir.py"), str(out)]
        exe_arg = a.exe if a.exe else (ROOT / "build" / "game" / "EE-AOC.exe")
        cmd += ["--exe", str(exe_arg)]
        if a.data:
            for d in a.data:
                cmd += ["--data", str(d)]
        r = subprocess.run(cmd)
        if r.returncode:
            sys.exit(f"make_play_dir failed (exit {r.returncode})")
    data = out / "Data"
    if not data.is_dir():
        sys.exit(f"{data} does not exist: not a play directory")
    exe = (a.exe or ROOT / "build" / "game" / "EE-AOC.exe").resolve()
    if not exe.is_file():
        sys.exit(f"{exe} does not exist: build it first (python -I tools/build_game.py)")

    sys.path.insert(0, str(TOOLS))
    import open_data  # noqa: E402
    try:
        import make_play_dir as mpd  # noqa: E402
    except Exception:  # pragma: no cover
        mpd = None

    # --- back up the settings that must survive the refresh ---
    config_path = out / "config.yaml"
    settings_lua = data / "ai" / "ageofai" / "settings.lua"
    backup = {}
    if config_path.is_file():
        backup["config"] = config_path.read_bytes()
    if settings_lua.is_file():
        backup["settings_lua"] = settings_lua.read_bytes()

    t0 = time.time()
    # --- exe ---
    shutil.copy2(exe, out / "EE-AOC.exe")
    pdb = exe.with_suffix(".pdb")
    if pdb.is_file():
        shutil.copy2(pdb, out / "EE-AOC.pdb")
    print(f"exe: {exe.name} -> {out / 'EE-AOC.exe'}", flush=True)

    # --- AgeOfAI options: seed a default only if the play dir does not already have one, so user edits survive ---
    opts_dir = data / "Random Map Scripts"
    opts_file = opts_dir / "AgeOfAI Options.txt"
    src_opts = ROOT / "tools" / "AgeOfAI Options.txt"
    if not opts_file.is_file() and src_opts.is_file():
        opts_dir.mkdir(parents=True, exist_ok=True)
        shutil.copy2(src_opts, opts_file)
        print(f"options: seeded {opts_file} from {src_opts}", flush=True)

    # --- db / ai (unlinked-and-rebuilt by open_data, so the backups above are essential) ---
    if not a.no_db:
        open_data.refresh_db(out)
        print("Data/db refreshed from this checkout's data/db", flush=True)
    if not a.no_ai:
        open_data.refresh_scripts(out)
        print("Data/ai refreshed from this checkout's data/ai (settings.lua restored below)", flush=True)

    # --- optional media refresh ---
    if a.data:
        for d in a.data:
            d = d.resolve()
            if not d.exists():
                sys.exit(f"{d} does not exist")
            if mpd is not None:
                mpd.copy_data(d, out)
            else:
                if d.suffix.lower() == ".zip":
                    import zipfile
                    with zipfile.ZipFile(d) as z:
                        z.extractall(out)
                else:
                    for item in d.iterdir():
                        if item.is_dir():
                            shutil.copytree(item, out / item.name, dirs_exist_ok=True)
                        else:
                            shutil.copy2(item, out / item.name)
            print(f"media refreshed from {d}", flush=True)
        open_data.drop_binary_forms(out) if hasattr(open_data, "drop_binary_forms") else None

    # --- restore the settings that must survive ---
    if "config" in backup:
        config_path.write_bytes(backup["config"])
        print(f"preserved {config_path.name}", flush=True)
    if "settings_lua" in backup:
        settings_lua.parent.mkdir(parents=True, exist_ok=True)
        settings_lua.write_bytes(backup["settings_lua"])
        print(f"preserved {settings_lua.relative_to(out)} (LLM key, voice settings)", flush=True)

    # --- record ---
    play = out / "play.json"
    info = {}
    if play.is_file():
        try:
            info = json.loads(play.read_text(encoding="utf-8"))
        except Exception:
            info = {}
    info["exe"] = str(exe)
    info["updated"] = time.strftime("%Y-%m-%d %H:%M:%S")
    play.write_text(json.dumps(info, indent=2) + "\n", encoding="utf-8")

    print(f"updated in {time.time() - t0:.0f} s: run {out / 'EE-AOC.exe'}")


if __name__ == "__main__":
    main()
