"""TEST ONLY: the simulation oracle for the Rust port (docs/RUST_PLAN.md 2.1, 3): seeded EE-SIM games and their AI traces.

  python -I tools/sim_oracle.py run NAME [--exe EXE] [--seeds 2-7] [--jobs 3] [--data open] [--checksums]
                                       [--autosave-ms N]                              -> build/rust_oracle/NAME/
  python -I tools/sim_oracle.py compare BASE NAME [--root DIR]
  python -I tools/sim_oracle.py ticks BASE NAME [--root DIR]
  python -I tools/sim_oracle.py saveload NAME [--exe EXE] [--seeds 2-7] [--at 600,1350,2100] [--jobs 3] [--data open]
                                        [--compare-only] [--settings oracle,islands,...|all] [--clean]
                                        [--expect FILE] [--write-expect FILE]
  python -I tools/sim_oracle.py selftest

`run` plays a 2-AI Hard game of 2700 game seconds per seed (no cheats) and keeps its EE-AI trace. `compare` checks the
decision lines (EE-AI, not EE-AIPROF's timings) of two runs seed by seed and names the first difference. A port must
leave every seed identical; a deliberate change is a rebaseline in its own commit. --root reads BASE from another
checkout's build/rust_oracle (e.g. the main checkout's reference run `ref`).

--checksums also writes EE-SIM's per-communications-tick checksum lines (--checksum-trace, ct-SEED.txt: the tick, the
physics random seed, the out-of-synch checksum, units, AI; docs/RUST_PLAN.md R5a.1). Reading them changes nothing, so
the EE-AI trace of such a run equals one without. `ticks` compares two runs' checksum lines and names the first
divergent communications tick and the fields that differ there: it pins a divergence to one 350 ms tick where
`compare` pins it to a decision. --autosave-ms runs the game's autosave (EE-SIM's default is none): a save must not
change the game (R5a.2), so such a run must trace like one without. `selftest` checks the tick comparison on made-up
traces (no game).

`saveload` is the "load equals continue" test (R5a.2): per seed, one game to the end with the checksum lines and a save
at each --at game second (EE-SIM --save-at: save-SEED-T.ees); then, per save, a fresh process loads it (EE-SIM
--load-save, the game's Load Game screen) and plays to the same end with the checksum lines (ct-SEED-load-T.txt). From
the loaded game's first tick on, its lines must equal the continued game's at the same game ms (the CT number aside:
EE-SIM counts it from the process's first tick). It names the first divergent tick per save. --compare-only compares
the files of an earlier run.

--settings plays the test in other games than the oracle's (SETTINGS: map types and sizes, 3-4 computer players,
other difficulties, the capture profiles' later start epochs, the calamity casts, the next engine), each into
build/rust_oracle/NAME-SETTING, and ends with a table of the saves that continue identically per setting. The loaded
game gets the same options as the continued one. Every game's stage slot is deleted when it ends; --clean also deletes
the saves, AI traces and reports once compared (the checksum lines, logs and saveload.txt stay).

--write-expect FILE writes each save's outcome (SETTING SEED T, then END when it continues identically or the ticks it
ran equal); --expect FILE makes the exit code that of a gate: it fails only when a save does worse than its line (fewer
equal ticks, or not END where END was expected) and names saves that did better (tools/saveload_expect.txt: the merge
chain's expectations).
"""
import argparse
import concurrent.futures
import io
import pathlib
import shutil
import subprocess
import sys
import tempfile
import time

ROOT = pathlib.Path(__file__).resolve().parent.parent
OUT = ROOT / "build" / "rust_oracle"
STAGES = ROOT / "build" / "sim" / "stage"   # tools/sim.py's stage slots

# saveload --settings: the games beyond the oracle's (EE-SIM options after the oracle's, which they override). The
# map types are the Random Map Scripts' (the lobby's lines), the sizes and difficulties the lobby's; late and space are
# tools/sim_capture.py's profiles of those names, calamity its calamity game.
SETTINGS = {
    "oracle": [],
    "plains-medium-3ai": ["--map-type", "Plains", "--map-size", "Medium", "--ai", "3"],
    "islands": ["--map-type", "Large Islands"],
    "highlands-large-4ai": ["--map-type", "Highlands", "--map-size", "Large", "--ai", "4"],
    "mediterranean-easy": ["--map-type", "Mediterranean", "--difficulty", "Easy"],
    "medium-difficulty": ["--difficulty", "#1"],   # the middle of the three (gameoptions difficulties)
    "late": ["--cheats", "all", "--ai", "3", "--lobby", "183=#5"],
    "space": ["--cheats", "all", "--ai", "3", "--lobby", "183=#9"],
    "calamity": ["--calamities"],
    "next": ["--engine", "next"],
}


