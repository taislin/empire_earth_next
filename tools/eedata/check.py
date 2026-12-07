"""The converter gates (eedata.py check).

(a) round trip: every table's text (exported from the retail file) compiles to a db file that exports to the same
    text again, and that db file is a fixed point (text -> db -> text -> db gives the same bytes).
(b) game-visible values: the compiled db file holds, in every row, the retail value of every field the game reads,
    and the same lead strings and lists. Hole rows (the retail database's empty rows) compile to the table's hole
    record; their game-read fields equal the retail ones except where the retail bytes are the converter's 0xCC
    fill (counted and listed). dbworld: the values each constant's readers use.
(c) specs: specs.json equals what specgen.py makes from the sources now (and the C++ EEDataTextSpecs.h what
    cppgen.py makes from specs.json, the Rust specs what rustgen.py makes, the rules code what rulesgen.py makes from
    rules_schema.json), and every struct's size equals its static_assert (or the size its source
    states, for the one without one).
(d) the committed tables: the repository's data/db (the game's Data/db; --tree-db names another folder) holds
    exactly the text files this conversion of retail makes, byte for byte, and nothing else; every difference is
    listed (file, the lines that differ), and the folder's own texts must still compile and validate. A deliberate
    change to data/db (a mod of the tables) therefore shows here as a difference from retail, never silently.
"""
import collections
import pathlib
import time

import binfmt
import scalars
import specgen
import tables

SIZES = binfmt.SIZES
ROOT = pathlib.Path(__file__).resolve().parent.parent.parent


def _rows(t):
    if t.epochs is not None:
        out = []
        for e in t.epochs:
            out.append(('epoch', e.epoch))
            out += [('node', r) for r in e.nodes]
        return out
    return [('row', r) for r in t.rows]


def _junk(f, rec):
    b = rec[f['off']:f['off'] + SIZES[f['type']] * f['count']]
    return len(b) > 0 and set(b) == {0xCC}


def hole_values(n, data, spec):
    """The retail hole template's game-read values that differ from the struct's base record (0xCC fill left out):
    the table's overlay.HOLES entry."""
    tspec = spec['tables'][n]
    st = spec['structs'][tspec['struct']]
    tmpl = binfmt.retail_template(binfmt.parse(n, data, spec))
    if tmpl is None:
        return {}
    base = binfmt.base_record(st)
    out = {}
    for f in binfmt.exported(st['fields']):
        if _junk(f, tmpl):
            continue
        v, b = binfmt.field_value(f, tmpl), binfmt.field_value(f, base)
        if f['type'] == 'str':
            v, b = v[0], b[0]
            if v != b:
                out[f['name']] = scalars.decode_str(v)
            continue
        if v != b:
            if f['type'] == 'f32':
                import struct
                conv = lambda x: struct.unpack('<f', struct.pack('<I', x))[0]
                v = [conv(x) for x in v] if isinstance(v, list) else conv(v)
            if isinstance(v, list) and len(set(map(str, v))) == 1:
                v = v[0]
            out[f['name']] = v
    return out


def _line_diff(want, got, limit=3):
    """the first differing lines of two texts -> ['line N: retail ... | data/db ...']"""
    wl, gl = want.decode('utf-8', 'replace').split('\n'), got.decode('utf-8', 'replace').split('\n')
    out, n = [], 0
    for i in range(max(len(wl), len(gl))):
        w, g = (wl[i] if i < len(wl) else '<none>'), (gl[i] if i < len(gl) else '<none>')
        if w != g:
            n += 1
            if len(out) < limit:
                out.append(f'line {i + 1}: retail {w[:90]!r} | data/db {g[:90]!r}')
    return n, out


