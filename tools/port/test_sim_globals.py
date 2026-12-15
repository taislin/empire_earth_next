"""Run directly with python -I tools/port/test_sim_globals.py."""
from contextlib import redirect_stdout
import io
import json
import re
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
    def test_trait_services_and_declaration_specific_physics_models(self):
        sites = rows('', **{'units/player.rs': """
            static PLAYER_HOST: std::sync::OnceLock<&'static dyn PlayerServices> = init();
            static OTHER: std::sync::OnceLock<&'static dyn PlayerServices> = init();
        """, 'units/pm.rs': """
            static MODELS: [Kind; 12] = init();
            static EXTRA: [Kind; 12] = init();
            static LOCK: Mutex<[Kind; 12]> = init();
        """})
        self.assertEqual({s['name']: s['category'] for s in sites}, {
            'PLAYER_HOST': 'service', 'OTHER': 'service', 'MODELS': 'immutable',
            'EXTRA': 'ambiguous', 'LOCK': 'mutable',
        })

    def test_simulation_has_no_workspace_host_dependency(self):
        # Cargo resolves renamed and inherited dependencies. Inspect all platform
        # declarations, including build scripts, without fetching dependencies.
        packages = json.loads(subprocess.check_output(
            ['cargo', 'metadata', '--format-version=1', '--no-deps', '--offline'],
            cwd=sim['ROOT'], text=True, encoding='utf-8'))['packages']
        graph = {p['name']: p['dependencies'] for p in packages}
        pending = [('ee_sim',)]
        seen = set()
        while pending:
            path = pending.pop()
            if path[-1] in seen:
                continue
            seen.add(path[-1])
            for edge in graph[path[-1]]:
                target = edge['name']
                if target not in graph or edge['kind'] == 'dev':
                    continue
                chain = (*path, target)
                self.assertFalse(target in {'ee_game', 'ee_render', 'ee_audio', 'ee_iced', 'ee_net'}
                                 or target.startswith(('ee_net_', 'ee_won_')), ' -> '.join(chain))
                pending.append(chain)

    def test_workspace_global_storage(self):
        # Keep the absolute limit even when the PR base predates the cleanup.
        # Remove the exception once the remaining test callers pass an owner.
        sites = sim['census'](sim['sources'](sim['ROOT']))
        for site in sites:
            if site['scope'] == 'production':
                self.assertNotIn(site['category'], ('once', 'environment', 'registration', 'shutdown', 'wall_clock', 'process_exit'), site)
            if site['category'] == 'service' and site['scope'] == 'production':
                self.assertEqual((site['path'], site['name']), (SRC + 'world/game_hooks.rs', 'HOOKS'), site)
            if site['category'] in ('mutable', 'ambiguous'):
                self.assertEqual((site['scope'], site['path'], site['name'], site['type'], site['category']),
                                 ('test', SRC + 'world/game_hooks.rs', 'TEST_WORLD', 'WorldAccess', 'mutable'),
                                 site)

    def test_process_input_calls_exclude_comments_and_test_helpers(self):
        sites = rows('''
            fn read() { std::env::var_os("A"); game_hooks::is_installed(); }
            fn poll() { ee_base::time::ee_time_get(); active.then(std::time::Instant::now); ee_util_shutdown_in_progress(); }
            fn fail() { std::process::exit(3); }
            // std::env::vars()
            #[cfg(test)]
            fn helper() { std::env::var("B"); }
        ''')
        counts = sim['summarize'](sites)
        self.assertEqual(counts['production']['process_exit'], 1)
        self.assertEqual(counts['production']['shutdown'], 1)
        self.assertEqual(counts['production']['wall_clock'], 2)
        self.assertEqual(counts['production']['environment'], 1)
        self.assertEqual(counts['production']['registration'], 1)
        self.assertEqual(counts['test']['environment'], 1)

    def test_remaining_registry_cannot_gain_services(self):
        # The count of OnceLock declarations cannot see an extra callback or
        # another resource getter hidden behind the existing trait object.
        code = sim['clean']((sim['ROOT'] / SRC / 'world/game_hooks.rs').read_text())
        def members(decl, pattern):
            match = re.search(decl, code)
            if not match:
                return set()
            start = match.end() - 1
            end = sim['end_of'](code, start, '')
            return set(re.findall(pattern, code[start + 1:end - 1]))

        hooks = members(r'\bstruct\s+GameHooks\b[^{;]*\{', r'\b(\w+)\s*:(?!:)')
        owner = members(r'\btrait\s+GameWorld\b[^{;]*\{', r'\bfn\s+(\w+)')
        self.assertFalse(hooks - {'world'}, hooks)
        self.assertFalse(owner - {'read', 'write'}, owner)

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
                         ['service', 'once', 'ambiguous', 'ambiguous', 'mutable', 'mutable'])
        self.assertEqual(sites[-2]['tags'], ['rwlock'])

    def test_only_callback_tables_are_immutable(self):
        sites = rows("""
            struct Services {
                pub apply: fn(Command<'_>),
                pub zoom: fn() -> f32,
                pub progress: fn() -> (u32, u32),
            }
            struct Mixed { pub apply: fn(), pub state: Opaque }
            struct Locked { pub zoom: fn() -> f32, pub state: Mutex<u32> }
            static A: OnceLock<Services> = x;
            static B: OnceLock<Mixed> = x;
            static C: OnceLock<Locked> = x;
        """)
        self.assertEqual([s['category'] for s in sites], ['service', 'ambiguous', 'mutable'])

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
                    ('static A: OnceLock<u64> = x;', 1),
                    ('static A: [u32; 1] = [1];', 0),
                    ('static A: OnceLock<fn()> = x;', 1),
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
