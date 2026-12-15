"""The unsafe census and ratchet: counts each unsafe form per crate (comments and strings not excluded; a trend
measure, not an audit).

    python -I tools/port/unsafe_census.py                 # the table
    python -I tools/port/unsafe_census.py --json OUT      # also write the counts
    python -I tools/port/unsafe_census.py --ratchet BASE  # fail if any crate's count of any form went up vs BASE
                                                          # (a JSON from --json, or a git revision)
    python -I tools/port/unsafe_census.py --world-sites [CRATE]   # list the global World access sites
    python -I tools/port/unsafe_census.py --shared-sites [CRATE]  # list direct session-owner lookups separately
    python -I tools/port/unsafe_census.py --selftest      # the tool's own checks (no repository read)

Forms: `unsafe {` blocks, `unsafe fn`, `unsafe impl`, `extern "C" fn` definitions, `#[no_mangle]`, `extern "C" {`
import blocks, `static mut`, `#[repr(C)]`, and the total of the word `unsafe`. Test files (`*_tests.rs`,
`tests/`) are counted apart (`test_unsafe`).

"Crust" forms (C written in Rust; the goal is idiomatic Rust, not only fewer `unsafe`): fns with 3+ plain integer
parameters, fns dispatching on an integer op/call/kind code, fns with raw pointer parameters, `ee_`-named fns,
casts to raw pointers, and C types (`c_void`, `c_long`, ...). The ratchet covers them too.

"World" forms (docs/progress/world-threading-plan.md: the World stops being a global and is passed down as
`&World` / `&mut World`), counted outside test files and outside `#[cfg(test)]` items:
- `world_hook`: direct calls of the global World hooks: `with_world(`, `try_with_world(`, `with_world_mut(`, `with_world_at(`,
  `with_world_mut_at(` (ee_sim world/game_hooks.rs, ee_game sim_world.rs), `ai_world(`, `ai_world_mut(` (ee_sim
  ai/mod.rs), and the global game owner calls `cell().inspect(` and `cell().update(`.
- `world_token`: unscoped global reads including the game owner’s `cell().publication()`, `WorldRead::begin(`, ee_sim's `read_token()` and
  `WorldView::global(` (the legacy `gWorld` record);
- `world_wrapped`: call sites of the crate's thin wrappers over those (a free fn of at most 6 body lines, no
  `self`, that makes a hook or token call, and whose name no other fn of the crate defines), e.g. `with_unit_mut`,
  `with_units`, `cp_world`, ee_game's `records::world_read`. Method calls (`.name(`) are not counted. A wrapper's
  own hook call is a `world_hook` site; its callers are `world_wrapped` sites. A fn that wraps a wrapper is not
  followed (one level).
Shared session access is tracked separately as shared_direct and shared_wrapped.
Both are ratcheted per crate. Like World wrappers, the latter counts callers of
unambiguous thin free functions. This source scan cannot resolve reexports,
macro expansions or arbitrary chains of calls.
The three World counts are separate ratchet keys; `world_total` is their sum. A ratchet base JSON written before these keys
existed has no baseline for them and they are not compared.
"""
import argparse
import collections
import json
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
FORMS = {
    "unsafe_blocks": re.compile(r"\bunsafe\s*\{"),
    "unsafe_fn": re.compile(r"\bunsafe\s+(?:extern\s+\"C\"\s+)?fn\b"),
    "unsafe_impl": re.compile(r"\bunsafe\s+impl\b"),
    "extern_c_fn": re.compile(r"\bextern\s+\"C\"\s+fn\s+\w+\s*\("),
    "no_mangle": re.compile(r"#\[(?:unsafe\()?no_mangle\)?\]"),
    "extern_c_blocks": re.compile(r"\bextern\s+\"C\"\s*\{"),
    "static_mut": re.compile(r"\bstatic\s+mut\b"),
    "repr_c": re.compile(r"#\[repr\(\s*C\b"),
    "unsafe_total": re.compile(r"\bunsafe\b"),
}
FORM_HINTS = {
    "unsafe_blocks": "unsafe",
    "unsafe_fn": "unsafe",
    "unsafe_impl": "unsafe",
    "extern_c_fn": "extern",
    "no_mangle": "no_mangle",
    "extern_c_blocks": "extern",
    "static_mut": "static",
    "repr_c": "repr",
    "unsafe_total": "unsafe",
}

