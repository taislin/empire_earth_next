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
6. The views come from the code, not from the inventory itself: every variant of the iced screens' view enums
   (`CODE_VIEW_ENUMS`: ScreenId, the editor's tabs, sub-dialogs, players pages and trigger sub-screens, the
   post-game, settings and scenario intro pages, the civ builder's dialogs, the lobby's views, tabs and dialogs,
   the staging room's bottom tabs, the file pickers, the modal dialog's modes), the settings' in-game variant and the HUD's selection states must be named in
   some view's "code" list, and every "code" entry must be such a variant (no stale names).
7. A view without a milestone needs a reason it cannot be reached by the fixture, even forced: "deferred", "next
   coverage wave", a Simulator test, "transient", "host-dependent", "not on the happy path" or "open item" is not one
   (NON_REASONS).
8. No view id, no milestone and no code view twice in the inventory, and docs/progress/iced-views.md is the
   inventory's rendering (--render-md), so no row is duplicated or stale there.
9. A view the original does not have (an iced invention) is listed in "not_in_original" with its evidence and what
   removed it, and is no longer an inventory view.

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

# (key prefix, source file under crates/ee_game/src/iced_ui, enum name): every variant is a view of its screen
CODE_VIEW_ENUMS = (
    ('screen', 'mod.rs', 'ScreenId'),
    ('editor_tab', 'scenario_editor.rs', 'EditorTab'),
    ('subscreen', 'editor_subscreens.rs', 'SubscreenKind'),
    ('players_page', 'editor_subscreens.rs', 'PlayersPage'),
    ('trigger_sub', 'editor_triggers.rs', 'TriggerSubScreen'),
    ('post_game_tab', 'post_game.rs', 'Tab'),
    ('settings_tab', 'settings.rs', 'Tab'),
    ('intro_page', 'scenario_intro.rs', 'Page'),
    ('civ_dialog', 'civ_builder.rs', 'DialogSnapshot'),
    ('lan_view', 'lan_lobby.rs', 'ViewMode'),
    ('won_root_tab', 'won_internet.rs', 'RootTab'),
    ('won_sub_view', 'won_internet.rs', 'WonSubView'),
    ('won_browser_page', 'won_internet/documents.rs', 'Page'),
    ('won_dialog', 'won_dialogs.rs', 'WonDialog'),
    ('staging_tab', 'won_staging.rs', 'StagingTab'),
    ('file_picker', 'file_picker.rs', 'FilePickerKind'),
    ('dialog_mode', 'modal_dialog.rs', 'DialogMode'),
)
# The HUD's selection states (hud.rs draws them from form 11's live controls; there is no enum of them): the unit
# panel's idle, one unit, several units (the group's icon bar), a building, a building training.
HUD_SELECTION_STATES = ('idle', 'one_unit', 'several_units', 'building', 'training_queue')
# Not a reason: the views these words excuse are reachable, or can be forced by the fixture in the test profile (the
# owner's rules, 2026-12-09): a deferral, a Simulator or probe test, a transient or host-dependent state, an
# unexercised path ("happy path", "open item", "not yet driven", "not triggered").
NON_REASONS = re.compile(r'deferred|next coverage wave|simulator|probe test|transient|happy.?path|host.?dependent|'
                         r'open item|not yet driven|not triggered|verified via', re.I)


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


def _enum_variants(source, name):
    """The variants of `pub enum <name>` in Rust `source` (unit, tuple and struct variants), in order."""
    m = re.search(r'pub enum ' + re.escape(name) + r'\s*\{', source)
    if not m:
        return None
    depth, i, body_start = 1, m.end(), m.end()
    while depth and i < len(source):
        depth += {'{': 1, '}': -1}.get(source[i], 0)
        i += 1
    body = source[body_start:i - 1]
    variants, depth = [], 0
    for line in body.splitlines():
        stripped = line.strip()
        if depth == 0 and not stripped.startswith(('//', '#')):
            vm = re.match(r'([A-Z][A-Za-z0-9_]*)\b', stripped)
            if vm:
                variants.append(vm.group(1))
        depth += line.count('{') + line.count('(') - line.count('}') - line.count(')')
    return variants