def seeds(text):
    out = []
    for part in text.split(","):
        a, _, b = part.partition("-")
        out += list(range(int(a), int(b or a) + 1))
    return out


def one(name, exe, seed, data, checksums=False, autosave_ms=0, extra=(), suffix="", settings=(), unstage=False,
        game_seconds=2700, out=None):
    """One EE-SIM game -> (seed, exit code, trace size). suffix names a variant's files (e.g. "-load-600"); settings
    are EE-SIM options after the oracle's (SETTINGS); unstage deletes the game's stage slot when it ends. out (default
    OUT/name) is the folder of its files (tools/sim_xplat.py's); game_seconds the cap (the oracle's: 2700)."""
    d = pathlib.Path(out) if out else OUT / name
    d.mkdir(parents=True, exist_ok=True)
    tag = f"{seed}{suffix}"
    trace, report = d / f"trace-{tag}.txt", d / f"report-{tag}.json"
    extra = (["--checksum-trace", str(d / f"ct-{tag}.txt")] if checksums else []) + list(extra)
    if autosave_ms:
        extra += ["--autosave-ms", str(autosave_ms)]
    slot = f"oracle-{name}-{tag}"
    r = subprocess.run([sys.executable, "-I", str(ROOT / "tools" / "sim.py"), "--data", data, "--slot",
                        slot, "--exe", str(exe), "--", "--seed", str(seed), "--difficulty", "Hard",
                        "--game-seconds", str(game_seconds), "--cheats", "none", *settings, "--report", str(report), "--ai-trace",
                        "--trace", str(trace), *extra], cwd=ROOT, capture_output=True, text=True)
    (d / f"log-{tag}.txt").write_text(r.stdout + r.stderr)
    if unstage:
        shutil.rmtree(STAGES / slot, ignore_errors=True)
    return seed, r.returncode, trace.stat().st_size if trace.exists() else -1


def decisions(p):
    return [l.rstrip("\r\n") for l in p.read_text(errors="replace").splitlines() if " EE-AI " in l]


def tick_lines(p):
    """A checksum trace's lines (EESim.cpp ChecksumLine: "CT <n> key=value ...") -> [(ct, {key: value})]."""
    out = []
    for line in p.read_text(errors="replace").splitlines():
        parts = line.split()
        if len(parts) < 2 or parts[0] != "CT":
            continue
        out.append((int(parts[1]), dict(kv.split("=", 1) for kv in parts[2:] if "=" in kv)))
    return out


def first_tick_difference(la, lb):
    """Two checksum traces -> None when equal, else (index, the fields that differ, why). A run that stops earlier
    (a shorter trace whose lines all agree) differs at the first tick it lacks."""
    for i, ((ca, fa), (cb, fb)) in enumerate(zip(la, lb)):
        if ca != cb or fa != fb:
            keys = (["ct"] if ca != cb else []) + [k for k in dict.fromkeys([*fa, *fb]) if fa.get(k) != fb.get(k)]
            return i, keys, "differs"
    if len(la) != len(lb):
        return min(len(la), len(lb)), [], "ends"
    return None


def show_tick(line):
    return f"CT {line[0]} " + " ".join(f"{k}={v}" for k, v in line[1].items()) if line else "(none)"


def compare_ticks(base_dir, name_dir, seed_list, out=sys.stdout):
    """Seed by seed, the first divergent communications tick of two runs' checksum traces -> the failure count."""
    bad = 0
    for seed in seed_list:
        pa, pb = base_dir / f"ct-{seed}.txt", name_dir / f"ct-{seed}.txt"
        if not pa.exists() or not pb.exists():
            print(f"seed {seed}: MISSING {pa if not pa.exists() else pb} (run with --checksums)", file=out)
            bad += 1
            continue
        la, lb = tick_lines(pa), tick_lines(pb)
        if not la:
            print(f"seed {seed}: EMPTY baseline", file=out)
            bad += 1
            continue
        diff = first_tick_difference(la, lb)
        if diff is None:
            last = la[-1][1]
            print(f"seed {seed}: identical ({len(la)} ticks, to PT {last.get('pt')}, game ms {last.get('ms')})",
                  file=out)
            continue
        bad += 1
        i, keys, _ = diff
        a, b = (la[i] if i < len(la) else None), (lb[i] if i < len(lb) else None)
        ct, ms = (a or b)[0], (a or b)[1].get("ms")
        print(f"seed {seed}: FIRST DIVERGENT TICK CT {ct} (game ms {ms}, line {i} of {len(la)}/{len(lb)}): "
              + (", ".join(keys) if keys else "one run ends there"), file=out)
        if i > 0:
            print(f"  last equal {show_tick(la[i - 1])}", file=out)
        print(f"  {base_dir.name:>10} {show_tick(a)}\n  {name_dir.name:>10} {show_tick(b)}", file=out)
    print("ticks:", "PASS" if not bad else f"FAIL ({bad})", file=out)
    return bad


