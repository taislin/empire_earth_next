"""Coverage gate for the iced UI view inventory (docs/progress/iced-views.json).

Enforces that:
1. Every reachable iced view either maps to a real milestone in
   iced_compare.EXPECTED_MILESTONES or carries an explicit non-empty exclusion_reason.
2. Every reachable iced view either maps to an existing snapshot golden
   (crates/ee_game/snapshots/<golden>-tiny-skia.sha256) or carries an explicit
   non-empty golden_exclusion_reason.
3. Every reachable iced view names a real Rust test function in
   crates/ee_game/src/iced_ui/*_tests.rs.
4. Every milestone in iced_compare.EXPECTED_MILESTONES is accounted for in the
   inventory (no orphan milestones).
5. Every form row in data/db/dbuiforms.csv is accounted for in views or
   non_iced_dbuiforms.

Usage:
  python3 -I tools/iced_view_coverage.py --check
  python3 -I tools/iced_view_coverage.py --render-md
"""

import argparse
import json
import pathlib
import re
import sys

ROOT = pathlib.Path(__file__).resolve().parent.parent
DEFAULT_INVENTORY = ROOT / 'docs' / 'progress' / 'iced-views.json'
DEFAULT_MARKDOWN = ROOT / 'docs' / 'progress' / 'iced-views.md'
DEFAULT_SNAPSHOTS = ROOT / 'crates' / 'ee_game' / 'snapshots'
DEFAULT_ICED_UI = ROOT / 'crates' / 'ee_game' / 'src' / 'iced_ui'
DEFAULT_DBUIFORMS = ROOT / 'data' / 'db' / 'dbuiforms.csv'


def _load_expected_milestones():
    tools_dir = str(pathlib.Path(__file__).resolve().parent)
    if tools_dir not in sys.path:
        sys.path.insert(0, tools_dir)
    import iced_compare
    return iced_compare.EXPECTED_MILESTONES


def _index_test_functions(iced_ui_dir):
    """Map test file stem -> set of Rust fn names defined in that file."""
    fn_re = re.compile(r'^\s*(?:pub(?:\([^)]*\))?\s+)?fn\s+([a-zA-Z_][a-zA-Z0-9_]*)\s*\(', re.MULTILINE)
    by_file = {}
    all_fns = set()
    for p in sorted(pathlib.Path(iced_ui_dir).glob('*_tests.rs')):
        names = set(fn_re.findall(p.read_text(encoding='utf-8')))
        by_file[p.stem] = names
        all_fns |= names
    return by_file, all_fns


def _load_dbuiforms_rows(dbuiforms_path):
    rows = {}
    with open(dbuiforms_path, encoding='utf-8') as fh:
        for line in fh:
            if line.startswith('#') or line.startswith('row,'):
                continue
            parts = line.strip().split(',')
            if parts and parts[0].isdigit():
                rows[int(parts[0])] = parts[1]
    return rows


