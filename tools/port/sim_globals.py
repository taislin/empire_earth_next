"""Census of ee_sim static storage. Run with python -I tools/port/sim_globals.py.

--list gives source evidence, --files groups by file, --json OUT writes both
summaries and evidence. --ratchet REV rejects growth in production mutable, service,
ambiguous or one-time storage against a Git tree, using today's classifier for both trees.

The input columns count explicit Rust environment and game registration probes,
process shutdown checks, exit calls and wall-clock reads. They are input sites,
separate from static declarations. Aliases and macro expansions can evade
these patterns. Each category is compared separately.

One storage site per declaration, including function-local statics. Mechanism counts
overlap (e.g. OnceLock<Mutex<T>> is one mutable site). All thread_local! slots
count as state, even if a thread only initializes its slot once. Other Once
registrations and immutable tables are reported apart. Unknown wrappers need
review. Production includes capture and tracing code compiled outside cfg(test),
even if comments describe its purpose as testing. Examples and benches are
grouped with tests, as is the test-world fixture enabled only by dev-dependencies
in the workspace. This is a source inventory across features and platforms, with no
macro expansion or Rust type resolution. A macro template counts once.
Reviewed wrappers in INDIRECT expose state hidden behind a named type.
'wrapped' counts mutable sites inside Once or Lazy containers.
"""
import argparse
from collections import Counter, defaultdict
import json
import posixpath
from pathlib import Path, PurePosixPath
import re
import subprocess
import sys

ROOT = Path(__file__).resolve().parents[2]
CRATE = 'crates/ee_sim'
INPUTS = {
    'environment': re.compile(r'\benv\s*::\s*(?:var|vars)(?:_os)?\s*\('),
    'shutdown': re.compile(r'\bee_util_shutdown_in_progress\s*\('),
    'wall_clock': re.compile(r'\b(?:ee_time_get|(?:Instant|SystemTime)\s*::\s*now)\b'),
    'process_exit': re.compile(r'\bprocess\s*::\s*exit\b'),
    'registration': re.compile(r'\bgame_hooks\s*::\s*is_installed\s*\('),
}
KINDS = ('mutable', 'ambiguous', 'service', 'once', 'immutable', *INPUTS)
SCOPES = ('production', 'test')

# Preserve offsets, including in nested block comments, lifetimes and raw strings.
LITERAL = re.compile(r'''//[^\n]*|/\*|(?:br|cr|r)(?P<hash>\#*)"
    |"(?:[^"\\]|\\.)*"|'(?:[^'\\\n]|\\(?:x[0-9a-fA-F]{2}|u\{[\da-fA-F_]+\}|.))' ''', re.X | re.S)
BLOCK = re.compile(r'/\*|\*/')
STATIC = re.compile(r"(?<!['\w])static\s+(mut\s+)?((?:r#|\$)?\w+|_)\s*:(?!:)")
TLS = re.compile(r'\bthread_local\s*!\s*([{(\[])')
ATTR = re.compile(r'#\s*(!?)\s*\[\s*(?:cfg\s*\(|test\s*\])')
NEXT_ATTR = re.compile(r'\s*#\s*\[')
PAIRS = {'(': ')', '[': ']', '{': '}'}


def clean(text):
    parts = []
    pos = 0
    while m := LITERAL.search(text, pos):
        parts.append(text[pos:m.start()])
        end = m.end()
        if m[0] == '/*':
            depth = 1
            for token in BLOCK.finditer(text, end):
                depth += 1 if token[0] == '/*' else -1
                if depth == 0:
                    end = token.end()
                    break
            else:
                raise ValueError('unclosed comment')
        elif m['hash'] is not None:
            close = '"' + m['hash']
            end = text.index(close, end) + len(close)
        parts.append(' ' * (end - m.start()))
        pos = end
    return ''.join(parts) + text[pos:]


DELIM = re.compile(r'[(){}\[\];=]')