# EE-SIM's line number (it counts from the process's first tick) and the session's user-input count (gU531CF0: reset
# by every load, as in the original; the multiplayer checksum sums it, nothing plays by it). "oos" is compared without
# that count (load_fields).
LOAD_IGNORED = ("ct", "inputs")


def load_fields(fields):
    """A checksum line's fields as the load comparison sees them: oos less the input count it sums
    (EEPhysics::GetOutOfSynchChecksum adds gU531CF0)."""
    out = dict(fields)
    if "oos" in out and "inputs" in out:
        out["oos"] = f"{(int(out['oos'], 16) - int(out['inputs'])) & 0xffffffff:08x}"
    return out


def load_difference(cont, load):
    """A continued game's checksum lines and those of the game loaded from its save -> (status, detail): "ok" when the
    loaded lines equal the continued ones from the loaded game's first tick on (aligned by game ms, LOAD_IGNORED
    aside), "differs" with (index into cont, index into load, the fields), "unaligned" when the continued game has no
    line at the loaded game's first ms, "empty" when the loaded game wrote none, "ends" when one stops first."""
    if not load:
        return "empty", None
    ms0 = load[0][1].get("ms")
    start = next((j for j, (_, f) in enumerate(cont) if f.get("ms") == ms0), None)
    if start is None:
        return "unaligned", ms0
    for i, ((_, fc), (_, fl)) in enumerate(zip(cont[start:], load)):
        fc, fl = load_fields(fc), load_fields(fl)
        keys = [k for k in dict.fromkeys([*fc, *fl]) if k not in LOAD_IGNORED and fc.get(k) != fl.get(k)]
        if keys:
            return "differs", (start, i, keys)
    if len(cont) - start != len(load):
        return "ends", (start, min(len(cont) - start, len(load)))
    return "ok", (start, len(load))


def compare_loads(d, seed_list, at, out=sys.stdout, results=None):
    """Every save of a saveload run against its continued game -> the failure count. results (a dict) gets each save's
    outcome by (seed, t): "END" when it continues identically, else the ticks it ran equal ("-" when missing)."""
    bad = 0
    results = {} if results is None else results
    for seed in seed_list:
        pc = d / f"ct-{seed}.txt"
        cont = tick_lines(pc) if pc.exists() else []
        for t in at:
            pl = d / f"ct-{seed}-load-{t}.txt"
            what = f"seed {seed} save {t} s"
            if not cont or not pl.exists():
                print(f"{what}: MISSING {pc if not cont else pl}", file=out)
                bad += 1
                results[(seed, t)] = "-"
                continue
            load = tick_lines(pl)
            status, detail = load_difference(cont, load)
            results[(seed, t)] = ("END" if status == "ok" else str(detail[1]) if status in ("differs", "ends")
                                  else "0")
            if status == "ok":
                start, n = detail
                print(f"{what}: identical (loaded at game ms {cont[start][1].get('ms')}, {n} ticks to game ms "
                      f"{load[-1][1].get('ms')})", file=out)
                continue
            bad += 1
            if status == "differs":
                start, i, keys = detail
                print(f"{what}: FIRST DIVERGENT TICK game ms {load[i][1].get('ms')} ({i} ticks after the load at "
                      f"game ms {load[0][1].get('ms')}): {', '.join(keys)}", file=out)
                if i > 0:
                    print(f"  last equal {show_tick(load[i - 1])}", file=out)
                print(f"  continued {show_tick(cont[start + i])}\n     loaded {show_tick(load[i])}", file=out)
            elif status == "unaligned":
                print(f"{what}: the loaded game starts at game ms {detail}, which the continued game never reached "
                      f"on a tick", file=out)
            elif status == "ends":
                start, n = detail
                print(f"{what}: equal for {n} ticks, then one game ends (continued {len(cont) - start}, loaded "
                      f"{len(load)})", file=out)
            else:
                print(f"{what}: the loaded game wrote no tick (log-{seed}-load-{t}.txt)", file=out)
    print("saveload:", "PASS" if not bad else f"FAIL ({bad})", file=out)
    return bad