def check_coverage(
    inventory_path=DEFAULT_INVENTORY,
    expected_milestones=None,
    snapshots_dir=DEFAULT_SNAPSHOTS,
    iced_ui_dir=DEFAULT_ICED_UI,
    dbuiforms_path=DEFAULT_DBUIFORMS,
):
    """Validate the iced view inventory. Returns a list of error strings (empty on PASS)."""
    errors = []
    inventory_path = pathlib.Path(inventory_path)
    if not inventory_path.is_file():
        return [f'inventory file missing: {inventory_path}']

    try:
        inv = json.loads(inventory_path.read_text(encoding='utf-8'))
    except json.JSONDecodeError as e:
        return [f'invalid JSON in {inventory_path}: {e}']

    if expected_milestones is None:
        expected_milestones = _load_expected_milestones()

    views = inv.get('views')
    if not isinstance(views, list) or not views:
        return ['inventory "views" must be a non-empty list']

    snapshots_dir = pathlib.Path(snapshots_dir)
    by_file, all_fns = _index_test_functions(iced_ui_dir)

    seen_ids = set()
    accounted_milestones = set()
    covered_forms = set()

    for idx, v in enumerate(views):
        if not isinstance(v, dict):
            errors.append(f'views[{idx}]: entry must be an object')
            continue

        vid = v.get('id')
        if not isinstance(vid, str) or not vid.strip():
            errors.append(f'views[{idx}]: missing or empty "id"')
            vid = f'views[{idx}]'
        elif vid in seen_ids:
            errors.append(f'{vid}: duplicate view id')
        else:
            seen_ids.add(vid)

        for req in ('screen', 'view', 'fixture_reach'):
            val = v.get(req)
            if not isinstance(val, str) or not val.strip():
                errors.append(f'{vid}: missing or empty "{req}"')

        if v.get('form_id') is not None:
            if not isinstance(v['form_id'], int):
                errors.append(f'{vid}: "form_id" must be an integer or null')
            else:
                covered_forms.add(v['form_id'])

        # 1. Milestone or explicit exclusion_reason
        ms = v.get('milestone')
        ex = v.get('exercise')
        excl = v.get('exclusion_reason')
        if ms is not None:
            if not isinstance(ms, str) or not ms.strip():
                errors.append(f'{vid}: "milestone" must be a non-empty string or null')
            elif ex not in expected_milestones:
                errors.append(f'{vid}: unknown exercise {ex!r} for milestone {ms!r}')
            elif ms not in expected_milestones[ex]:
                errors.append(f'{vid}: milestone {ms!r} not found in EXPECTED_MILESTONES[{ex!r}]')
            else:
                accounted_milestones.add((ex, ms))
        else:
            if not isinstance(excl, str) or not excl.strip():
                errors.append(f'{vid}: no milestone and missing non-empty "exclusion_reason"')

        # Optional extra_milestones for views exercised across multiple exercises (e.g. tour + iced)
        extras = v.get('extra_milestones', [])
        if extras is not None:
            if not isinstance(extras, list):
                errors.append(f'{vid}: "extra_milestones" must be a list')
            else:
                for em in extras:
                    if not isinstance(em, dict):
                        errors.append(f'{vid}: extra_milestones entry must be an object')
                        continue
                    em_ex = em.get('exercise')
                    em_ms = em.get('milestone')
                    if em_ex not in expected_milestones:
                        errors.append(f'{vid}: extra_milestones unknown exercise {em_ex!r}')
                    elif em_ms not in expected_milestones[em_ex]:
                        errors.append(
                            f'{vid}: extra_milestones {em_ms!r} not found in EXPECTED_MILESTONES[{em_ex!r}]'
                        )
                    else:
                        accounted_milestones.add((em_ex, em_ms))

        # 2. Golden snapshot or explicit golden_exclusion_reason
        golden = v.get('golden')
        g_excl = v.get('golden_exclusion_reason')
        if golden is not None:
            if not isinstance(golden, str) or not golden.strip():
                errors.append(f'{vid}: "golden" must be a non-empty string or null')
            else:
                gpath = snapshots_dir / f'{golden}-tiny-skia.sha256'
                if not gpath.is_file():
                    errors.append(f'{vid}: golden snapshot missing on disk: {gpath.name}')
        else:
            if not isinstance(g_excl, str) or not g_excl.strip():
                errors.append(f'{vid}: no golden and missing non-empty "golden_exclusion_reason"')

        # 3. Simulator / unit test exists
        sim = v.get('simulator_test')
        if not isinstance(sim, str) or not sim.strip():
            errors.append(f'{vid}: missing or empty "simulator_test"')
        elif '::' in sim:
            mod, fn_name = sim.split('::', 1)
            if mod not in by_file:
                errors.append(f'{vid}: simulator_test module {mod!r} not found in {iced_ui_dir}')
            elif fn_name not in by_file[mod]:
                errors.append(f'{vid}: simulator_test function {fn_name!r} not found in {mod}.rs')
        else:
            if sim not in all_fns:
                errors.append(f'{vid}: simulator_test function {sim!r} not found in *_tests.rs')

    # 4. Every EXPECTED_MILESTONES entry is accounted for (no orphan milestones)
    for ex, ms_list in sorted(expected_milestones.items()):
        for ms in ms_list:
            if (ex, ms) not in accounted_milestones:
                errors.append(f'orphan milestone: EXPECTED_MILESTONES[{ex!r}] entry {ms!r} is not in inventory')

    # 5. Every dbuiforms.csv row is accounted for
    if dbuiforms_path is not None and pathlib.Path(dbuiforms_path).is_file():
        db_rows = _load_dbuiforms_rows(dbuiforms_path)
        for n in inv.get('non_iced_dbuiforms', []):
            if isinstance(n, dict) and isinstance(n.get('form_id'), int):
                if not isinstance(n.get('reason'), str) or not n['reason'].strip():
                    errors.append(f'non_iced_dbuiforms form_id {n["form_id"]}: missing reason')
                covered_forms.add(n['form_id'])
        missing_forms = sorted(set(db_rows) - covered_forms)
        for fid in missing_forms:
            errors.append(f'dbuiforms.csv row {fid} ({db_rows[fid]}) not accounted for in inventory')

    return errors