# "Crust" (C written in Rust): forms idiomatic Rust doesn't need. Counted on fn signatures (rough: a parameter
# list with nested parentheses is cut short) and on the text.
SIG = re.compile(r"\bfn\s+(\w+)\s*(?:<[^>{]*>)?\s*\(([^)]*)\)", re.S)
UNTYPED = re.compile(r":\s*(?:isize|usize|i64|u64|i32|u32|c_long|c_ulong|c_int|c_uint)\b")
OP_PARAM = re.compile(r"\b(?:op|call|kind|which|code)\s*:\s*(?:i32|u32|c_int|c_uint|isize|usize|i64|u64|c_long|c_ulong)\b")
CRUST = {
    # fns taking 3 or more plain integer parameters (values carried through generic slots)
    "crust_untyped_fns": lambda t: sum(1 for m in SIG.finditer(t) if len(UNTYPED.findall(m.group(2))) >= 3),
    # fns dispatching on an integer op/call/kind code
    "crust_int_dispatch": lambda t: sum(1 for m in SIG.finditer(t) if OP_PARAM.search(m.group(2))),
    # fns with raw pointer parameters
    "crust_raw_ptr_fns": lambda t: sum(1 for m in SIG.finditer(t) if re.search(r"\*(?:mut|const)\s", m.group(2))),
    # C-named fns (`ee_<crate>_...`)
    "crust_c_named_fns": lambda t: sum(1 for m in SIG.finditer(t) if m.group(1).startswith("ee_")),
    # casts to raw pointers, and C integer/void types
    "crust_ptr_casts": lambda t: len(re.findall(r"\bas\s+\*(?:mut|const)\b", t)),
    "crust_c_types": lambda t: len(re.findall(r"\bc_(?:void|char|int|uint|long|ulong|short|ushort|float|double)\b", t)),
}

# Global World access (see the module doc).
HOOK_NAMES = ("with_world", "try_with_world", "with_world_mut", "with_world_at", "with_world_mut_at",
              "ai_world", "ai_world_mut")
WORLD_HOOK = re.compile(
    r"\bcell\s*\(\s*\)\s*\.\s*(?:inspect|update)\s*\(|"
    r"(?<![.\w])(?<!fn )(?:" + "|".join(HOOK_NAMES) + r")\s*(?:::<[^>()]*>)?\(")
WORLD_TOKEN = re.compile(
    r"\bcell\s*\(\s*\)\s*\.\s*publication\s*\(|\bWorldRead::begin\s*\(|(?<![.\w])(?<!fn )read_token\s*\(\s*\)|\bWorldView::global\s*\(")
WORLD = ("world_hook", "world_token", "world_wrapped", "world_total")
FN_DEF = re.compile(r"\bfn\s+(\w+)\s*(?:<[^{;]*?>)?\s*\(([^{;]*?)\{", re.S)
CFG_TEST_ITEM = re.compile(
    r"#\[cfg\(test\)\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?(?:unsafe\s+)?(?:mod|fn|impl)\b[^;{]*\{")
WRAPPER_MAX_LINES = 6
BACKSLASH = chr(92)


def is_test(p: pathlib.PurePath) -> bool:
    return p.name.endswith("_tests.rs") or "tests" in p.parts or p.name == "tests.rs"


def block_end(t: str, i: int) -> int:
    """The index after the brace block that opens at `t[i] == '{'` (comments, strings and char literals skipped;
    raw strings are not, which a census tolerates)."""
    depth, n = 0, len(t)
    while i < n:
        c = t[i]
        if c == "/" and t.startswith("//", i):
            j = t.find("\n", i)
            i = n if j < 0 else j
            continue
        if c == "/" and t.startswith("/*", i):
            j = t.find("*/", i)
            i = n if j < 0 else j + 2
            continue
        if c == '"':
            i += 1
            while i < n and t[i] != '"':
                i += 2 if t[i] == BACKSLASH else 1
            i += 1
            continue
        if c == "'" and i + 2 < n and (t[i + 2] == "'" or (t[i + 1] == BACKSLASH and "'" in t[i + 2:i + 8])):
            i = t.index("'", i + 2) + 1
            continue
        if c == "{":
            depth += 1
        elif c == "}":
            depth -= 1
            if depth == 0:
                return i + 1
        i += 1
    return n


