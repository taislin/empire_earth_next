"""Unit tests for tools/iced_view_coverage.py."""

import json
import pathlib
import sys
import tempfile
import unittest

TOOLS_DIR = str(pathlib.Path(__file__).resolve().parent)
if TOOLS_DIR not in sys.path:
    sys.path.insert(0, TOOLS_DIR)

import iced_view_coverage


def _write_fixture_tree(tmp: pathlib.Path, views, expected_milestones, goldens=('main_menu_plain',),
                        tests=('main_menu_tests', 'pixels_plain_and_hovered'), dbuiforms_rows=((12, 'main_menu_screen'),),
                        non_iced=()):
    snaps = tmp / 'snapshots'
    snaps.mkdir()
    for g in goldens:
        (snaps / f'{g}-tiny-skia.sha256').write_text('0' * 64 + '\n', encoding='utf-8')

    ui_dir = tmp / 'iced_ui'
    ui_dir.mkdir()
    mod_name, fn_name = tests
    (ui_dir / f'{mod_name}.rs').write_text(f'#[test]\nfn {fn_name}() {{}}\n', encoding='utf-8')

    db_path = tmp / 'dbuiforms.csv'
    db_lines = ['#eedata dbuiforms', 'row,id,label']
    for fid, name in dbuiforms_rows:
        db_lines.append(f'{fid},{name},{name}')
    db_path.write_text('\n'.join(db_lines) + '\n', encoding='utf-8')

    inv_path = tmp / 'iced-views.json'
    inv_path.write_text(
        json.dumps({'schema_version': 1, 'views': views, 'non_iced_dbuiforms': list(non_iced)}, indent=2),
        encoding='utf-8',
    )
    return dict(
        inventory_path=inv_path,
        expected_milestones=expected_milestones,
        snapshots_dir=snaps,
        iced_ui_dir=ui_dir,
        dbuiforms_path=db_path,
    )


def _valid_view(**overrides):
    base = {
        'id': 'main_menu_default',
        'screen': 'main_menu',
        'form_id': 12,
        'view': 'Main Menu',
        'fixture_reach': 'boot to main menu',
        'milestone': 'main-menu',
        'exercise': 'iced',
        'golden': 'main_menu_plain',
        'simulator_test': 'main_menu_tests::pixels_plain_and_hovered',
        'exclusion_reason': None,
    }
    base.update(overrides)
    return base