def end_of(code, start, stops=';'):
    """Find the next top-level terminator or the end of a balanced group."""
    stack = []
    for m in DELIM.finditer(code, start):
        ch = m[0]
        if not stack and ch in stops:
            return m.start()
        if ch in PAIRS:
            stack.append(PAIRS[ch])
        elif stack and ch == stack[-1]:
            stack.pop()
            if not stack and not stops:
                return m.end()
    return len(code)


def production_possible(expr):
    """Could a non-test build enable this cfg? Other flags may go either way."""
    if expr == 'test':
        return False
    m = re.fullmatch(r'(any|all|not)\((.*)\)', expr)
    if not m:
        return None
    depth = start = 0
    values = []
    for i, c in enumerate(m[2] + ','):
        depth += (c == '(') - (c == ')')
        if not depth and c == ',':
            if start < i:
                values.append(production_possible(m[2][start:i]))
            start = i + 1
    if m[1] == 'not':
        return None if None in values else not values[0]
    decisive = m[1] == 'any'
    if decisive in values:
        return decisive
    return None if None in values else not decisive


def test_ranges(code, source):
    for m in ATTR.finditer(code):
        end = end_of(code, code.index('[', m.start()), '')
        attr = ''.join(code[m.start():end].split())
        if 'cfg(' in attr and production_possible(attr.split('cfg(', 1)[1][:-2]) is not False:
            # The lexer masks strings in code. Match the exact fixture gate in
            # source. The manifest test guards its dev-dependency-only use.
            original = ''.join(source[m.start():end].split())
            if original != '#[cfg(any(test,feature="test-world"))]':
                continue
        if m[1]:
            # Inner attribute on a file or an inline module.
            opening = code.rfind('{', 0, m.start())
            yield m.start(), len(code) if opening < 0 else end_of(code, opening, '')
            continue
        pos = end
        while extra := NEXT_ATTR.match(code, pos):
            pos = end_of(code, extra.end() - 1, '')
        stop = end_of(code, pos, ';{')
        if code[stop:stop + 1] == '{':
            stop = end_of(code, stop, '')
        yield m.start(), stop


def inside(pos, spans):
    return any(lo <= pos < hi for lo, hi in spans)


def test_file(path):
    p = PurePosixPath(path)
    return ('tests' in p.parts or 'examples' in p.parts or 'benches' in p.parts
            or p.name == 'tests.rs' or p.name.endswith('_tests.rs'))


def module_edges(path, text, code, spans):
    """Out-of-line modules, including #[path] before or after cfg(test)."""
    p = PurePosixPath(path)
    folder = p.parent if p.stem in ('lib', 'main', 'mod') else p.with_suffix('')
    for m in re.finditer(r'\bmod\s+(\w+)\s*;', code):
        before = re.search(r'(?:#\s*\[[^\]]*\]\s*)+(?:pub(?:\s*\([^)]*\))?\s*)?$', code[:m.start()])
        attrs = text[before.start():m.start()] if before else ''
        custom = re.search(r'#\s*\[\s*path\s*=\s*"([^"]+)"', attrs)
        test_only = inside(m.start(), spans)
        if custom:
            yield posixpath.normpath(str(p.parent / custom[1])), test_only
        else:
            yield str(folder / (m[1] + '.rs')), test_only
            yield str(folder / m[1] / 'mod.rs'), test_only


# Reviewed opaque types. Registry roots lead through Branch to atomic Leaf
# slots in units/registry.rs. The remaining tables store callbacks or data.
INDIRECT = {
    # Historical layouts must also count when comparing against earlier commits.
    ('world/game_hooks.rs', 'Registration'): 'mutex',
    ('world/game_hooks.rs', 'FallbackWorld'): 'cell',
    ('units/ffi.rs', 'Registry'): 'atomic',
    ('combat/capture_fold.rs', 'Folder'): 'mutex',
    ('app/capture.rs', 'Filters'): 'atomic',
    ('world/effects.rs', 'Fake'): 'mutex',
}
PLAIN = set('''bool char str String CStr CString Vec Option Result Box Arc PathBuf ThreadId
    HashMap BTreeMap OnceLock OnceCell LazyLock Once static'''.split())