def strip_cfg_test(t: str) -> str:
    """`t` without its `#[cfg(test)]` modules, fns and impls (blanked, newlines kept so line numbers hold)."""
    out, pos = [], 0
    for m in CFG_TEST_ITEM.finditer(t):
        if m.start() < pos:
            continue
        end = block_end(t, m.end() - 1)
        out.append(t[pos:m.start()])
        out.append("\n" * t.count("\n", m.start(), end))
        pos = end
    out.append(t[pos:])
    return "".join(out)


def world_wrappers(texts, *, shared=False) -> set:
    """The crate's thin wrapper names over the global World (see the module doc). texts: the crate's non-test
    texts, already without `#[cfg(test)]` items."""
    defs = collections.defaultdict(list)
    for t in texts:
        hinted = SHARED_MARKER in t if shared else has_hook(t) or has_token(t)
        for m in FN_DEF.finditer(t):
            thin = False
            if not hinted:
                defs[m.group(1)].append(thin)
                continue
            # a thin body ends within its first lines: only a fn with a hook or token call there is measured
            end = m.end()
            for _ in range(WRAPPER_MAX_LINES + 1):
                end = t.find("\n", end + 1)
                if end < 0:
                    end = len(t)
                    break
            window = t[m.end():end]
            if not re.search(r"\bself\b", m.group(2)) and (SHARED_MARKER in window if shared else WORLD_HOOK.search(window) or WORLD_TOKEN.search(window)):
                body = t[m.end():block_end(t, m.end() - 1)]
                thin = body.count("\n") <= WRAPPER_MAX_LINES and (SHARED_MARKER in body if shared else bool(WORLD_HOOK.search(body) or WORLD_TOKEN.search(body)))
            defs[m.group(1)].append(thin)
    return {k for k, v in defs.items() if all(v) and k not in HOOK_NAMES and k != "read_token"}


def wrapper_rx(names):
    if not names:
        return None
    return re.compile(r"(?<![.\w])(?<!fn )(?:" + "|".join(sorted(names)) + r")\s*(?:::<[^>()]*>)?\(")


def has_hook(t: str) -> bool:
    """A cheap prefilter for WORLD_HOOK (the regex is slow over the whole tree)."""
    return "with_world" in t or "ai_world" in t or "cell" in t


def has_token(t: str) -> bool:
    """A cheap prefilter for WORLD_TOKEN."""
    return "publication" in t or "WorldRead::begin" in t or "read_token" in t or "WorldView::global" in t or "world_read" in t


def world_counts(texts) -> dict:
    texts = list(texts)
    rx = wrapper_rx(world_wrappers(texts))
    hook = sum(len(WORLD_HOOK.findall(t)) for t in texts if has_hook(t))
    token = sum(len(WORLD_TOKEN.findall(t)) for t in texts if has_token(t))
    wrapped = sum(len(rx.findall(t)) for t in texts) if rx else 0
    return {"world_hook": hook, "world_token": token, "world_wrapped": wrapped, "world_total": hook + token + wrapped}