def selftest():
    """The tick comparison on made-up traces: equal, a field change, an early end, a missing file, the parse."""
    line = "CT {} pt={} tick={} ms={} rng=0000abcd oos={} units=10/00000001 ai=00000002 inputs=3\n"
    checks = []
    with tempfile.TemporaryDirectory() as tmp:
        a, b = pathlib.Path(tmp, "a"), pathlib.Path(tmp, "b")
        a.mkdir()
        b.mkdir()
        rows = [line.format(k, 14 * k, 14 * k, 350 * k, "00000000") for k in range(1, 6)]
        for seed in (1, 2, 3, 4):
            (a / f"ct-{seed}.txt").write_text("".join(rows))
        (b / "ct-1.txt").write_text("".join(rows))
        (b / "ct-2.txt").write_text("".join(rows[:3]) + rows[3].replace("oos=00000000", "oos=0000beef") + rows[4])
        (b / "ct-3.txt").write_text("".join(rows[:2]))

        def run(seed):
            out = io.StringIO()
            return compare_ticks(a, b, [seed], out), out.getvalue()

        bad, text = run(1)
        checks.append(("equal", bad == 0 and "identical (5 ticks, to PT 70, game ms 1750)" in text))
        bad, text = run(2)
        checks.append(("field", bad == 1 and "FIRST DIVERGENT TICK CT 4 (game ms 1400, line 3 of 5/5): oos" in text
                       and "last equal CT 3 " in text and "oos=0000beef" in text))
        bad, text = run(3)
        checks.append(("ends", bad == 1
                       and "FIRST DIVERGENT TICK CT 3 (game ms 1050, line 2 of 5/2): one run ends there" in text))
        bad, text = run(4)
        checks.append(("missing", bad == 1 and "MISSING" in text and "ticks: FAIL (1)" in text))
        checks.append(("parse", tick_lines(a / "ct-1.txt")[1] == (2, dict(
            pt="28", tick="28", ms="700", rng="0000abcd", oos="00000000", units="10/00000001", ai="00000002",
            inputs="3"))))
        checks.append(("ct", first_tick_difference([(1, {}), (2, {})], [(1, {}), (3, {})]) == (1, ["ct"], "differs")))
        # load equals continue: the loaded game's lines from the save on, renumbered (ct ignored)
        cont = tick_lines(a / "ct-1.txt")
        load = [(k - 2, f) for k, f in cont[2:]]
        checks.append(("load ok", load_difference(cont, load) == ("ok", (2, 3))))
        changed = [(k, dict(f, rng="00000bad") if k == 2 else f) for k, f in load]
        checks.append(("load differs", load_difference(cont, changed) == ("differs", (2, 1, ["rng"]))))
        checks.append(("load ends", load_difference(cont, load[:2]) == ("ends", (2, 2))))
        checks.append(("load unaligned", load_difference(cont, [(1, dict(ms="1"))]) == ("unaligned", "1")))
        sl = pathlib.Path(tmp, "sl")
        sl.mkdir()
        (sl / "ct-1.txt").write_text("".join(rows))
        (sl / "ct-1-load-1.txt").write_text("".join(rows[2:]).replace("CT 3 ", "CT 1 ", 1))
        (sl / "ct-1-load-2.txt").write_text("".join(rows[1:]).replace("inputs=3", "inputs=4", 1))
        out = io.StringIO()
        bad = compare_loads(sl, [1], [1, 2, 3], out)
        text = out.getvalue()
        checks.append(("saveload", bad == 2 and "seed 1 save 1 s: identical (loaded at game ms 1050, 3 ticks" in text
                       and "seed 1 save 2 s: FIRST DIVERGENT TICK game ms 700 (0 ticks after" in text
                       and "inputs" in text and "seed 1 save 3 s: MISSING" in text))
        # the gate's expectation file: worse fails, equal and better pass
        exp = pathlib.Path(tmp, "expect.txt")
        exp.write_text("# a comment\nx 1 1 END\nx 1 2 10\nx 1 3 5\n")
        out = io.StringIO()
        bad = expect_check(exp, {"x": {(1, 1): "END", (1, 2): "12", (1, 3): "4"}}, out)
        text = out.getvalue()
        checks.append(("expect", bad == 1 and "x seed 1 3 s: 5 -> 4 WORSE" in text and "10 -> 12 (better" in text))
        out = io.StringIO()
        checks.append(("expect end", expect_check(exp, {"x": {(1, 1): "40"}}, out) == 1))
    for what, ok in checks:
        print(f"selftest {what}: {'ok' if ok else 'FAILED'}")
    return 0 if all(ok for _, ok in checks) else 1