# Only exempt opaque table and callback types at their reviewed locations.
# New uses elsewhere go to the ambiguous list until reviewed.
TABLES = {
    'src/ai/names_db.rs': {'Names'},
    'src/ai/personality.rs': {'AIPersonalityRule'},
    'src/ai/switches.rs': {'Switches'},
    'src/ai/units_bind.rs': {'Binding', 'lua_CFunction'},
    'src/host.rs': {'GameHost'},
    'src/combat/store.rs': {'StoreHost'},
    'examples/combat_replay.rs': {'StoreHost'},
    'src/netmsg/classes.rs': {'MsgClass'},
    'src/netmsg/engine.rs': {'MsgClass'},
    'src/netmsg/schema.rs': {'MsgClass'},
    'src/netmsg/codec.rs': {'MsgClass'},
    'src/netmsg/ne_records.rs': {'TypeInfo'},
    'src/netmsg/records.rs': {'Field', 'RecordType'},
    'src/world/game_hooks.rs': {'GameHooks'},
    'src/world/effects.rs': {'NoEffects'},
}
MUTABLE = {
    'mutex': r'Mutex|ReentrantMutex',
    'rwlock': r'RwLock',
    'atomic': r'Atomic\w*',
    'cell': r'Cell|RefCell|UnsafeCell|SyncUnsafeCell',
    'sync': r'Barrier|Condvar|Semaphore|Notify|Sender|SyncSender|Receiver|DashMap|DashSet',
}
ONCE = re.compile(r'\b(?:OnceLock|OnceCell|LazyLock|Once)\b')


def storage_words(ty):
    """Drop function signatures, retaining sibling types in tuples and arrays."""
    pattern = re.compile(r'\bfn\s*\(')
    while match := pattern.search(ty):
        end = end_of(ty, match.end() - 1, '')
        result = re.match(r'\s*->', ty[end:])
        if result:
            end += result.end()
            depth = 0
            while end < len(ty):
                c = ty[end]
                if not depth and c in ',;>)]':
                    break
                depth += (c in '(<[') - (c in ')>]')
                end += 1
        ty = ty[:match.start()] + ' callback ' + ty[end:]
    return set(re.findall(r'\b[A-Za-z_]\w*', re.sub(r'\b\w+\s*::', '', ty)))


def aliases_in(code):
    """Handle simple local Rust type aliases and imports renamed with as."""
    aliases = defaultdict(set)
    for use in re.findall(r'\buse\s+([^;]+);', code):
        for name, alias in re.findall(r'\b(\w+)\s+as\s+(\w+)', use):
            aliases[alias].add(name)
    for m in re.finditer(r'\btype\s+(\w+)\s*(?:<[^;{}=]*>)?\s*=', code):
        aliases[m[1]].update(storage_words(code[m.end():end_of(code, m.end())]))
    # Follow local fields even for previously reviewed tables. A newly added
    # lock in a nested payload must not inherit an immutable classification.
    fields = defaultdict(set)
    for m in re.finditer(r'\bstruct\s+(\w+)\s*(?:<[^;{}]*?>\s*)?[{(]', code):
        start = m.end() - 1
        body = code[start + 1:end_of(code, start, '') - 1]
        fields[m[1]].update(storage_words(re.sub(r'\b\w+\s*:(?!:)', '', body)))
    for name in fields:
        # A table of function pointers stores no data from their signatures.
        # Keep mixed tables unresolved and continue checking nested storage.
        if fields[name] - {'pub'} == {'callback'}:
            aliases[name].add('callback')
        seen = set()
        pending = fields[name].copy()
        while pending:
            word = pending.pop()
            if word in seen:
                continue
            seen.add(word)
            pending.update(fields.get(word, ()))
            pending.update(aliases.get(word, ()))
        for word in seen:
            if any(re.fullmatch(pattern, word) for pattern in MUTABLE.values()):
                aliases[name].add(word)
    return aliases