def check_committed(folder, want, spec):
    """(d): the committed text tables against this conversion of retail -> ok"""
    import rules
    ok = True
    have = {p.name: p.read_bytes() for p in sorted(folder.iterdir()) if p.is_file()} if folder.is_dir() else {}
    if not have:
        print(f'(d) FAIL {folder}: no tables (python -I tools/open_data.py db-regen writes them from retail)')
        return False
    other = [n for n in have if not n.endswith(('.csv', '.yaml'))]
    for n in other:
        print(f'(d) FAIL {folder / n}: not a text table (data/db holds only .csv and .yaml)')
        ok = False
    missing = sorted(set(want) - set(have))
    extra = sorted(n for n in set(have) - set(want) if n not in other)
    differ = sorted(n for n in set(want) & set(have) if want[n] != have[n])
    for n in missing:
        print(f'(d) DIFF {n}: the conversion makes it, {folder.name}/ lacks it')
    for n in extra:
        print(f'(d) DIFF {n}: in {folder.name}/, not made by the conversion')
    for n in differ:
        k, lines = _line_diff(want[n], have[n])
        print(f'(d) DIFF {n}: {k} lines differ from retail' + ''.join(f'\n      {x}' for x in lines))
    # the folder's own texts: they must load, differences or not
    texts = {p[:-len(tables.text_ext(spec, p.rsplit('.', 1)[0]))]: b for p, b in have.items() if p.endswith(('.csv', '.yaml'))}
    try:
        c = tables.Content(texts, spec)
        for n in tables.binary_tables(spec):
            if n in texts:
                c.build(n)
        for n, e in rules.check_all(texts, c, spec):
            print(f'(d) FAIL {folder.name}/{n}.yaml: {e}')
            ok = False
    except Exception as e:   # TextError, FormatError: the place is in the message
        print(f'(d) FAIL {folder.name}/: does not compile: {type(e).__name__}: {e}')
        ok = False
    if missing or extra or differ:
        print(f'(d) FAIL {folder}: {len(differ)} files differ from this conversion of retail, {len(missing)} missing, '
              f'{len(extra)} extra (a deliberate change? then the retail comparison needs to learn it; a converter '
              f'change: python -I tools/open_data.py db-regen and commit data/db)')
        ok = False
    elif ok:
        print(f'(d) {folder}: {len(have)} files, identical to this conversion of retail, and they compile')
    return ok