def census_of(files) -> dict:
    """files: iterable of (crate, path_str, text)."""
    out = {}
    world_texts = collections.defaultdict(list)
    session_texts = collections.defaultdict(list)
    for crate, path, text in files:
        c = out.setdefault(crate, {k: 0 for k in FORMS} | {k: 0 for k in CRUST} | {"test_unsafe": 0})
        if is_test(pathlib.PurePath(path)):
            c["test_unsafe"] += len(FORMS["unsafe_total"].findall(text))
            continue
        for k, rx in FORMS.items():
            if FORM_HINTS.get(k, "") in text:  # a substring every match holds: skips the slow regex
                c[k] += len(rx.findall(text))
        for k, f in CRUST.items():
            c[k] += f(text)
        production = strip_cfg_test(text)
        world_texts[crate].append(production)
        session_texts[crate].append(mark_shared(path, production))
    for crate, c in out.items():
        c.update(world_counts(world_texts.get(crate, [])))
        texts = session_texts[crate]
        c['shared_direct'] = sum(t.count(SHARED_MARKER) for t in texts)
        rx = wrapper_rx(world_wrappers(texts, shared=True))
        c['shared_wrapped'] = sum(len(rx.findall(t)) for t in texts) if rx else 0
    return out


def worktree_files():
    for p in sorted((ROOT / "crates").glob("*/**/*.rs")):
        rel = p.relative_to(ROOT / "crates")
        yield rel.parts[0], str(rel), p.read_text(encoding="utf-8", errors="replace")


def revision_files(rev: str):
    names = [n for n in subprocess.run(["git", "-C", str(ROOT), "ls-tree", "-r", "--name-only", rev, "crates"],
                                       capture_output=True, text=True, check=True).stdout.split()
             if n.endswith(".rs")]
    # one `git cat-file --batch` for all blobs (a `git show` per file took minutes on Windows)
    req = "".join(f"{rev}:{n}\n" for n in names).encode()
    data = subprocess.run(["git", "-C", str(ROOT), "cat-file", "--batch"], input=req, capture_output=True,
                          check=True).stdout
    pos = 0
    for n in names:
        nl = data.index(b"\n", pos)
        header = data[pos:nl].split()
        pos = nl + 1
        if len(header) < 3 or header[1] != b"blob":
            continue
        size = int(header[2])
        text = data[pos:pos + size]
        pos += size + 1
        parts = pathlib.PurePosixPath(n).parts
        yield parts[1], "/".join(parts[1:]), text.decode("utf-8", errors="replace")


SHARED_MARKER = "__session_lookup__("


def mark_shared(path, text):
    """Normalize direct session lookups while preserving line numbers for listings."""
    if "shared" not in text and "game_hooks" not in text and "sim_world" not in text:
        return text
    code = re.sub(r"//[^\n]*", "", text)
    modules = {"game_hooks", "sim_world"}
    names = {"shared"} if pathlib.PurePath(path).name in ("game_hooks.rs", "sim_world.rs") else set()
    for imports in re.findall(r"\buse\s+([^;]+);", code):
        for module, alias in re.findall(r"\b(game_hooks|sim_world)\s+as\s+(\w+)", imports):
            modules.add(alias)
        for match in re.finditer(r"\b(?:game_hooks|sim_world)::(?:\{([^{}]*)\}|(shared\b(?:\s+as\s+\w+)?))", imports):
            for item in (match[1] or match[2]).split(","):
                entry = re.fullmatch(r"\s*shared(?:\s+as\s+(\w+))?\s*", item)
                if entry:
                    names.add(entry[1] or "shared")
    calls = [r"\b(?:" + "|".join(sorted(modules)) + r")::shared"]
    if names:
        calls.append(r"(?<![.\w:])(?<!fn )(?:" + "|".join(sorted(names)) + ")")
    return re.sub("(?:" + "|".join(calls) + r")[ \t]*\(", SHARED_MARKER, code)


def shared_sites(files, only=None):
    """List direct global access to the session owner, bypassing the arena lock."""
    for crate, path, text in files:
        if (only and crate != only) or is_test(pathlib.PurePath(path)):
            continue
        source = strip_cfg_test(text)
        marked = mark_shared(path, source)
        if SHARED_MARKER not in marked:
            continue
        for number, (original, line) in enumerate(zip(source.splitlines(), marked.splitlines()), 1):
            for _ in range(line.count(SHARED_MARKER)):
                yield crate, path, number, "shared", original.strip()