# Kind is the fieldless physics model enum. Keep checking nested storage.
REVIEWED_DECLARATIONS = {
    ('src/units/pm.rs', 'MODELS', '[Kind; 12]'): {'Kind'},
}


def classify(path, ty, mutable, local, aliases, declaration=None):
    tags = []
    if mutable:
        tags.append('static_mut')
    if local:
        tags.append('thread_local')
    words = storage_words(ty)
    original = words.copy()
    seen = set()
    while more := (words & aliases.keys()) - seen:
        seen.update(more)
        for name in more:
            words.update(aliases[name])
    words -= seen
    for kind, pattern in MUTABLE.items():
        if any(re.fullmatch(pattern, word) for word in words):
            tags.append(kind)
    for (file, name), kind in INDIRECT.items():
        if path.endswith('/' + file) and name in (original | words):
            tags.extend([kind, 'reviewed'])
    if tags:
        if words & {'Once', 'OnceLock', 'OnceCell', 'LazyLock'}:
            tags.append('wrapped')
        return 'mutable', list(dict.fromkeys(tags))
    relative = path.removeprefix(CRATE + '/')
    # Count historical callback registrations when comparing older trees.
    # A new trait-object registration must never be treated as an immutable cache.
    if 'dyn' in words and 'OnceLock' in words and '&' in ty:
        return 'service', []
    known = TABLES.get(relative, set()) | REVIEWED_DECLARATIONS.get((relative, declaration, ty), set())
    unknown = sorted(w for w in words - PLAIN - known - {'callback', 'unsafe', 'extern'}
                     if not re.fullmatch(r'[iuf](?:size|8|16|32|64|128)|[A-Z][A-Z0-9_]*_COUNT', w))
    if unknown or not words:
        return 'ambiguous', unknown or ['unknown']
    # A write-once callback or trait object can still resolve the active
    # game's mutable resources. Count these separately from immutable caches.
    if (words & {'callback', 'GameHooks'}
            and words & {'OnceLock', 'OnceCell', 'LazyLock', 'Once'}):
        return 'service', []
    return ('once' if any(ONCE.fullmatch(w) for w in words) else 'immutable'), []


def census(files):
    rows = []
    tests = set()
    parents = defaultdict(set)
    for path, text in files:
        if test_file(path):
            tests.add(path)
        if not any(key in text for key in ('static', 'mod', 'env', 'is_installed')):
            continue
        code = clean(text)
        spans = list(test_ranges(code, text))
        for child, guarded in module_edges(path, text, code, spans):
            # A shared module remains production if any normal build can reach it.
            parents[child].add(None if guarded else path)
        tls = [(m.start(), end_of(code, m.end() - 1, '')) for m in TLS.finditer(code)]
        for kind, pattern in INPUTS.items():
            for m in pattern.finditer(code):
                scope = 'test' if test_file(path) or inside(m.start(), spans) else 'production'
                rows.append(dict(path=path, line=text.count('\n', 0, m.start()) + 1,
                                 name=m.group().removesuffix('(').rstrip(), type='call', scope=scope, category=kind, tags=[]))
        if not STATIC.search(code):
            continue
        aliases = aliases_in(code)
        for m in STATIC.finditer(code):
            ty = ' '.join(code[m.end():end_of(code, m.end(), '=;')].split())
            category, tags = classify(path, ty, m[1], inside(m.start(), tls), aliases, m[2])
            scope = 'test' if test_file(path) or inside(m.start(), spans) else 'production'
            rows.append(dict(path=path, line=text.count('\n', 0, m.start()) + 1,
                             name=m[2], type=ty, scope=scope, category=category, tags=tags))
    while True:
        disabled = tests | {None}
        extra = {child for child, owners in parents.items() if owners <= disabled} - tests
        if not extra:
            break
        tests.update(extra)
    for row in rows:
        if row['path'] in tests:
            row['scope'] = 'test'
    return sorted(rows, key=lambda r: (r['path'], r['line']))