def render_markdown(inventory_path=DEFAULT_INVENTORY, dbuiforms_path=DEFAULT_DBUIFORMS):
    """Render docs/progress/iced-views.md from docs/progress/iced-views.json."""
    inv = json.loads(pathlib.Path(inventory_path).read_text(encoding='utf-8'))
    views = inv['views']
    non_iced = inv.get('non_iced_dbuiforms', [])
    db_rows = _load_dbuiforms_rows(dbuiforms_path) if pathlib.Path(dbuiforms_path).is_file() else {}

    total = len(views)
    with_ms = sum(1 for v in views if v.get('milestone'))
    excluded = total - with_ms
    with_golden = sum(1 for v in views if v.get('golden'))

    lines = [
        '# Iced UI View Inventory',
        '',
        'Source of truth: [`docs/progress/iced-views.json`](iced-views.json). '
        'Verified by `python3 -I tools/iced_view_coverage.py --check`.',
        '',
        f'- **Total reachable iced views**: {total}',
        f'- **Covered by live parity milestone**: {with_ms}',
        f'- **Explicitly excluded (with reason)**: {excluded}',
        f'- **Backed by snapshot golden**: {with_golden}/{total}',
        f'- **`dbuiforms.csv` forms audited**: {len(db_rows)}/{len(db_rows)}',
        '',
        '## Reachable Views',
        '',
        '| id | screen | form | view | milestone | golden | simulator_test | exclusion / notes |',
        '|---|---|---|---|---|---|---|---|',
    ]
    for v in views:
        form = str(v['form_id']) if v.get('form_id') is not None else '—'
        if v.get('milestone'):
            ms = f'`{v["exercise"]}:{v["milestone"]}`'
        else:
            ms = '—'
        if v.get('extra_milestones'):
            extras = ', '.join(f'`{e["exercise"]}:{e["milestone"]}`' for e in v['extra_milestones'])
            ms += f' (+ {extras})'
        golden = f'`{v["golden"]}`' if v.get('golden') else '—'
        sim = f'`{v["simulator_test"]}`'
        note = v.get('exclusion_reason') or v.get('golden_exclusion_reason') or ''
        lines.append(f'| `{v["id"]}` | `{v["screen"]}` | {form} | {v["view"]} | {ms} | {golden} | {sim} | {note} |')

    if non_iced:
        lines += [
            '',
            '## Non-Iced `dbuiforms.csv` Forms',
            '',
            '| form_id | dbuiforms id | reason |',
            '|---|---|---|',
        ]
        for n in non_iced:
            lines.append(f'| {n["form_id"]} | `{n["id"]}` | {n["reason"]} |')

    return '\n'.join(lines) + '\n'


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--inventory', type=pathlib.Path, default=DEFAULT_INVENTORY)
    ap.add_argument('--check', action='store_true', help='verify inventory coverage and exit non-zero on failure')
    ap.add_argument('--render-md', action='store_true', help='regenerate docs/progress/iced-views.md from JSON')
    args = ap.parse_args(argv)

    if args.render_md:
        md = render_markdown(args.inventory)
        DEFAULT_MARKDOWN.write_text(md, encoding='utf-8')
        print(f'Wrote {DEFAULT_MARKDOWN}')
        if not args.check:
            return 0

    errors = check_coverage(inventory_path=args.inventory)
    if errors:
        print(f'ICED VIEW COVERAGE FAIL ({len(errors)} error(s)):', file=sys.stderr)
        for e in errors:
            print(f'  - {e}', file=sys.stderr)
        return 1

    inv = json.loads(args.inventory.read_text(encoding='utf-8'))
    views = inv['views']
    covered = sum(1 for v in views if v.get('milestone'))
    excluded = len(views) - covered
    goldens = sum(1 for v in views if v.get('golden'))
    print(f'ICED VIEW COVERAGE PASS: {len(views)} views ({covered} milestone, {excluded} excluded, {goldens} golden)')
    return 0


if __name__ == '__main__':
    sys.exit(main())