def saveload(a):
    """saveload: per setting, the continued games with their saves, then a loaded game per save, then the comparison;
    every game's stage slot is deleted when it ends. -> the exit code (1 when any save differs)."""
    at = [int(x) for x in a.at.split(",") if x]
    names = list(SETTINGS) if a.settings == "all" else [x for x in a.settings.split(",") if x]
    for n in names:
        if n not in SETTINGS:
            sys.exit(f"saveload: no setting {n} ({', '.join(SETTINGS)})")
    dirs = {n: a.name if names == ["oracle"] else f"{a.name}-{n}" for n in names}
    seed_list = seeds(a.seeds)
    started = time.monotonic()
    if not a.compare_only:
        def cont(job):
            n, seed = job
            d = OUT / dirs[n]
            return n, *one(dirs[n], a.exe, seed, a.data, True, settings=SETTINGS[n], unstage=True,
                           extra=[x for t in at for x in ("--save-at", f"{t * 1000}={d / f'save-{seed}-{t}.ees'}")])

        def load(job):
            n, seed, t = job
            save = OUT / dirs[n] / f"save-{seed}-{t}.ees"
            if not save.exists():
                return n, seed, t, -1, -1
            # the same options as the continued game: those the load does not replace (the cheats' environment,
            # --calamities' casts, the engines' scripts) must be the same
            _, code, size = one(dirs[n], a.exe, seed, a.data, True, extra=["--load-save", str(save)],
                                suffix=f"-load-{t}", settings=SETTINGS[n], unstage=True)
            return n, seed, t, code, size

        for n in names:
            (OUT / dirs[n]).mkdir(parents=True, exist_ok=True)
            for t in at:
                for seed in seed_list:
                    (OUT / dirs[n] / f"save-{seed}-{t}.ees").unlink(missing_ok=True)
        with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
            for n, seed, code, size in ex.map(cont, [(n, s) for n in names for s in seed_list]):
                print(f"{dirs[n]} seed {seed} (continued, saves at {a.at} s): exit {code}, trace {size} bytes",
                      flush=True)
            for n, seed, t, code, size in ex.map(load, [(n, s, t) for n in names for s in seed_list for t in at]):
                print(f"{dirs[n]} seed {seed} loaded at {t} s: exit {code}, trace {size} bytes", flush=True)
    results, outcomes = {}, {}
    for n in names:
        if len(names) > 1:
            print(f"== {n}: {' '.join(SETTINGS[n]) or '(the oracle game)'}")
        out = io.StringIO()
        outcomes[n] = {}
        results[n] = compare_loads(OUT / dirs[n], seed_list, at, out, outcomes[n])
        print(out.getvalue(), end="")
        (OUT / dirs[n] / "saveload.txt").write_text(out.getvalue())
        if a.clean:
            for pattern in ("save-*.ees", "trace-*.txt", "report-*.json"):
                for f in (OUT / dirs[n]).glob(pattern):
                    f.unlink()
    if len(names) > 1:
        print("== matrix (saves that continue identically):")
        for n in names:
            print(f"  {n:<22} {len(seed_list) * len(at) - results[n]}/{len(seed_list) * len(at)}")
    if not a.compare_only:
        print(f"saveload: {time.monotonic() - started:.0f} s wall")
    if a.write_expect:
        pathlib.Path(a.write_expect).write_text("".join(
            f"{n} {seed} {t} {outcomes[n][(seed, t)]}\n" for n in names for seed in seed_list for t in at), newline="\n")
    if a.expect:
        return 1 if expect_check(pathlib.Path(a.expect), outcomes) else 0
    return 1 if any(results.values()) else 0