def sources(root, ref=None):
    if ref is None:
        paths = sorted((root / CRATE).rglob('*.rs'))
        if not paths:
            raise ValueError(f'no working Rust sources under {CRATE}')
        for p in paths:
            yield p.relative_to(root).as_posix(), p.read_text(encoding='utf-8')
        return

    def git(*args, data=None):
        return subprocess.check_output(['git', *args], cwd=root, input=data)

    tree = git('rev-parse', '--verify', '--end-of-options', ref + '^{tree}').strip()
    paths = git('ls-tree', '-r', '-z', '--name-only', tree, '--', CRATE).split(b'\0')
    names = [p for p in paths if p.endswith(b'.rs')]
    if not names:
        raise ValueError(f'{ref} has no Rust sources under {CRATE}')
    data = git('cat-file', '--batch', data=b''.join(tree + b':' + p + b'\n' for p in names))
    pos = 0
    for p in names:
        end = data.index(b'\n', pos)
        _, kind, size = data[pos:end].split()
        if kind != b'blob':
            raise ValueError(f'cannot read {p!r} in {ref}')
        pos = end + 1
        yield p.decode(), data[pos:pos + int(size)].decode()
        pos += int(size) + 1


def summarize(rows):
    counts = {}
    for scope in SCOPES:
        selected = [r for r in rows if r['scope'] == scope]
        totals = Counter(r['category'] for r in selected)
        tags = Counter(tag for r in selected if r['category'] == 'mutable' for tag in r['tags'])
        mechanisms = ('static_mut', 'thread_local', *MUTABLE, 'wrapped', 'reviewed')
        counts[scope] = {**{k: totals[k] for k in KINDS}, **{k: tags[k] for k in mechanisms}}
    return counts


def main(argv=None, root=ROOT):
    parser = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    parser.add_argument('--list', '--sites', action='store_true', help='show every declaration and tracked input call')
    parser.add_argument('--files', action='store_true', help='show counts per source file')
    parser.add_argument('--json', type=Path, metavar='OUT')
    parser.add_argument('--ratchet', metavar='REV')
    args = parser.parse_args(argv)
    try:
        rows = census(sources(root))
    except ValueError as exc:
        parser.error(str(exc))
    counts = summarize(rows)
    for scope, values in counts.items():
        print(scope, *(f'{k}={v}' for k, v in values.items()))
    if args.files:
        by_file = defaultdict(list)
        for row in rows:
            by_file[row['path']].append(row)
        for path, sites in by_file.items():
            for scope, values in summarize(sites).items():
                if any(values.values()):
                    print(path, scope, *(f'{k}={values[k]}' for k in KINDS))
    for r in rows:
        if args.list or r['category'] == 'ambiguous':
            print(f"{r['path']}:{r['line']} {r['scope']} {r['category']} {r['name']}: {r['type']}",
                  ','.join(r['tags']))
    if args.json:
        args.json.write_text(json.dumps(dict(counts=counts, sites=rows), indent=2) + '\n', encoding='utf-8')
    if args.ratchet:
        try:
            previous = census(sources(root, args.ratchet))
            base = summarize(previous)['production']
        except (subprocess.CalledProcessError, ValueError) as exc:
            parser.error(str(exc))
        failed = False
        for k in ('mutable', 'ambiguous', 'service', 'once', *INPUTS):
            current = counts['production'][k]
            print(f'{k} {args.ratchet}={base[k]} working={current} delta={current-base[k]:+d}')
            if current > base[k]:
                failed = True
                # Ignore line movement and retain multiplicity for local statics.
                old = Counter((r['path'], r['name'], r['type']) for r in previous
                              if r['scope'] == 'production' and r['category'] == k)
                for row in rows:
                    if row['scope'] == 'production' and row['category'] == k:
                        key = row['path'], row['name'], row['type']
                        old[key] -= 1
                        if old[key] < 0:
                            print(f"+ {row['path']}:{row['line']} {k} {row['name']}: {row['type']}")
        return int(failed)
    return 0


if __name__ == '__main__':
    sys.exit(main())