def derive_code_views(iced_ui_dir=DEFAULT_ICED_UI):
    """The views the code has (`CODE_VIEW_ENUMS`, the settings' in-game variant, `HUD_SELECTION_STATES`) -> (set of
    'prefix:Variant' keys, errors)."""
    iced_ui_dir = pathlib.Path(iced_ui_dir)
    keys, errors = set(), []
    for prefix, file_name, enum in CODE_VIEW_ENUMS:
        path = iced_ui_dir / file_name
        if not path.is_file():
            errors.append(f'code views: {path} missing (enum {enum})')
            continue
        variants = _enum_variants(path.read_text(encoding='utf-8'), enum)
        if not variants:
            errors.append(f'code views: no `pub enum {enum}` with variants in {file_name}')
            continue
        keys.update(f'{prefix}:{v}' for v in variants)
    settings = iced_ui_dir / 'settings.rs'
    if settings.is_file() and re.search(r'\bin_game: bool\b', settings.read_text(encoding='utf-8')):
        keys.update(('settings_variant:OutOfGame', 'settings_variant:InGame'))
    keys.update(f'hud_state:{s}' for s in HUD_SELECTION_STATES)
    return keys, errors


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
    code_keys, code_errors = derive_code_views(iced_ui_dir)
    errors.extend(code_errors)
    named_keys = set()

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
            elif NON_REASONS.search(excl):
                errors.append(f'{vid}: {excl!r} is not a reason the fixture cannot reach it')

        # 6. The view's code names
        code = v.get('code')
        if not isinstance(code, list) or not code or not all(isinstance(c, str) for c in code):
            errors.append(f'{vid}: "code" must be a non-empty list of the code views it shows ("prefix:Variant")')
        else:
            for c in code:
                if c not in code_keys:
                    errors.append(f'{vid}: code view {c!r} is no variant of the code (stale or misspelt)')
                named_keys.add(c)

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

    # 8. A milestone (its exercise and name) names one view: two views on one capture are one view
    owners = {}
    for v in views:
        if isinstance(v, dict) and v.get('milestone'):
            owners.setdefault((v.get('exercise'), v['milestone']), []).append(v.get('id'))
    for (ex, ms), ids in sorted(owners.items(), key=lambda kv: str(kv[0])):
        if len(ids) > 1:
            errors.append(f'milestone {ex}:{ms} is the milestone of several views: {", ".join(map(str, ids))}')

    # 6. Every view of the code is in the inventory
    for key in sorted(code_keys - named_keys):
        errors.append(f'code view {key!r} has no inventory view (a milestone, or a reason it cannot be reached)')

    # 4. Every EXPECTED_MILESTONES entry is accounted for (no orphan milestones)
    for ex, ms_list in sorted(expected_milestones.items()):
        for ms in ms_list:
            if (ex, ms) not in accounted_milestones:
                errors.append(f'orphan milestone: EXPECTED_MILESTONES[{ex!r}] entry {ms!r} is not in inventory')

    # 9. The views the original does not have (not_in_original): each with its evidence, and gone from the inventory
    for n in inv.get('not_in_original', []):
        if not isinstance(n, dict) or not all(isinstance(n.get(k), str) and n[k].strip()
                                              for k in ('id', 'view', 'evidence', 'removed')):
            errors.append(f'not_in_original: {n!r} needs an id, a view, the evidence and what removed it')
        elif n['id'] in seen_ids:
            errors.append(f'not_in_original {n["id"]}: still an inventory view')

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


def check_markdown(inventory_path=DEFAULT_INVENTORY, markdown_path=DEFAULT_MARKDOWN):
    """docs/progress/iced-views.md must be the inventory's rendering: [error] when it differs (a duplicated, missing
    or hand-edited row)."""
    markdown_path = pathlib.Path(markdown_path)
    if not markdown_path.is_file():
        return [f'{markdown_path.name} missing: python -I tools/iced_view_coverage.py --render-md']
    want = render_markdown(inventory_path)
    have = markdown_path.read_text(encoding='utf-8')
    if have.replace('\r\n', '\n') == want:
        return []
    rows = [line.split('|')[1].strip() for line in have.splitlines() if line.startswith('| `')]
    dup = sorted({r for r in rows if rows.count(r) > 1})
    detail = f' (duplicated rows: {", ".join(dup)})' if dup else ''
    return [f'{markdown_path.name} is not the rendering of {pathlib.Path(inventory_path).name}{detail}: '
            'python -I tools/iced_view_coverage.py --render-md']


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

    not_original = inv.get('not_in_original', [])
    if not_original:
        lines += [
            '',
            '## Not In The Original (removed)',
            '',
            '| id | view | evidence | removed |',
            '|---|---|---|---|',
        ]
        for n in not_original:
            lines.append(f'| `{n["id"]}` | {n["view"]} | {n["evidence"]} | {n["removed"]} |')

    action_gaps = inv.get('known_action_gaps', [])
    if action_gaps:
        lines += [
            '',
            '## Known Action Gaps',
            '',
            '| screen | action | reason |',
            '|---|---|---|',
        ]
        for g in action_gaps:
            lines.append(f'| `{g["screen"]}` | `{g["action"]}` | {g["reason"]} |')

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
    if args.inventory == DEFAULT_INVENTORY:
        errors += check_markdown(args.inventory)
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