def run(a, spec, load_db):
    ok = True
    t0 = time.time()
    # (c)
    new = specgen.dumps(specgen.generate())
    if specgen.SPECS.read_bytes() != new:
        print('(c) FAIL specs.json is stale: run eedata.py specs')
        ok = False
    import cppgen
    if not cppgen.WORLD_OUT.exists() or cppgen.WORLD_OUT.read_bytes() != cppgen.generate_world(spec):
        print(f'(c) FAIL {cppgen.WORLD_OUT.name} is stale: run eedata.py cppgen')
        ok = False
    import rustgen
    if not rustgen.OUT.exists() or rustgen.OUT.read_bytes() != rustgen.generate(spec):
        print(f'(c) FAIL {rustgen.OUT.name} is stale: run eedata.py rustgen')
        ok = False
    import rulesgen
    for out, new in rulesgen.outputs():
        if not out.exists() or out.read_bytes() != new:
            print(f'(c) FAIL {out.name} is stale: run eedata.py rulesgen')
            ok = False
    nsize = 0
    for s in spec['structs'].values():
        want, how = s['size_check'] or (None, None)
        if how is None:
            continue
        nsize += 1
        if want != s['size']:
            print(f'(c) FAIL {s["name"]}: layout {s["size"]} bytes, {how} says {want}')
            ok = False
    print(f'(c) {nsize} struct sizes match their sources; the dbevents row head (no source struct) is checked by '
          f'parsing to the end of the file')
    db = load_db(a, spec)
    textdir = pathlib.Path(a.text).resolve() if a.text else None
    if textdir:
        textdir.mkdir(parents=True, exist_ok=True)
    na = nb = 0
    cls_fields, cls_bytes = collections.Counter(), collections.Counter()
    for s in spec['structs'].values():
        for f in s['fields']:
            cls_fields[f['cls']] += 1
            cls_bytes[f['cls']] += SIZES[f['type']] * f['count']
    junk_total = 0
    try:   # (a) every table at once: the references name rows of the others
        texts = tables.export_all(db, spec)
        c = tables.Content(texts, spec)
        comp = {n: c.build(n) for n in tables.binary_tables(spec)}
        ids = {n: {k: i for i, k in c.index(n).items()} for n in texts}   # the text's ids, not regenerated
        texts2 = tables.export_all(comp, spec, ids)
        c2 = tables.Content(texts2, spec)
        comp2 = {n: c2.build(n) for n in tables.binary_tables(spec)}
    except Exception as e:
        print(f'(a) FAIL: {type(e).__name__}: {e}')
        return 1
    binary = tables.binary_tables(spec)
    if textdir:   # the text-only epoch registry
        (textdir / 'epochs.yaml').write_bytes(texts['epochs'])
    # the rules documents (rules.py): the vanilla ones, written with the text's ids, validate against the tables
    import rules
    rtexts = rules.export(ids, spec)
    for n, e in rules.check_all(dict(rtexts, epochs=texts['epochs']), c, spec):   # + epochs.yaml's media
        print(f'(a) FAIL rules {n}: {e}')
        ok = False
    if textdir:
        for n, t in rtexts.items():
            (textdir / f'{n}.yaml').write_bytes(t)
    print(f'(a) {len(rtexts)} rules documents ({", ".join(rtexts)}) validate')
    if texts2.get('epochs') != texts['epochs']:
        print('(a) FAIL epochs: the text does not survive text -> db -> text')
        ok = False
    for n in binary:
        b = db[n]
        tspec = spec['tables'][n]
        st = spec['structs'][tspec['struct']]
        fields = st['fields']
        exp = binfmt.exported(fields)
        # (a)
        text, cb, text2, cb2 = texts[n], comp[n], texts2[n], comp2[n]
        if text2 != text or cb2 != cb:
            print(f'(a) FAIL {n}: the text does not survive text -> db -> text')
            ok = False
            continue
        na += 1
        if textdir:
            (textdir / (n + ('.yaml' if tspec['format'] == 'yaml' else '.csv'))).write_bytes(text)
        # (b)
        tr = binfmt.parse(n, b, spec)
        tmpl = binfmt.retail_template(tr)
        tc = binfmt.parse(n, cb, spec)
        rr, rc = _rows(tr), _rows(tc)
        names = tables._row_names(spec, n)   # dbworld: its unread rows are not compared
        only = tables._row_fields(tspec)
        bad = None
        junk = collections.Counter()
        holes = 0
        if len(rr) != len(rc):
            bad = f'{len(rc)} rows for {len(rr)}'
        for i, ((kind, x), (_, y)) in enumerate(zip(rr, rc)):
            if bad:
                break
            if names and i not in names:
                holes += 1
                continue   # a dbworld row nobody reads
            hole = tmpl is not None and x.rec == tmpl and not any(x.lead) and not x.lst
            holes += hole
            if x.lead != y.lead or x.lst != y.lst:
                bad = f'{kind} {i}: lead strings or list'
                break
            for f in exp:
                if f['cls'] == 'label' or (only and f['name'] not in only.get(i, ())):
                    continue
                vx, vy = binfmt.field_value(f, x.rec), binfmt.field_value(f, y.rec)
                if f['type'] == 'str':
                    vx, vy = vx[0], vy[0]
                if n == 'dbtechtree' and kind == 'epoch' and f['name'] == 'mTitleID' and vx == 0:
                    vx = 30145 + sum(1 for k, _ in rr[:i] if k == 'epoch')   # the original's rule, now data
                if vx != vy:
                    if hole and _junk(f, x.rec):
                        junk[f['name']] += 1
                        continue
                    bad = f'{kind} {i}: {f["name"]} {vx!r} -> {vy!r}'
                    break
        if bad:
            print(f'(b) FAIL {n}: a game-read value changes ({bad})')
            ok = False
            continue
        nb += 1
        junk_total += sum(junk.values())
        print(f'  {n:24s} {len(b):9,d} B -> {len(text):9,d} B text, {len(rc) - holes:5d} rows + {holes:4d} holes or unread'
              + (f'; 0xCC fill in hole rows (not loaded as values): {", ".join(sorted(junk))}' if junk else ''))
    # (d) the committed tables (data/db): this conversion's texts and rules documents, by file name
    want = {f'{n}{tables.text_ext(spec, n)}': t for n, t in texts.items()}
    want.update({f'{n}.yaml': t for n, t in rtexts.items()})
    committed = pathlib.Path(a.tree_db).resolve() if getattr(a, 'tree_db', None) else ROOT / 'data' / 'db'
    ok &= check_committed(committed, want, spec)
    print(f'(a) {na}/{len(binary)} db files (+ epochs.yaml): text -> db -> text identical')
    print(f'(b) {nb}/{len(binary)} db files: every game-read value equals retail ({junk_total:,d} hole-row '
          f'fields were 0xCC fill)')
    print('fields by class (all record layouts): ' + ', '.join(
        f'{k} {cls_fields[k]} ({cls_bytes[k]:,d} B)' for k in ('named', 'label', 'unused', 'pad')))
    print(f'{"PASS" if ok else "FAIL"} in {time.time() - t0:.0f} s')
    return 0 if ok and na == nb == len(binary) else 1