def world_sites(files, only=None):
    """(crate, path, line, kind, text) of every global World access site."""
    by_crate = collections.defaultdict(list)
    for crate, path, text in files:
        if is_test(pathlib.PurePath(path)) or (only and crate != only):
            continue
        by_crate[crate].append((path, strip_cfg_test(text)))
    for crate, items in sorted(by_crate.items()):
        rx = wrapper_rx(world_wrappers(t for _, t in items))
        for path, t in items:
            for kind, r in (("hook", WORLD_HOOK), ("token", WORLD_TOKEN), ("wrapped", rx)):
                if r is None:
                    continue
                for m in r.finditer(t):
                    line = t.count("\n", 0, m.start()) + 1
                    yield crate, path, line, kind, re.sub(r"\s*(?:::<.*)?\($", "", m.group(0))


def table(c: dict) -> str:
    out = []
    for title, cols in (("unsafe", list(FORMS) + ["test_unsafe"]), ("crust", list(CRUST)), ("world", list(WORLD)),
                        ("shared", ["shared_direct", "shared_wrapped"])):
        w = max(len(k) for k in c) if c else 5
        short = [k.removeprefix("crust_") for k in cols]
        lines = [f"[{title}]", f"{'crate':<{w}} " + " ".join(f"{k:>15}" for k in short)]
        tot = {k: 0 for k in cols}
        key = {"world": "world_total", "shared": "shared_direct"}.get(title, "unsafe_total")
        for crate in sorted(c, key=lambda k: -c[k].get(key, 0)):
            if title in ("world", "shared") and not any(c[crate].get(k) for k in cols):
                continue
            lines.append(f"{crate:<{w}} " + " ".join(f"{c[crate].get(k, 0):>15}" for k in cols))
            for k in cols:
                tot[k] += c[crate].get(k, 0)
        lines.append(f"{'TOTAL':<{w}} " + " ".join(f"{tot[k]:>15}" for k in cols))
        out.append("\n".join(lines))
    return "\n\n".join(out)


def selftest() -> int:
    hooks = (
        "fn a() { ee_sim::world::game_hooks::with_world(|w| w.x()); }\n"
        "fn b() { with_world_mut(|w| w.y()); ai_world(|w| 1); }\n"
        "pub fn with_world<R>(f: impl FnOnce(&World) -> R) -> R { todo!() }\n"   # a definition: not a site
        "fn c(v: &V) { v.with_world(|w| 0); }\n"                                   # a method: not a site
        "fn d() { let t = WorldRead::begin(); let _ = WorldView::global(&t); }\n"
        "fn with_units<R>(f: impl FnOnce(&Units) -> R) -> R {\n    with_world(|w| f(w.units()))\n}\n"
        "fn e() { with_units(|u| 1); crate::rec::with_units(|u| 2); x.with_units(|u| 3); }\n"
        "fn new() -> Self { with_world(|w| 0); Self }\n"
        "impl S { fn new() -> Self { Self } }\n"                                   # `new` defined twice: not a wrapper
        "fn f() { new(); }\n"
        "#[cfg(test)]\nmod tests {\n    fn g() { with_world(|w| \"}\"); with_units(|u| 0); }\n}\n"
        "fn h() { with_world(|w| '{'); }\n"
    )
    stripped = strip_cfg_test(hooks)
    checks = [
        (world_counts(["cell().inspect(c, f); cell().update(c, f); owner.inspect(c, f)"])["world_hook"] == 2,
         "count global cell calls but exclude explicitly supplied owners"),
        (world_counts(["try_with_world(|w| w.x())"])["world_hook"] == 1, "optional probes count as hooks"),
        (stripped.count("\n") == hooks.count("\n"), "strip keeps the line count"),
        ("fn g()" not in stripped and "fn h()" in stripped, "strip removes only the cfg(test) module"),
        # every thin fn over a hook is a wrapper (`a`, `b`, `d`, `h` too); `new` is not, as it is defined twice
        (world_wrappers([stripped]) == {"a", "b", "d", "h", "with_units"}, f"wrappers {world_wrappers([stripped])}"),
    ]
    got = world_counts([stripped])
    checks.append((world_counts(["cell().publication(); owner.publication()"])["world_token"] == 1,
                   "count implicit game publication only"))
    want = {"world_hook": 6, "world_token": 2, "world_wrapped": 2, "world_total": 10}
    checks.append((got == want, f"counts {got} != {want}"))
    sites = list(world_sites([("ee_x", "src/a.rs", hooks)]))
    checks.append((len(sites) == 10 and sites[0][2] == 1, f"sites {sites}"))
    shared = (
        "use crate::world::game_hooks::shared;\n"
        "fn read() { shared(); access.shared(); sim_world::shared(); } // shared()\n"
        "#[cfg(test)]\nfn probe() { shared(); }\n"
    )
    seen = list(shared_sites([("ee_sim", "src/a.rs", shared),
                              ("ee_game", "src/sim_world.rs", "fn shared() {}\nfn f() { shared(); }"),
                              ("ee_game", "src/tests.rs", shared),
                              ("ee_game", "src/other.rs", "fn f() { shared(); }")]))
    checks.append(([(r[0], r[2]) for r in seen] == [("ee_sim", 2), ("ee_sim", 2), ("ee_game", 2)],
                   f"session lookups {seen}"))
    grouped = ("use crate::world::{game_hooks::shared, other};\n"
               "use crate::sim_world::{self, shared as session};\n"
               "use crate::world::game_hooks as hooks;\n"
               "fn assets() { shared() }\nfn read() { assets(); session(); hooks::shared(); owner.shared(); }")
    counts = census_of([("ee_sim", "src/a.rs", grouped)])["ee_sim"]
    checks.append((counts["shared_direct"] == 3 and counts["shared_wrapped"] == 1,
                   f"grouped imports and aliases {counts}"))
    bad = [msg for ok, msg in checks if not ok]
    for msg in bad:
        print("SELFTEST FAIL:", msg)
    print("selftest: " + ("FAIL" if bad else "PASS"))
    return 1 if bad else 0


