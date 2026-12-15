"""Searches for the bug patterns of the fast end of the port and the first unsafe burndown (Gemini, 2026-12-01..05;
docs/PORTING.md "Lessons that cost the most"). Each subcommand lists candidates, file:line and why; every hit needs a
person's verdict (safe, with one line of why, or a fix). Heuristic text searches over crates/ (comments and strings
blanked first), not a type checker: a clean run is not a proof.

    python -I tools/port/gemini_sweep.py handles      # handle-table values dereferenced as pointers
    python -I tools/port/gemini_sweep.py hoist        # an op's argument read (cast, looked up) before its `match`
    python -I tools/port/gemini_sweep.py release      # a free fn and the type's Drop that both release a member
    python -I tools/port/gemini_sweep.py ops [--base REV]   # op variants sent but no longer matched
    python -I tools/port/gemini_sweep.py tls          # handle/object tables made thread_local (another thread
                                                      # looks the object up and finds nothing)
    python -I tools/port/gemini_sweep.py all

Options: --crates a,b (default: all), --tests (also *_tests.rs / tests/).

handles: the element types of the handle tables (ee_ui `HandleTable<T>`, ee_won_core `impl Handled for T`, ee_game's
screens tables, ee_won_net SharedTable) are the handle types; their `*mut T` / `*const T` values are table slot
numbers ((slot << 8) | tag, or 1-based), never addresses. Flagged: a deref (`(*x)`, `&*x`, `&mut *x`, `x.as_ref()`,
`x.as_mut()`, `ptr::read(x)`, `*x.`) of a name declared with such a type (a parameter, a `let`, a struct field: any
`.field` of that name in the crate) or of a cast to it (`as *mut T` / `.cast::<T>()` on the same line).

hoist: a fn with a parameter-less `match op {` (op, call, which, kind, c) whose statements before the match pass
another parameter to a call or cast it (`a as *mut`, `self.x_rust(a)`, `lookup(a)`): if only some ops carry that
kind of argument, every other op reads garbage (eegame.rs `xfer_rust(a)`, 507411e88).

release: for each `impl Drop for T`, the members its drop releases (a call that takes `self.m`, or `self.m.take()`);
any other fn in the file that releases the same member of the same type is listed (a double release when both run,
inputobj 3e9b565d5).

ops: for every `enum *Op*` / `*Call*`, its variants used outside a match arm pattern (a call site sends them) that
no match arm in crates/ names; with --base REV, also the variants some arm named at REV and none names now.

tls: `thread_local!` statics holding a table (Vec/Map of objects, Rc, RefCell<Vec>): a table read by another thread
(the lobby's threads, the game thread) is empty there (fix-won-lan 9ca235df0).
"""
import argparse
import collections
import pathlib
import re
import subprocess
import sys

ROOT = pathlib.Path(__file__).resolve().parents[2]
# the last rust tip a full check passed on before the fast end of the port (the hoist and ops sweeps compare with it)
BASE = "d1e58522c"
CRATES = ROOT / "crates"


def is_test(p):
    return p.name.endswith("_tests.rs") or "tests" in p.parts or p.name in ("tests.rs", "golden.rs") \
        or p.name.endswith("_golden.rs")