def expect_check(path, outcomes, out=sys.stdout):
    """A saveload run's outcomes against an expectation file (SETTING SEED T TICKS|END per line, # comments): a save
    that ran fewer equal ticks than expected, or that was expected to END and did not, fails. -> the failure count."""
    bad = 0
    for line in path.read_text().splitlines():
        parts = line.split("#", 1)[0].split()
        if len(parts) != 4:
            continue
        n, seed, t, want = parts[0], int(parts[1]), int(parts[2]), parts[3]
        got = outcomes.get(n, {}).get((seed, t))
        if got is None:
            continue   # not in this run
        # "-": no save at that time (the game ended before it); a line that expects "-" accepts it
        worse = (got == "-" and want != "-") or (got not in ("END", "-") and want != "-"
                                                 and (want == "END" or int(got) < int(want)))
        better = got != want and not worse
        if worse or better:
            print(f"expect {n} seed {seed} {t} s: {want} -> {got}" + (" WORSE" if worse else " (better: update the file)"),
                  file=out)
        bad += worse
    print("saveload expect:", "PASS" if not bad else f"FAIL ({bad})", file=out)
    return bad


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    r = sub.add_parser("run")
    r.add_argument("name")
    r.add_argument("--exe", default=str(ROOT / "build" / "game" / ("EE-SIM.exe" if sys.platform == "win32" else "ee-sim")))
    r.add_argument("--seeds", default="2-7")
    r.add_argument("--jobs", type=int, default=3)
    r.add_argument("--data", default="open")
    r.add_argument("--checksums", action="store_true", help="also the per-CT checksum lines (ct-SEED.txt)")
    r.add_argument("--autosave-ms", type=int, default=0, help="the game's autosave period (default 0: none)")
    for cmd in ("compare", "ticks"):
        c = sub.add_parser(cmd)
        c.add_argument("base")
        c.add_argument("name")
        c.add_argument("--root", help="the checkout holding BASE (default: this one)")
        c.add_argument("--seeds", default="2-7")
    s = sub.add_parser("saveload")
    s.add_argument("name")
    s.add_argument("--exe", default=str(ROOT / "build" / "game" / ("EE-SIM.exe" if sys.platform == "win32" else "ee-sim")))
    s.add_argument("--seeds", default="2-7")
    s.add_argument("--at", default="600,1350,2100", help="the save times in game seconds (comma list)")
    s.add_argument("--jobs", type=int, default=3)
    s.add_argument("--data", default="open")
    s.add_argument("--compare-only", action="store_true", help="compare the files of an earlier run")
    s.add_argument("--settings", default="oracle",
                   help=f"comma list of {', '.join(SETTINGS)} or all; each but a lone oracle goes to NAME-SETTING")
    s.add_argument("--expect", help="a file of SETTING SEED T TICKS|END lines: pass when no save does worse (the gate)")
    s.add_argument("--write-expect", help="write this run's outcomes to that file")
    s.add_argument("--clean", action="store_true",
                   help="after the comparison delete the saves, AI traces and reports (the checksum lines stay)")
    sub.add_parser("selftest")
    a = ap.parse_args()
    if a.cmd == "selftest":
        return selftest()
    if a.cmd == "saveload":
        return saveload(a)
    if a.cmd == "run":
        bad = 0
        with concurrent.futures.ThreadPoolExecutor(a.jobs) as ex:
            for seed, code, size in ex.map(lambda s: one(a.name, a.exe, s, a.data, a.checksums, a.autosave_ms),
                                           seeds(a.seeds)):
                print(f"{a.name} seed {seed}: exit {code}, trace {size} bytes", flush=True)
                bad += code != 0 or size <= 0
        return 1 if bad else 0
    base_dir = (pathlib.Path(a.root) / "build" / "rust_oracle" if a.root else OUT) / a.base
    if a.cmd == "ticks":
        return 1 if compare_ticks(base_dir, OUT / a.name, seeds(a.seeds)) else 0
    bad = 0
    for seed in seeds(a.seeds):
        la, lb = decisions(base_dir / f"trace-{seed}.txt"), decisions(OUT / a.name / f"trace-{seed}.txt")
        if not la:
            print(f"seed {seed}: EMPTY baseline")
            bad += 1
        elif la == lb:
            print(f"seed {seed}: identical ({len(la)} lines)")
        else:
            bad += 1
            i = next((i for i, (x, y) in enumerate(zip(la, lb)) if x != y), min(len(la), len(lb)))
            print(f"seed {seed}: DIFFERS at line {i} of {len(la)}/{len(lb)}\n  {la[i] if i < len(la) else ''}\n"
                  f"  {lb[i] if i < len(lb) else ''}")
    print("oracle:", "PASS" if not bad else f"FAIL ({bad})")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