def main():
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--json", help="write the counts here")
    ap.add_argument("--ratchet", help="a JSON from --json or a git revision: fail if any count went up")
    listing = ap.add_mutually_exclusive_group()
    listing.add_argument("--shared-sites", nargs="?", const="", metavar="CRATE",
                         help="list direct session owner lookups separately from arena and token sites")
    listing.add_argument("--world-sites", nargs="?", const="", metavar="CRATE",
                    help="list the global World access sites (of one crate, or all) and exit")
    ap.add_argument("--selftest", action="store_true", help="run the tool's own checks and exit")
    a = ap.parse_args()
    if a.selftest:
        return selftest()
    if a.world_sites is not None or a.shared_sites is not None:
        sites = shared_sites if a.shared_sites is not None else world_sites
        for crate, path, line, kind, text in sites(worktree_files(), a.shared_sites or a.world_sites or None):
            print(f"crates/{pathlib.PurePath(path).as_posix()}:{line}: {kind} {text}")
        return 0
    now = census_of(worktree_files())
    print(table(now))
    if a.json:
        pathlib.Path(a.json).write_text(json.dumps(now, indent=1, sort_keys=True), encoding="utf-8")
    if a.ratchet:
        p = pathlib.Path(a.ratchet)
        base = json.loads(p.read_text(encoding="utf-8")) if p.is_file() else census_of(revision_files(a.ratchet))
        # Keep the simulation resource lookup at zero even when checking
        # against a pre-migration branch or a snapshot without shared counts.
        base.setdefault("ee_sim", {}).update(shared_direct=0, shared_wrapped=0)
        # a base without a key (written before the key existed) has no baseline for it
        worse = [(cr, k, base.get(cr, {}).get(k, 0), v) for cr, cs in now.items() for k, v in cs.items()
                 if k != "test_unsafe" and (cr not in base or k in base[cr]) and v > base.get(cr, {}).get(k, 0)]
        for cr, k, b, v in worse:
            print(f"RATCHET: {cr} {k} {b} -> {v}")
        print("unsafe ratchet: " + ("FAIL" if worse else "PASS"))
        return 1 if worse else 0
    return 0


if __name__ == "__main__":
    sys.exit(main())