class IcedViewCoverageTests(unittest.TestCase):
    def test_real_repo_inventory_passes(self):
        errors = iced_view_coverage.check_coverage()
        self.assertEqual(errors, [], f'Unexpected coverage errors: {errors}')

    def test_missing_milestone_in_expected_fails(self):
        with tempfile.TemporaryDirectory() as td:
            kw = _write_fixture_tree(
                pathlib.Path(td),
                views=[_valid_view(milestone='nonexistent-milestone')],
                expected_milestones={'iced': ('main-menu',)},
            )
            errors = iced_view_coverage.check_coverage(**kw)
            self.assertTrue(any('not found in EXPECTED_MILESTONES' in e for e in errors), errors)

    def test_unreasoned_milestone_exclusion_fails(self):
        with tempfile.TemporaryDirectory() as td:
            kw = _write_fixture_tree(
                pathlib.Path(td),
                views=[_valid_view(milestone=None, exercise=None, exclusion_reason='   ')],
                expected_milestones={'iced': ()},
            )
            errors = iced_view_coverage.check_coverage(**kw)
            self.assertTrue(any('exclusion_reason' in e for e in errors), errors)

    def test_missing_golden_on_disk_fails(self):
        with tempfile.TemporaryDirectory() as td:
            kw = _write_fixture_tree(
                pathlib.Path(td),
                views=[_valid_view(golden='does_not_exist')],
                expected_milestones={'iced': ('main-menu',)},
            )
            errors = iced_view_coverage.check_coverage(**kw)
            self.assertTrue(any('golden snapshot missing on disk' in e for e in errors), errors)

    def test_unreasoned_golden_exclusion_fails(self):
        with tempfile.TemporaryDirectory() as td:
            kw = _write_fixture_tree(
                pathlib.Path(td),
                views=[_valid_view(golden=None)],
                expected_milestones={'iced': ('main-menu',)},
            )
            errors = iced_view_coverage.check_coverage(**kw)
            self.assertTrue(any('golden_exclusion_reason' in e for e in errors), errors)

    def test_missing_simulator_test_fails(self):
        with tempfile.TemporaryDirectory() as td:
            kw = _write_fixture_tree(
                pathlib.Path(td),
                views=[_valid_view(simulator_test='main_menu_tests::missing_test_fn')],
                expected_milestones={'iced': ('main-menu',)},
            )
            errors = iced_view_coverage.check_coverage(**kw)
            self.assertTrue(any('simulator_test function' in e for e in errors), errors)

    def test_orphan_expected_milestone_fails(self):
        with tempfile.TemporaryDirectory() as td:
            kw = _write_fixture_tree(
                pathlib.Path(td),
                views=[_valid_view()],
                expected_milestones={'iced': ('main-menu', 'orphan-milestone')},
            )
            errors = iced_view_coverage.check_coverage(**kw)
            self.assertTrue(any('orphan milestone' in e and 'orphan-milestone' in e for e in errors), errors)

    def test_missing_dbuiforms_row_fails(self):
        with tempfile.TemporaryDirectory() as td:
            kw = _write_fixture_tree(
                pathlib.Path(td),
                views=[_valid_view()],
                expected_milestones={'iced': ('main-menu',)},
                dbuiforms_rows=((12, 'main_menu_screen'), (99, 'untracked_form')),
            )
            errors = iced_view_coverage.check_coverage(**kw)
            self.assertTrue(any('dbuiforms.csv row 99' in e for e in errors), errors)

    def test_duplicate_view_id_fails(self):
        with tempfile.TemporaryDirectory() as td:
            kw = _write_fixture_tree(
                pathlib.Path(td),
                views=[_valid_view(), _valid_view()],
                expected_milestones={'iced': ('main-menu',)},
            )
            errors = iced_view_coverage.check_coverage(**kw)
            self.assertTrue(any('duplicate view id' in e for e in errors), errors)

    def test_enum_variants_reads_unit_tuple_and_struct_variants(self):
        src = '''pub enum Other { A }
#[derive(Clone)]
pub enum WonDialog {
    /// a doc
    DirectConnect(DirectConnectDialog),
    Name {
        text: String,
        inner: Vec<(u8, u8)>,
    },
    #[default]
    None,
    Summary = 0,
}
'''
        self.assertEqual(iced_view_coverage._enum_variants(src, 'WonDialog'), ['DirectConnect', 'Name', 'None', 'Summary'])
        self.assertIsNone(iced_view_coverage._enum_variants(src, 'Missing'))

    def test_real_code_views_cover_the_screens_and_their_tabs(self):
        keys, errors = iced_view_coverage.derive_code_views()
        self.assertEqual(errors, [])
        for key in ('screen:Hud', 'screen:CivName', 'editor_tab:Units', 'editor_tab:Elevation', 'trigger_sub:Objects',
                    'players_page:Ai', 'post_game_tab:Misc', 'civ_dialog:Load', 'intro_page:History',
                    'won_sub_view:Login', 'won_browser_page:News', 'won_browser_page:Help',
                    'staging_tab:TeamChat', 'dialog_mode:Password', 'file_picker:InGameLoad', 'settings_variant:InGame', 'hud_state:building'):
            self.assertIn(key, keys)

    def _repo_inventory(self, edit):
        inv = json.loads(iced_view_coverage.DEFAULT_INVENTORY.read_text(encoding='utf-8'))
        edit(inv['views'])
        td = tempfile.TemporaryDirectory()
        self.addCleanup(td.cleanup)
        path = pathlib.Path(td.name) / 'iced-views.json'
        path.write_text(json.dumps(inv), encoding='utf-8')
        return iced_view_coverage.check_coverage(inventory_path=path)

    def test_a_code_view_without_an_inventory_view_fails(self):
        def drop(views):
            views[:] = [v for v in views if v['id'] != 'editor_units_tab']
        errors = self._repo_inventory(drop)
        self.assertTrue(any("code view 'editor_tab:Units' has no inventory view" in e for e in errors), errors)

    def test_a_stale_code_name_fails(self):
        def stale(views):
            views[0]['code'] = ['screen:NoSuchScreen']
        errors = self._repo_inventory(stale)
        self.assertTrue(any("'screen:NoSuchScreen' is no variant" in e for e in errors), errors)

    def test_a_view_without_code_names_fails(self):
        def bare(views):
            views[0].pop('code')
        errors = self._repo_inventory(bare)
        self.assertTrue(any('"code" must be a non-empty list' in e for e in errors), errors)

    def _repo_inventory_whole(self, edit):
        inv = json.loads(iced_view_coverage.DEFAULT_INVENTORY.read_text(encoding='utf-8'))
        edit(inv)
        td = tempfile.TemporaryDirectory()
        self.addCleanup(td.cleanup)
        path = pathlib.Path(td.name) / 'iced-views.json'
        path.write_text(json.dumps(inv), encoding='utf-8')
        return iced_view_coverage.check_coverage(inventory_path=path)

    def test_a_view_not_in_the_original_is_gone_and_has_its_evidence(self):
        self.assertTrue(any(n['id'] == 'won_dialog_lobby_options_chat'
                            for n in json.loads(iced_view_coverage.DEFAULT_INVENTORY.read_text(
                                encoding='utf-8'))['not_in_original']))

        def still_a_view(inv):
            inv['not_in_original'].append(dict(id='editor_units_tab', view='v', evidence='e', removed='r'))
        errors = self._repo_inventory_whole(still_a_view)
        self.assertTrue(any('not_in_original editor_units_tab: still an inventory view' in e for e in errors), errors)

        def no_evidence(inv):
            inv['not_in_original'][0]['evidence'] = ''
        errors = self._repo_inventory_whole(no_evidence)
        self.assertTrue(any('needs an id, a view, the evidence' in e for e in errors), errors)
        self.assertIn('## Not In The Original (removed)', iced_view_coverage.render_markdown())

    def test_deferred_is_not_a_reason(self):
        for reason in ('Deferred: tracked for next coverage wave', 'verified via Simulator golden',
                       'Covered by unit/Simulator tests and pixel golden'):
            def defer(views, reason=reason):
                v = next(v for v in views if v['id'] == 'editor_units_tab')
                v.update(milestone=None, exercise=None, exclusion_reason=reason)
            errors = self._repo_inventory(defer)
            self.assertTrue(any('is not a reason the fixture cannot reach it' in e for e in errors), (reason, errors))



if __name__ == '__main__':
    unittest.main()