def blank(text):
    """Comments, strings and char literals replaced by spaces (newlines kept): line numbers and braces stay true."""
    out, i, n = [], 0, len(text)
    while i < n:
        c = text[i]
        if text.startswith("//", i):
            j = text.find("\n", i)
            j = n if j < 0 else j
            out.append(" " * (j - i))
            i = j
        elif text.startswith("/*", i):
            depth, j = 1, i + 2
            while j < n and depth:
                if text.startswith("/*", j):
                    depth, j = depth + 1, j + 2
                elif text.startswith("*/", j):
                    depth, j = depth - 1, j + 2
                else:
                    j += 1
            out.append(re.sub(r"[^\n]", " ", text[i:j]))
            i = j
        elif c == "r" and re.match(r'r#*"', text[i:i + 10]) and (i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")):
            m = re.match(r'r(#*)"', text[i:])
            end = text.find('"' + m.group(1), i + len(m.group(0)))
            j = n if end < 0 else end + 1 + len(m.group(1))
            out.append('""' + re.sub(r"[^\n]", " ", text[i + 2:j]))
            i = j
        elif c == '"':
            j = i + 1
            while j < n and text[j] != '"':
                j += 2 if text[j] == "\\" else 1
            j += 1
            out.append('"' + re.sub(r"[^\n]", " ", text[i + 1:j - 1]) + '"')
            i = j
        elif c == "'" and (m := re.match(r"'(?:\\.|\\u\{[0-9a-fA-F]+\}|\\x[0-9a-fA-F]{2}|[^\\'])'", text[i:i + 12])):
            out.append("' '" + " " * (len(m.group(0)) - 3))
            i += len(m.group(0))
        else:
            out.append(c)
            i += 1
    return "".join(out)


class Src:
    def __init__(self, path):
        self.path = path
        self.raw = path.read_text(encoding="utf-8", errors="replace")
        self.text = blank(self.raw)
        self._lines = None

    def line(self, pos):
        return self.text.count("\n", 0, pos) + 1

    def where(self, pos):
        return f"{self.path.relative_to(ROOT).as_posix()}:{self.line(pos)}"

    def src_line(self, pos):
        if self._lines is None:
            self._lines = self.raw.split("\n")
        return self._lines[self.line(pos) - 1].strip()

    def crate(self):
        return self.path.relative_to(CRATES).parts[0]


def sources(a):
    want = set(a.crates.split(",")) if a.crates else None
    out = []
    for p in sorted(CRATES.rglob("*.rs")):
        rel = p.relative_to(CRATES).parts
        if "target" in rel or (want and rel[0] not in want) or (not a.tests and is_test(p)):
            continue
        out.append(Src(p))
    return out


FN = re.compile(r"\bfn\s+(\w+)\s*(?:<[^{;]*?>)?\s*\(")


def fns(s):
    """(name, params text, body start, body end) of every fn with a body (nested fns included)."""
    t = s.text
    for m in FN.finditer(t):
        # the parameter list: balanced parentheses
        i, depth = m.end() - 1, 0
        for j in range(i, len(t)):
            if t[j] == "(":
                depth += 1
            elif t[j] == ")":
                depth -= 1
                if depth == 0:
                    break
        params = t[i + 1:j]
        k = j + 1
        while k < len(t) and t[k] not in "{;":
            k += 1
        if k >= len(t) or t[k] == ";":
            continue
        depth = 0
        for e in range(k, len(t)):
            if t[e] == "{":
                depth += 1
            elif t[e] == "}":
                depth -= 1
                if depth == 0:
                    break
        yield m.group(1), params, k, e


def report(title, hits):
    print(f"== {title}: {len(hits)} hit(s)")
    for where, why, line in hits:
        print(f"{where}: {why}\n    {line[:150]}")
    return len(hits)


# ---- handles

def handle_types(srcs):
    types = set()
    for s in srcs:
        for m in re.finditer(r"\b(?:HandleTable|SharedTable)\s*<\s*(?:(?:std::sync::)?Mutex\s*<\s*)?(\w+)", s.text):
            types.add(m.group(1))
        for m in re.finditer(r"\bimpl\s+(?:crate::handles::)?Handled\s+for\s+(?:(?:std::sync::)?Mutex\s*<\s*)?(\w+)", s.text):
            types.add(m.group(1))
        # the hand-rolled tables: a Vec of slots or a map by id holding Rc/Arc objects (a Box table hands out its
        # boxes' addresses, real pointers)
        for m in re.finditer(r"\b(?:Vec\s*<\s*Option\s*<|(?:HashMap|BTreeMap)\s*<\s*usize\s*,\s*)"
                             r"(?:std::rc::|std::sync::)?(?:Rc|Arc)\s*<\s*(?:[\w]+::)*(\w+)\s*>", s.text):
            types.add(m.group(1))
    return types - {"T", "Self", "Arc", "Mutex", "Box", "Rc", "usize"}


def cmd_handles(srcs, a):
    types = handle_types(srcs)
    ty = "|".join(sorted(types, key=len, reverse=True))
    ptr_ty = rf"\*\s*(?:mut|const)\s+(?:[\w:]+::)?(?:{ty})\b"
    hits = []
    # struct fields of a handle type, per crate
    fields = collections.defaultdict(set)
    for s in srcs:
        for m in re.finditer(rf"(?:pub(?:\([\w:]+\))?\s+)?\b(\w+)\s*:\s*{ptr_ty}\s*[,}}]", s.text):
            # a struct field (a `name: *mut T,` outside a fn's parameter list is close enough; params are per fn)
            fields[s.crate()].add(m.group(1))
    deref = lambda name: re.compile(
        rf"\(\s*\*\s*{name}\s*\)|&\s*(?:mut\s+)?\*\s*{name}\b(?!\s*[.(\[])|\b{name}\s*\.\s*(?:as_ref|as_mut)\s*\("
        rf"|ptr::read\s*\(\s*{name}\b|\*\s*{name}\s*\.\s*\w|\*\s*{name}\s*=[^=]")
    # fns that return a handle type (`-> *mut T`): their results are handles too
    makers = set()
    for s in srcs:
        makers |= set(re.findall(rf"\bfn\s+(\w+)\s*(?:<[^{{;]*?>)?\s*\([^)]*\)\s*->\s*{ptr_ty}", s.text))
    makers -= {"new", "get", "add", "read", "write", "make", "insert", "find", "lookup", "of", "at", "ptr", "raw", "as_ptr", "as_mut_ptr"}
    for s in srcs:
        t = s.text
        # casts to a handle type dereferenced on the spot
        for m in re.finditer(rf"\bas\s+{ptr_ty}|\.cast\s*::\s*<\s*(?:{ty})\s*>", t):
            ls = t.rfind("\n", 0, m.start()) + 1
            le = t.find("\n", m.end())
            line = t[ls:le]
            if re.search(r"\(\s*\*\s*\(|&\s*(?:mut\s+)?\*\s*\(|\)\s*\.\s*(?:as_ref|as_mut)\s*\(", line):
                hits.append((s.where(m.start()), "cast to a handle type, dereferenced on the line", s.src_line(m.start())))
        # names typed as a handle pointer within each fn: its parameters and lets
        for name, params, b0, b1 in fns(s):
            names = set(re.findall(rf"\b(\w+)\s*:\s*{ptr_ty}", params))
            body = t[b0:b1]
            names |= set(re.findall(rf"\blet\s+(?:mut\s+)?(\w+)\s*:\s*{ptr_ty}", body))
            names |= set(re.findall(rf"\blet\s+(?:mut\s+)?(\w+)\s*=[^;]*?(?:as\s+{ptr_ty}|\.cast\s*::\s*<\s*(?:{ty})\s*>)\s*;", body))
            if makers:   # a let bound to a call of a fn that returns a handle type
                mk = "|".join(sorted(makers))
                names |= set(re.findall(rf"\blet\s+(?:mut\s+)?(\w+)\s*=\s*(?:[\w:]+::)?(?:{mk})\s*\(", body))
                for m in re.finditer(rf"\(\s*\*\s*(?:[\w:]+::)?(?:{mk})\s*\(|&\s*(?:mut\s+)?\*\s*(?:[\w:]+::)?(?:{mk})\s*\(", body):
                    pos = b0 + m.start()
                    hits.append((s.where(pos), f"fn {name}: deref of a call that returns a handle type", s.src_line(pos)))
            for n in names:
                for m in deref(re.escape(n)).finditer(body):
                    pos = b0 + m.start()
                    hits.append((s.where(pos), f"fn {name}: deref of `{n}`, a handle-typed name", s.src_line(pos)))
        # fields of a handle type
        fl = fields.get(s.crate())
        if fl:
            for f in fl:
                for m in re.finditer(rf"\(\s*\*\s*[\w.\[\]]*?\.{f}\s*\)|&\s*(?:mut\s+)?\*\s*[\w.\[\]]*?\.{f}\b(?!\s*[.(\[])"
                                     rf"|\.{f}\s*\.\s*(?:as_ref|as_mut)\s*\(", t):
                    hits.append((s.where(m.start()), f"deref of field `.{f}`, declared as a handle type in this crate",
                                 s.src_line(m.start())))
    hits = sorted(set(hits))
    print(f"(handle types: {len(types)}: {', '.join(sorted(types))})")
    return report("handles", hits)


# ---- hoist

OPVAR = r"(?:op|call|which|kind|c|code|f|field)"


def base_text(rel, rev):
    """A file's blanked text at `rev` (crates/ was rust/crates/ before b6367489c), or None."""
    for path in (rel, "rust/" + rel):
        r = subprocess.run(["git", "-C", str(ROOT), "show", f"{rev}:{path}"], capture_output=True)
        if r.returncode == 0:
            return blank(r.stdout.decode("utf-8", "replace"))
    return None


def norm(x):
    return re.sub(r"\s+", "", x)


def cmd_hoist(srcs, a):
    hits = []
    base = a.base or BASE
    for s in srcs:
        t = s.text
        old = None   # the fn bodies' prefixes (before their op match) at the base revision, normalized
        for name, params, b0, b1 in fns(s):
            body = t[b0:b1]
            m = re.search(rf"\bmatch\s+\(?\s*({OPVAR})\b\s*\)?\s*\{{", body)
            if not m:
                continue
            opname = m.group(1)
            if not re.search(rf"\b{opname}\s*:", params):
                continue
            others = [p for p in re.findall(r"\b(\w+)\s*:", params) if p not in (opname, "self", "mut")]
            if not others:
                continue
            before = body[:m.start()]
            # an early return for ops that are not this fn's (a guard on the op) makes the read conditional: skip
            # the reads after such a guard
            guard = re.search(rf"\b(?:matches!\s*\(\s*{opname}\b|if\s+{opname}\s*[!=]=|{opname}\s+as\s+\w+\s*[<>!=])", before)
            for o in others:
                pat = re.compile(rf"(?:\b\w+\s*\(\s*(?:[^();]*,\s*)?{o}\s*[,)]|\b{o}\s+as\s+\*\s*(?:mut|const)|\b{o}\.\w+\s*\()")
                for r in pat.finditer(before):
                    if guard and guard.start() < r.start():
                        continue
                    # ignore `let` that only copies or converts a plain integer
                    stmt = before[before.rfind(";", 0, r.start()) + 1:r.end()]
                    if re.search(r"\b(?:as\s+(?:i|u)(?:8|16|32|64|size)|usize::from|isize::from|i64::from)\b", stmt) \
                            and "*" not in stmt:
                        continue
                    # a closure (`let f = |..| ..`, `.map(|e| ..)`) runs only where an arm calls it
                    if re.search(r"(?:=|\(|,)\s*(?:move\s*)?\|[^|]*\|", stmt):
                        continue
                    # the same statement before the match at the base revision: not a hoist of this range
                    if base != "none":
                        if old is None:
                            bt = base_text(s.path.relative_to(ROOT).as_posix(), base)
                            old = collections.defaultdict(str)
                            if bt is not None:
                                for on, _p, o0, o1 in fns(type("B", (), {"text": bt})()):
                                    om = re.search(rf"\bmatch\s+\(?\s*{OPVAR}\b\s*\)?\s*\{{", bt[o0:o1])
                                    old[on] += norm(bt[o0:o0 + om.start()]) if om else ""
                        line = norm(s.text[s.text.rfind("\n", 0, b0 + r.start()) + 1:s.text.find("\n", b0 + r.start())])
                        if line and line in old[name]:
                            continue
                    pos = b0 + r.start()
                    hits.append((s.where(pos), f"fn {name}: `{o}` used before `match {opname}`", s.src_line(pos)))
    hits = sorted(set(hits))
    return report("hoist", hits)


# ---- release

REL = r"(?:\w*_)?(?:release|free|destroy|delete|dealloc|unref|dec_ref|decref|from_raw)\b"


def cmd_release(srcs, a):
    """A member that a type's Drop releases (named in its body next to a release call), also taken (`.m.swap(`,
    `.m.take(`, `.m.replace(`) or passed to a release call in another fn of the file: both run when the other fn
    is a `*_free` that then drops the object (inputobj's held text, 3e9b565d5)."""
    hits = []
    for s in srcs:
        t = s.text
        for m in re.finditer(r"\bimpl\s+(?:<[^>]*>\s*)?Drop\s+for\s+(\w+)", t):
            ty = m.group(1)
            i = t.index("{", m.end())
            depth = 0
            for e in range(i, len(t)):
                depth += {"{": 1, "}": -1}.get(t[e], 0)
                if depth == 0:
                    break
            drop = t[i:e]
            if not re.search(rf"\b{REL}\s*\(|\bdrop\s*\(", drop):
                continue
            members = set(re.findall(r"\bself\s*\.\s*(\w+)", drop)) - {"0", "1", "2"}
            if not members:
                continue
            for name, params, b0, b1 in fns(s):
                if name == "drop" or i <= b0 <= e:
                    continue
                body = t[b0:b1]
                if not re.search(rf"\b{ty}\b", params + body) and "self" not in params:
                    continue
                for mem in members:
                    for r in re.finditer(rf"\b{REL}\s*\([^;]*?\.\s*{mem}\b|\.\s*{mem}\s*\.\s*(?:swap|take|replace)\s*\(", body):
                        stmt_end = body.find(";", r.end())
                        window = body[r.start():stmt_end + 300 if stmt_end >= 0 else r.end() + 300]
                        # taken (swap/take/replace) without a release after it: a move, not a release
                        if not re.match(rf"\b{REL}", body[r.start():]) and not re.search(rf"\b{REL}\s*\(", window):
                            continue
                        # written back afterwards: the Drop then sees the new value
                        if re.search(rf"\.\s*{mem}\s*(?:=[^=]|\.\s*(?:set|store)\s*\()", window[r.end() - r.start():]):
                            continue
                        pos = b0 + r.start()
                        hits.append((s.where(pos), f"fn {name} releases `{mem}`, which {ty}'s Drop also releases",
                                     s.src_line(pos)))
    hits = sorted(set(hits))
    return report("release", hits)


# ---- ops

def op_enums(srcs):
    out = {}
    for s in srcs:
        for m in re.finditer(r"\benum\s+(\w*(?:Op|Call|Ops|Calls)\w*)\s*\{(.*?)\n\s*\}", s.text, re.S):
            body = re.sub(r"#\[[^\]]*\]", "", m.group(2))
            vals = re.findall(r"^\s*(\w+)\s*(?:=[^,\n]*)?,?\s*$", body, re.M)
            if vals:
                out.setdefault(m.group(1), (s, vals))
    return out


def arm_spans(text):
    """The spans of match arm patterns: the text before each `=>` back to the last `{`, `}`, `;` or `,` (a guard's
    `if ...` cut off), and the patterns of `matches!(x, ...)`."""
    spans = []
    for m in re.finditer(r"=>", text):
        i = m.start()
        j = max(text.rfind(c, 0, i) for c in "{};,")
        seg = text[j + 1:i]
        g = re.search(r"\bif\b", seg)
        spans.append((j + 1, j + 1 + (g.start() if g else len(seg))))
    for m in re.finditer(r"matches!\s*\(", text):
        k = text.find(",", m.end())
        e = text.find(")", k) if k >= 0 else -1
        if k >= 0 and e >= 0:
            spans.append((k, e))
    return spans


def arm_names(text):
    return {n for a, b in arm_spans(text) for n in re.findall(r"::(\w+)\b", text[a:b])}


def cmd_ops(srcs, a):
    enums = op_enums(srcs)
    arms = set()
    # every `Prefix::Name` outside an arm pattern, by prefix: (src, pos, name)
    sends = collections.defaultdict(list)
    aliases = collections.defaultdict(set)
    for s in srcs:
        sp = sorted(arm_spans(s.text))
        arms |= {n for x, y in sp for n in re.findall(r"::(\w+)\b", s.text[x:y])}
        starts = [x for x, _ in sp]
        import bisect
        for m in re.finditer(r"\b(\w+)::(\w+)\b", s.text):
            k = bisect.bisect_right(starts, m.start()) - 1
            if k >= 0 and sp[k][0] <= m.start() < sp[k][1]:
                continue
            sends[m.group(1)].append((s, m.start(), m.group(2)))
        for m in re.finditer(r"\buse\s+[\w:]*\b(\w+)\s+as\s+(\w+)|\btype\s+(\w+)\s*=\s*[\w:]*\b(\w+)\s*;", s.text):
            if m.group(1):
                aliases[m.group(1)].add(m.group(2))
            else:
                aliases[m.group(4)].add(m.group(3))
    hits = []
    for en, (s, vals) in sorted(enums.items()):
        vs = set(vals)
        used = collections.Counter()
        first = {}
        for pre in {en} | aliases[en]:
            for src, pos, v in sends.get(pre, ()):
                if v in vs:
                    used[v] += 1
                    first.setdefault(v, (src, pos))
        for v in vals:
            if used[v] and v not in arms:
                src, pos = first[v]
                hits.append((src.where(pos), f"{en}::{v} is sent ({used[v]} use(s)) but no match arm names it",
                             src.src_line(pos)))
    if a.base:
        old_arms = set()
        for text in git_texts(a.base):
            old_arms |= arm_names(text)
        for en, (s, vals) in sorted(enums.items()):
            for v in vals:
                if v in old_arms and v not in arms:
                    hits.append((s.where(0), f"{en}::{v}: an arm named it at {a.base}, none does now", ""))
    hits = sorted(set(hits))
    return report("ops", hits)


def git_texts(rev):
    files = subprocess.run(["git", "-C", str(ROOT), "ls-tree", "-r", "--name-only", rev], capture_output=True,
                           text=True, check=True).stdout.split("\n")
    out = []
    for f in files:
        if f.endswith(".rs") and (f.startswith("crates/") or f.startswith("rust/crates/")):
            r = subprocess.run(["git", "-C", str(ROOT), "show", f"{rev}:{f}"], capture_output=True)
            out.append(blank(r.stdout.decode("utf-8", "replace")))
    return out


# ---- tls

def cmd_tls(srcs, a):
    hits = []
    bases = {}
    for s in srcs:
        for m in re.finditer(r"\bthread_local!\s*\{", s.text):
            i = m.end() - 1
            depth = 0
            for e in range(i, len(s.text)):
                depth += {"{": 1, "}": -1}.get(s.text[e], 0)
                if depth == 0:
                    break
            for d in re.finditer(r"\bstatic\s+(\w+)\s*:\s*([^=]*)=", s.text[i:e]):
                ty = d.group(2)
                if re.search(r"\b(?:Vec|HashMap|BTreeMap|Slab|Rc|Weak|Table)\b", ty):
                    base = a.base or BASE
                    if base != "none":   # a thread_local the file already had at the base revision: not this range's
                        if bases.get(s.path) is None:
                            bases[s.path] = base_text(s.path.relative_to(ROOT).as_posix(), base) or ""
                        if re.search(rf"\bstatic\s+{d.group(1)}\s*:", bases[s.path]):
                            continue
                    pos = i + d.start()
                    hits.append((s.where(pos), f"thread_local table `{d.group(1)}`: {' '.join(ty.split())[:80]}",
                                 s.src_line(pos)))
    return report("tls", sorted(set(hits)))


def main():
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("cmd", choices=["handles", "hoist", "release", "ops", "tls", "all"])
    ap.add_argument("--crates")
    ap.add_argument("--tests", action="store_true")
    ap.add_argument("--base", help=f"hoist: drop statements already before the match at this revision (default "
                    f"{BASE}; 'none' keeps all); ops: also list the arms it had and the tree lost")
    ap.add_argument("--root", help="search another tree's crates/ (e.g. a git archive of an older revision)")
    a = ap.parse_args()
    if a.root:
        global ROOT, CRATES
        ROOT = pathlib.Path(a.root).resolve()
        CRATES = ROOT / "crates"
    srcs = sources(a)
    cmds = dict(handles=cmd_handles, hoist=cmd_hoist, release=cmd_release, ops=cmd_ops, tls=cmd_tls)
    total = 0
    for c in (cmds if a.cmd == "all" else [a.cmd]):
        total += cmds[c](srcs, a)
    print(f"gemini_sweep: {total} hit(s) to review")
    return 0


if __name__ == "__main__":
    sys.exit(main())
