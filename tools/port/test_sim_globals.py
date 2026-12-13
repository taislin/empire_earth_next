"""Run directly with python -I tools/port/test_sim_globals.py."""
from contextlib import redirect_stdout
import io
import json
from pathlib import Path
import runpy
import subprocess
import tempfile
import tomllib
import unittest

sim = runpy.run_path(str(Path(__file__).with_name('sim_globals.py')))
SRC = 'crates/ee_sim/src/'


def rows(text, **extra):
    files = [('lib.rs', text), *extra.items()]
    return sim['census']((SRC + path, body) for path, body in files)


class CensusTests(unittest.TestCase):
    def test_workspace_global_storage(self):
        # Keep the absolute limit even when the PR base predates the cleanup.
        # Remove the exception once the remaining test callers pass an owner.
        sites = sim['census'](sim['sources'](sim['ROOT']))
        for site in sites:
            if site['category'] in ('mutable', 'ambiguous'):
                self.assertEqual((site['scope'], site['path'], site['name'], site['type'], site['category']),
                                 ('test', SRC + 'world/game_hooks.rs', 'TEST_WORLD', 'WorldAccess', 'mutable'),
                                 site)

    def test_legacy_combat_folders_hold_mutable_batches(self):
        sites = rows('', **{'combat/capture_fold.rs': 'static FOLDERS: [Folder; 6] = init();'})
        prod = sim['summarize'](sites)['production']
        self.assertEqual(prod['mutable'], 1)
        self.assertEqual(prod['mutex'], 1)

    def test_reviewed_tables_do_not_hide_added_storage(self):
        sites = rows('', **{'world/game_hooks.rs': """
            use std::sync::Mutex as Guard;
            struct Nested { values: Guard<Vec<u32>> }
            struct GameHooks { callback: fn(&AtomicBool), data: [Nested; 6] }
            static HOOKS: OnceLock<(GameHooks, bool)> = x;
        """})
        self.assertEqual(sites[0]['category'], 'mutable')
        self.assertEqual(sites[0]['tags'], ['mutex', 'wrapped'])

    def test_single_count_per_declaration(self):
        sites = rows("""
            pub(crate) static ONE
                : std::sync::OnceLock<
                    Option<std::sync::Mutex<[std::sync::atomic::AtomicBool; 8]>>
                 > = OnceLock::new();
            fn f() { static TWO: RwLock<X> = foo(); }
            static mut THREE: u32 = 5;
            static FOUR: LazyLock<Mutex<u32>> = LazyLock::new(|| Mutex::new(42));
        """)
        self.assertEqual([(s['name'], s['line']) for s in sites],
                         [('ONE', 2), ('TWO', 6), ('THREE', 7), ('FOUR', 8)])
        prod = sim['summarize'](sites)['production']
        self.assertEqual(prod['mutable'], 4)
        self.assertEqual(prod['mutex'], 2)
        self.assertEqual(prod['atomic'], 1)
        self.assertEqual(prod['static_mut'], 1)
        self.assertEqual(prod['rwlock'], 1)
        self.assertEqual(prod['once'], 0)

    def test_comments_literals_and_lifetimes(self):
        sites = rows(r"""
        // static LINE: AtomicU64 = 0;
        /* /* static BLOCK: Mutex<i32> = 0; */ static BLOCK2: i32 = 0; */
        fn f() -> &'static std::sync::Mutex<X> {
            let s = br##"hello"# static RAW: Mutex = x; {"##;
            let c = '}'; let d = '\''; let s = "quote \" static TEXT: Mutex = x;";
            static REAL /* } */ : Mutex<X> = x;
            &REAL
        }""")
        self.assertEqual([(s['name'], s['line']) for s in sites], [('REAL', 7)])

    def test_thread_local_groups_and_inline_tests(self):
        sites = rows("""
            #[cfg(test)] #[allow(unused)]
            mod abc { thread_local! { static A: Cell<i32> = const { Cell::new(1) }; } }
            std::thread_local! (
                static B: [RefCell<u32>; 3] = x;
                #[cfg(test)] pub static C: u64 = y;
            );
            #[cfg(not(test))] static D: AtomicPtr<X> = x;
            #[cfg(all(unix, test))] fn foo() { static E: Mutex<X> = x; }
            #[cfg(any(test, feature="x"))] static F: AtomicU32 = x;
            #[test] fn other() { static G: Cell<u64> = x; }
            mod bar { #![cfg(test)] static H: Mutex<X> = x; }
            static I: u64 = 0;
        """)
        self.assertEqual([s['name'] for s in sites if s['scope'] == 'test'], list('ACEGH'))
        self.assertEqual([s['name'] for s in sites if 'thread_local' in s['tags']], list('ABC'))
        self.assertEqual(sites[-1]['category'], 'immutable')

    def test_world_fixture_is_only_a_dev_dependency(self):
        fixture = rows("""
            #[cfg(any(test, feature = "test-world"))]
            thread_local! { static FIXTURE: Fixture = build(); }
            #[cfg(any(test, feature = "test_profile"))]
            thread_local! { static PROFILE: Cell<u32> = init(); }
            #[cfg(any(test, feature = "test-world", windows))]
            static MIXED: AtomicBool = init();
        """)
        self.assertEqual([s['scope'] for s in fixture], ['test', 'production', 'production'])
        self.assertEqual(sim['summarize'](fixture)['test']['mutable'], 1)

        # Check every workspace manifest for accidental activation by normal
        # dependencies, feature forwarding, platform overrides or defaults.
        owners = set()
        root = sim['ROOT']
        for path in [root / 'Cargo.toml', *root.glob('crates/*/Cargo.toml')]:
            manifest = tomllib.loads(path.read_text(encoding='utf-8'))
            if path.parent.name == 'ee_sim':
                self.assertEqual(manifest['features'].pop('test-world'), [])
            support = manifest.get('dev-dependencies', {}).get('ee_sim', {})
            if isinstance(support, dict) and 'test-world' in support.get('features', []):
                owners.add(path.parent.name)
                support['features'].remove('test-world')
            self.assertNotIn('test-world', json.dumps(manifest), str(path))
        self.assertEqual(owners, {'ee_game', 'ee_render'})

    def test_tests_and_out_of_line_modules(self):
        decl = "static SLOT: AtomicU32 = 0;"
        sites = rows("""
            #[cfg(test)] mod replay;
            #[path = "other.rs"] #[cfg(test)] mod check;
            #[cfg(test)] #[path = "custom.rs"] mod unit;
        """, **{p: decl for p in ['replay.rs', 'other.rs', 'custom.rs', 'tests/x.rs', 'abc_tests.rs',
                                   'tests.rs', 'normal.rs']}, **{'disabled.rs': '#![cfg(test)]\n' + decl})
        self.assertEqual([s['path'] for s in sites if s['scope'] == 'production'], [SRC + 'normal.rs'])

    def test_nested_and_shared_modules(self):
        sites = rows("""
            #[cfg(test)] mod helpers;
            #[cfg(test)] #[path = "common.rs"] mod test_common;
            #[cfg(not(test))] mod common;
        """, **{'helpers/mod.rs': 'pub mod details;',
                'helpers/details.rs': 'static TEST: AtomicBool = x;',
                'common.rs': 'static COMMON: Mutex<X> = x;'})
        self.assertEqual([(s['name'], s['scope']) for s in sites],
                         [('COMMON', 'production'), ('TEST', 'test')])

    def test_registration_and_unknown_payloads(self):
        sites = rows("""
            type Callback = fn(&Mutex<X>, &AtomicBool) -> bool;
            static TABLE: OnceLock<Callback> = OnceLock::new();
            static SWITCH: std::sync::OnceLock<bool> = OnceLock::new();
            static GLOBAL: OnceLock<Opaque> = OnceLock::new();
            static OTHER: Handle = handle();
            static TUPLE: (fn(&Mutex<X>), RwLock<u8>) = x;
            static THING: OnceLock<Arc<UnsafeCell<u32>>> = x;
        """)
        self.assertEqual([s['category'] for s in sites],
                         ['once', 'once', 'ambiguous', 'ambiguous', 'mutable', 'mutable'])
        self.assertEqual(sites[-2]['tags'], ['rwlock'])

    def test_aliases_and_reviewed_wrappers(self):
        sites = rows("""
            use std::sync::Mutex as Guard;
            type Locked = Guard<X>;
            static A: OnceLock<Locked> = x;
            static B: Registry<c_void> = x;
        """, **{'units/ffi.rs': 'static R: Registry<c_void> = Registry::new();',
                'app/capture.rs': 'static FILTER: Filters = x;'})
        self.assertEqual({s['name']: s['category'] for s in sites},
                         {'A': 'mutable', 'B': 'ambiguous', 'R': 'mutable', 'FILTER': 'mutable'})
        self.assertEqual(sum('reviewed' in s['tags'] for s in sites), 2)

    def test_git_ratchet_includes_untracked_and_shows_evidence(self):
        with tempfile.TemporaryDirectory() as d:
            root = Path(d)
            src = root / SRC
            src.mkdir(parents=True)
            (src / 'lib.rs').write_text('static N: AtomicU8 = zero();')
            for cmd in (['init', '-q'], ['add', '.'],
                        ['-c', 'user.name=Test', '-c', 'user.email=t@example.com',
                         'commit', '-qm', 'baseline']):
                subprocess.run(['git', *cmd], cwd=root, check=True)
            out = root / 'report.json'
            log = io.StringIO()
            with redirect_stdout(log):
                for decl, expected in [
                    ('#[cfg(test)] static A: Mutex<X> = x;', 0),
                    ('static A: OnceLock<u64> = x;', 0),
                    ('static A: OnceLock<Unknown> = x;', 1),
                    ('static A: AtomicBool = x;', 1),
                ]:
                    (src / 'extra file.rs').write_text(decl)
                    args = ['--ratchet', 'HEAD', '--list', '--files', '--json', str(out)]
                    self.assertEqual(sim['main'](args, root), expected)
            self.assertIn('extra file.rs:1 production mutable', log.getvalue())
            self.assertIn('lib.rs production mutable=1', log.getvalue())
            self.assertIn('+ ' + SRC + 'extra file.rs:1 mutable A: AtomicBool', log.getvalue())
            report = json.loads(out.read_text())
            self.assertEqual(report['counts']['production']['mutable'], 2)
            self.assertEqual(len(report['sites']), 2)


if __name__ == '__main__':
    unittest.main()
