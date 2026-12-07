"""TEST ONLY: the Windows live-game driver over the game's own UI fixture: the gates' path (tools/gates.sh).

It reads nothing from the game's memory and hooks no symbol or import: no record layout (layout.json), no mangled
name, no debugger. The game is the test-profile exe started directly with EE_TEST_UI (EETestFixture.cpp: ui-state.txt
with the form stack, the controls and the game telemetry; test.command; frame.request -> frame.bmp); the game log
(Logs/game-*.log, EE-GAME lines) is the second source. The harness clock is the game's own (EE_TEST_TIME_FACTOR ->
PlatSimSetTimeFactor), the seed PlatSim's (EE_TEST_SEED), the null 3D device GX's (EE_GX_NULL3D). The exercises are
fixture_driver.py's, shared with posix_game.py.

  python -I tools/harness/fixture_game.py --exercise tour [--play-seconds 120] [--input-check]
  python -I tools/harness/fixture_game.py --exercise ai-game --ai-players 2 --map-size Small --difficulty Hard \\
         --max-game-seconds 600 --time-factor 32 --no-render --seed 2 --pt-rate 40
  python -I tools/harness/fixture_game.py --exercise random-game --play-seconds 20 --scroll-check \\
         --zoom-captures 50 100 200
  options: [--exe EXE] [--data TREE] [--out DIR] [--timeout S] [--config block.key=VALUE ...] [--slot K]

  menu         the main menu reached and its frame captured
  tour         as game_session.py's tour: main menu, the settings form's video/audio/interface tabs and Cancel, single
               player -> random map -> Start; the gameplay frame must be lit and varied (session_exercise's rendering
               check), physics ticks must advance; --play-seconds S plays on (civilization forms cancelled), then the
               play frame and, from 10 s, its mini map are checked; --input-check presses F3 twice through window
               messages and requires the game to pause and resume (telemetry 'comm ... paused'); --box-select then
               box-selects in the game view through the real press, drag and release (fixture_driver.box_select:
               a box, its left half, the right half added with Shift, the box again with a unit deleted just before
               the release); each selected group must equal the original rule over the box's ids; --orders then
               gives orders through the real input path (fixture_driver.orders: citizens right-click a resource
               and a damaged building, plain and with Shift; the Patrol and Attack Ground buttons; a move) and
               judges every unit of each group by the original's rule after the message executed; --scroll-check
               then scrolls the camera by an arrow key and by the screen edge and zooms it by the hot keys and the
               wheel (fixture_driver.scroll_check: each move checked through the fixture's camera telemetry to change
               the camera and keep it on the map; "SCROLL CHECK PASS|FAIL ..."), and --zoom-captures P ... captures
               the game at each zoom percent (as posix_game.py); --cast earthquake,hurricane,volcano,meteor casts
               each calamity as the local player at the camera's focus (--cast-offset tiles east; the fixture's
               cast command, TEST ONLY: straight into the calamity manager) and captures it every --capture-every
               seconds while it lives (fixture_driver.cast_calamities; "CAST <name>: ..." lines)
  random-game  the tour without the settings
  editor       the main menu's Editors, the Scenario Editor (its load, the editor form over its default map: the first
               frame captured and checked), its tabs through real clicks (the Players tab's background must cover
               the game view and the strip right of x 1024, and an epoch list opened and closed must be drawn over;
               the other tabs captured; the map tab's view and panel must reach the right edge: "EDITOR PLAYERS
               PASS", "EDITOR MAP PASS", issue #8), then a scenario built through the fixture's editorstep (a patch
               of Sand - Medium, a citizen, mines through the unit tab's ghosts), its Test (the game view must show
               no sky through the terrain) and Return to Editor (the game must live on: "EDITOR TEST PASS"), then
               the exit without saving (the form's destructor) back to a menu (the fixture's clickevent and
               screenevent commands); then the Campaign Editor from the editors' menu:
               two scenarios added (synthetic ones the run stages in Data/Scenarios, tools/harness/synth_scenario.py
               from the tree's Pacific campaign), the campaign named (the fixture's editnum) and saved, a new
               campaign, the saved one selected and opened again with its two scenarios, then its Back to the menus
               ("CAMPAIGN EDITOR PASS ...")
  ai-game      as game_session.py's ai-game: the lobby set up (the human idles in slot 0, N computers), Start, the
               civilization timer pre-empted, played until the game ends, --max-game-seconds of game time
               (outcome time-cap) or --play-seconds of wall time

Data: --data TREE stages that unified open data tree (tools/open_data.py); else build/open_data/tree (or the tree
EE_HARNESS_OPEN_DATA names, as exe_boot.py), built when missing. The game reads only the open forms (RUST_PLAN D9):
there is no binary tree. The stage is build/fixture_game/stage (the exe and the tree as hard links; the game's data
root is the exe's directory), with a fresh config.yaml holding the run's pins.
Slot: --slot K (else EE_HARNESS_SLOT, which `tools/harness/slot.py run` sets) runs beside other sessions: the stage
build/fixture_game/stage-s<K>, the evidence <time>-s<K>, the mutex EE_TEST_INSTANCE=s<K> and the game's TCP and WON
lobby ports moved by 16 * (K + 1) (EE_TEST_PORT_OFFSET); see slot.py.
Evidence: --out (default build/fixture_game/<time>[-s<K>]): game.log (the game's output), ui/, the frames (<name>.bmp),
rendering.json, samples.json, the game log (game-*.log), summary.json; the last line printed is
"RESULT PASS|FAIL <exercise> ..." (an ai-game adds outcome, final PT and per-player units). Exit 0 on PASS.
"""
import argparse
import json
import os
import pathlib
import shutil
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
import config_yaml
import fixture_driver
import slot as harness_slot
from ai_game import GAME, LOBBY, VISIBLE_SLOTS
from fixture_driver import MAIN, SETTINGS, SINGLE, WINDOWS

STAGE = ROOT / 'build' / 'fixture_game' / 'stage'
EXE = 'EE-AOC.exe' if WINDOWS else 'ee-aoc'


def default_exe():
    for d in ('game-test', 'game'):
        p = ROOT / 'build' / d / EXE
        if p.exists():
            return p
    return ROOT / 'build' / 'game-test' / EXE


def use_slot(a):
    """a.slot (--slot, else EE_HARNESS_SLOT) -> this run's stage (STAGE) and default evidence directory (a.out)."""
    global STAGE
    a.slot = harness_slot.current(a.slot)
    STAGE = ROOT / 'build' / 'fixture_game' / ('stage' + harness_slot.suffix(a.slot))
    if a.out is None:
        a.out = str(ROOT / 'build' / a.out_kind / (time.strftime('%Y%m%d-%H%M%S') + harness_slot.suffix(a.slot)))
    if a.slot is not None:
        print(f'slot: {a.slot} (stage {STAGE.name}, mutex {harness_slot.instance_name(a.slot)}, port offset '
              f'{harness_slot.port_offset(a.slot)})', flush=True)


def data_tree(a):
    """The unified data tree the run stages (--data, else exe_boot.data_tree: build/open_data/tree)."""
    if a.data:
        tree = pathlib.Path(a.data).resolve()
        if not (tree / 'Data').is_dir():
            raise SystemExit(f'{tree} is not a data tree (no Data folder)')
        return tree
    import exe_boot
    return exe_boot.data_tree()


def stage(a, tree):
    """build/fixture_game/stage: the exe and the data tree (exe_boot.stage_tree: hard links, the folders the game
    writes into copied) and a fresh config.yaml with the run's pins."""
    import exe_boot
    if STAGE.resolve().parent != (ROOT / 'build' / 'fixture_game').resolve():
        raise ValueError('the stage must stay inside build/fixture_game')
    if STAGE.exists():
        shutil.rmtree(STAGE)
    STAGE.mkdir(parents=True)
    shutil.copy(a.exe, STAGE / EXE)
    exe_boot.stage_tree(tree, STAGE)
    # the stage's Data/ai and Data/db are this checkout's data/ai and data/db, whatever the tree holds (a shared tree
    # can lag: one built before the "classic" key left the lobby's Classic without an AI, and the computers stood
    # idle). open_data.json is copied first, so recording the hashes never writes through a hard link into the tree
    meta = STAGE / 'open_data.json'
    if meta.exists():
        data = meta.read_bytes()
        meta.unlink()
        meta.write_bytes(data)
    sys.path.insert(0, str(ROOT / 'tools'))
    import open_data
    open_data.refresh_scripts(STAGE)
    open_data.refresh_db(STAGE)
    pins = ['audio.music.enabled=true']   # as game_session.py: the mixer runs (the null device without audio)
    if a.pt_rate:
        pins += [f'network.pt_rate.min={a.pt_rate}', f'network.pt_rate.max={a.pt_rate}']
    pins += a.config
    (STAGE / 'config.yaml').write_bytes(config_yaml.config_text(pins).encode('cp1252'))
    if getattr(a, 'exercise', None) == 'editor':   # (lan_game.py stages through here too)
        stage_campaign_scenarios(tree)
    files = json.loads((tree / 'open_data.json').read_text()).get('files') if (tree / 'open_data.json').exists() else '?'
    print(f'data: {tree} ({files} files) staged in {STAGE}', flush=True)
    return pins


class Game(fixture_driver.Game):
    """The staged exe under the fixture; captures are window captures on Windows (fixture_driver.capture_frame)."""

    def __init__(self, a, out, label=None):
        env = harness_slot.game_env(os.environ, getattr(a, 'slot', None), label)
        for name in ('EE_TEST_TIME_FACTOR', 'EE_TEST_SEED', 'EE_TEST_NO_HUMAN_DEFEAT', 'EE_GX_NULL3D', 'EE_SIM_CAPTURE', 'EE_CONFIG',
                     'EE_DATA_ROOT'):
            env.pop(name, None)   # only this run's switches
        if a.time_factor:
            env['EE_TEST_TIME_FACTOR'] = a.time_factor
        if a.seed is not None:
            env['EE_TEST_SEED'] = str(a.seed)
        if a.no_render:
            env['EE_GX_NULL3D'] = str(a.render_key_ms)
        if getattr(a, 'exercise', None) == 'scenes':
            # the reference scenes: the terrain's colour fractal seeded with 1, not the clock (ge/tmobj.rs: set but
            # empty, EE_SIM_CAPTURE opens no capture file)
            env['EE_SIM_CAPTURE'] = ''
        if not WINDOWS:
            env['EE_DATA_ROOT'] = str(STAGE)
        super().__init__(out, [str(STAGE / EXE)], env, cwd=str(STAGE), deadline=time.monotonic() + a.timeout)

    def capture(self, name):
        return fixture_driver.capture_frame(self, name)


def switches_taken(g, a):
    """The switches the game announced ("TEST UI clock factor ...", "TEST UI seed ...") -> evidence; raises when one
    asked for was not taken."""
    log = g.game_output()
    taken = [line for line in log.splitlines() if line.startswith('TEST UI ') and
             line.split()[2] in ('clock', 'seed', 'no', 'fixture', 'port')]
    if a.time_factor and not any(line.startswith('TEST UI clock factor') for line in taken):
        raise RuntimeError('the game did not take EE_TEST_TIME_FACTOR')
    if a.seed is not None and f'TEST UI seed {a.seed}' not in taken:
        raise RuntimeError('the game did not take EE_TEST_SEED')
    offset = harness_slot.port_offset(getattr(a, 'slot', None))
    if offset and not any(line.startswith(f'TEST UI port offset {offset} ') for line in taken):
        raise RuntimeError('the game did not take EE_TEST_PORT_OFFSET (an exe older than the harness slots?)')
    return taken


def gx_errors(g):
    """GX's wgpu errors in the game's debug output so far (debugstring lines) -> {first cause line: count}."""
    lines = g.game_output().splitlines()
    found = {}
    for k, line in enumerate(lines):
        if line.startswith('debugstring GX: wgpu error'):
            cause = next((v.strip() for v in lines[k + 1:k + 8] if v.startswith('    ')), line)
            found[cause] = found.get(cause, 0) + 1
    return found


def milestone(g, results, name, form, check=None, minimap=False, differ=None):
    """A milestone: the form on top, its frame captured (and checked: session_exercise.check_rendering). differ: the
    name of an earlier capture this one must differ from (a window that shows no new frame keeps its last picture)."""
    st = g.wait(lambda s: s['form'] == form, f'form {form} for {name}', 60)
    time.sleep(0.5)
    pixels = fixture_driver.capture_frame(g, name)
    if differ is not None:
        before = (g.out / f'{differ}.bmp').read_bytes()
        if pixels == before:   # a running game changes its picture (units, the clock), if only a little (0.2%)
            raise RuntimeError(f'{name}: the window shows the same picture as {differ} (no new frame presented); '
                               f'GX errors: {gx_errors(g)}')
    (g.out / f'{name}.txt').write_text(g.raw(), encoding='latin-1')
    row = dict(milestone=name, form=st['form'], command=st['command'])
    if check:
        from session_exercise import check_rendering
        row['rendering'] = check_rendering(pixels, name, minimap)
    results.append(row)
    (g.out / 'milestones.json').write_text(json.dumps(results, indent=2) + '\n')
    g.note(f'UI MILESTONE {name}: form {form}')
    return pixels


def trigger(g, form, control, then_form, what, timeout=60):
    """A click the fixture must execute ('triggered'), then the form expected on top."""
    seq = g.command(f'click {form} {control}')
    st = g.wait(lambda s: s['command'] >= seq and s['form'] == then_form, what, timeout)
    end = time.monotonic() + 5
    while g.verdict(seq) is None and time.monotonic() < end:
        time.sleep(0.1)
    verdict = g.verdict(seq)
    if verdict != 'triggered':
        raise RuntimeError(f'{what}: the fixture says {verdict!r} for click {form} {control}')
    g.note(f'UI {what}: form {form} control {control} -> form {then_form}')
    return st


def menu_trigger(g, control, then_form, what, form=MAIN, iced_key=None, timeout=60):
    """A menu button: the iced screen's (iclick, when the form is drawn by iced: config ui_iced.*) or the
    toolkit form's (click). When iced_key is given, looks up the probed widget by key; otherwise uses control."""
    st = g.wait(lambda s: s['form'] == form, f'form {form}', 60)
    end = time.monotonic() + 3   # an iced screen lists its widgets after its first frame
    while not st['iced'] and time.monotonic() < end:
        time.sleep(0.25)
        st = g.state()
    if not st['iced']:
        return trigger(g, form, control, then_form, what, timeout=timeout)
    if iced_key is not None:
        match = [idx for idx, w in st['iced'].items() if w['key'] == iced_key]
        if not match:
            raise RuntimeError(f'{what}: no iced widget with key {iced_key!r} on form {form}: {st["iced"]}')
        iced_idx = match[0]
        key = iced_key
    else:
        iced_idx = control
        key = st['iced'][control]['key']
    seq = g.command(f'iclick {form} {iced_idx}')
    st = g.wait(lambda s: s['command'] >= seq and s['form'] == then_form, what, timeout)
    end = time.monotonic() + 5
    while g.verdict(seq) is None and time.monotonic() < end:
        time.sleep(0.1)
    verdict = g.verdict(seq)
    if verdict != 'iced-clicked':
        raise RuntimeError(f'{what}: the fixture says {verdict!r} for iclick {form} {iced_idx} ({key})')
    g.note(f'UI {what}: iced form {form} {key} -> form {then_form}')
    return st


def input_check(g):
    """F3 (the game form's pause hot key) twice, posted to the game window as WM_KEYDOWN/UP (Windows) or via XTest
    (Linux/Xvfb): paused, then running again, read from the fixture's telemetry -> evidence; raises on failure
    (session_exercise.input_check's test). Each press is held until the telemetry shows the pause change (up to 5 s;
    the release then, and up to 15 s more for the change): a fixed 0.3 s hold could end before a loaded UI thread read
    the key."""
    import ctypes
    if WINDOWS:
        from session_exercise import game_window
        hwnd = game_window(g.proc.pid)
        if not hwnd:
            raise RuntimeError('input check: no visible game window')
        post = ctypes.windll.user32.PostMessageW
        VK_F3, SCAN_F3 = 0x72, 0x3d

        def key_down():
            post(hwnd, 0x100, VK_F3, 1 | (SCAN_F3 << 16))   # WM_KEYDOWN

        def key_up():
            post(hwnd, 0x101, VK_F3, 1 | (SCAN_F3 << 16) | 0xC0000000)   # WM_KEYUP

        def cleanup():
            pass
    elif sys.platform.startswith('linux'):
        x11 = ctypes.CDLL('libX11.so.6')
        xtst = ctypes.CDLL('libXtst.so.6')
        x11.XOpenDisplay.restype = ctypes.c_void_p
        x11.XOpenDisplay.argtypes = [ctypes.c_char_p]
        x11.XKeysymToKeycode.restype = ctypes.c_uint
        x11.XKeysymToKeycode.argtypes = [ctypes.c_void_p, ctypes.c_ulong]
        x11.XFlush.argtypes = [ctypes.c_void_p]
        x11.XCloseDisplay.argtypes = [ctypes.c_void_p]
        xtst.XTestFakeKeyEvent.argtypes = [ctypes.c_void_p, ctypes.c_uint, ctypes.c_int, ctypes.c_ulong]
        dpy = x11.XOpenDisplay(None)
        if not dpy:
            raise RuntimeError('input check: XOpenDisplay failed (is DISPLAY set / xvfb-run active?)')
        keycode = x11.XKeysymToKeycode(dpy, 0xFFC0)   # XK_F3
        if not keycode:
            x11.XCloseDisplay(dpy)
            raise RuntimeError('input check: XKeysymToKeycode(XK_F3) returned 0')

        def key_down():
            xtst.XTestFakeKeyEvent(dpy, keycode, 1, 0)
            x11.XFlush(dpy)

        def key_up():
            xtst.XTestFakeKeyEvent(dpy, keycode, 0, 0)
            x11.XFlush(dpy)

        def cleanup():
            x11.XCloseDisplay(dpy)
    else:
        raise RuntimeError('--input-check posts window messages: Windows and Linux/X11 only')

    def paused():
        return g.state()['telemetry'].get('paused')

    def until_change(before, seconds):
        end = time.monotonic() + seconds
        while time.monotonic() < end:
            g.check_alive()
            now = paused()
            if now != before:
                return now
            time.sleep(0.1)
        return before
    try:
        end = time.monotonic() + 30
        while paused() and time.monotonic() < end:
            fixture_driver.dismiss(g, g.state())
            time.sleep(1)
        states, held = [paused()], []
        for i in range(2):
            if i > 0 and not WINDOWS:
                time.sleep(0.5)
            start = time.monotonic()
            key_down()
            now = until_change(states[-1], 5)
            held.append(round(time.monotonic() - start, 2))
            key_up()
            if now == states[-1]:
                now = until_change(states[-1], 15)
            states.append(now)
    finally:
        cleanup()
    ok = states == [0, 1, 0]
    g.note(f'INPUT CHECK F3 paused {states[0]} -> {states[1]} -> {states[2]}: {"ok" if ok else "FAILED"} '
           f'(held {held[0]} s, {held[1]} s)')
    if not ok:
        raise RuntimeError(f'input check failed: paused states {states}')
    return dict(key='F3', paused=states, ok=ok, held=held)


def view_check(g):
    """TEST ONLY (--view-check; the SGVW trace, tools/sgvw.py): the in-game reads of the screens' read view that no
    other step reaches, through the fixture's screenevent command on the game form: the game speed (faster, then
    slower back), the camera's perspective (twice: back to the start), the UI mode's cancel (the ghosts), and the
    diplomacy, in-game options and chat forms each opened and closed by their own events -> evidence."""
    steps = []

    def event(form, code, what):
        fixture_driver._command(g, f'screenevent {form} {code}', ('screen-event',), what)
        time.sleep(1)
        steps.append(what)

    def opened(code, close, what):
        event(GAME, code, f'{what} open')
        st = g.wait(lambda s: s['form'] not in (None, GAME), f'the {what} form', 30)
        time.sleep(2)
        event(st['form'], close, f'{what} close')
        g.wait(lambda s: s['form'] == GAME, f'the {what} form closed', 30)
    for code, what in ((0x0b20, 'faster'), (0x0b21, 'slower'), (0x0b1f, 'perspective'), (0x0b1f, 'perspective'),
                       (0x0b01, 'cancel ui mode')):
        event(GAME, code, what)
    opened(0x0b0a, 0x1b08, 'diplomacy')
    opened(0x0b0b, 0x1c01, 'options')
    opened(0x0b09, 0x1203, 'chat')
    g.note(f'VIEW CHECK PASS: {", ".join(steps)}')
    return {'steps': steps}


def chat_check(g):
    """A chat log line (the fixture's chat command: AddChatLogEntry, as a game message adds one) shown by the game
    form's chat lines (EEUICChatLine); its capture is evidence only."""
    seq = g.command(f'chat {GAME} 0 0')
    g.wait(lambda s: s['command'] >= seq, 'the chat command', 30)
    time.sleep(1)
    capture = None
    try:
        fixture_driver.capture_frame(g, 'chat')
        capture = 'chat'   # (the frame is saved under the run's directory by its name)
    except RuntimeError as error:
        g.note(f'CAPTURE chat skipped: {error}')
    g.note('CHAT LINE shown (the fixture chat command)')
    return dict(seq=seq, capture=capture)


def sp_shells(g, _a, summary):
    """Walks the Single Player shell screens: Campaign Picker (8), Load Game (13), and Scenario Picker (20)."""
    results = summary['milestones']
    PLAY_CAMPAIGN, SP_LOAD, SCENARIO_LOAD = 8, 13, 20
    menu_trigger(g, 0, SINGLE, 'single player')
    milestone(g, results, 'single-player', SINGLE)

    menu_trigger(g, 2, PLAY_CAMPAIGN, 'campaign picker', form=SINGLE, iced_key='campaign')
    milestone(g, results, 'campaign-picker', PLAY_CAMPAIGN)
    menu_trigger(g, 9, SINGLE, 'single player from campaign', form=PLAY_CAMPAIGN, iced_key='back')

    menu_trigger(g, 4, SP_LOAD, 'load game', form=SINGLE, iced_key='load_game')
    time.sleep(0.5)   # async SPL_LOAD_SCREEN file-list fill
    milestone(g, results, 'load-game', SP_LOAD)
    menu_trigger(g, 2, SINGLE, 'single player from load game', form=SP_LOAD, iced_key='cancel')

    menu_trigger(g, 3, SCENARIO_LOAD, 'scenario picker', form=SINGLE, iced_key='scenario')
    time.sleep(0.5)   # async SCL_LOAD_SCREEN file-list fill
    milestone(g, results, 'scenario-picker', SCENARIO_LOAD)
    menu_trigger(g, 1, SINGLE, 'single player from scenario', form=SCENARIO_LOAD, iced_key='cancel')
    summary['result'] = 'PASS'


def tour(g, a, summary):
    results = summary['milestones']
    if a.exercise == 'tour':
        menu_trigger(g, 3, SETTINGS, 'game settings')
        milestone(g, results, 'settings-video', SETTINGS)
        menu_trigger(g, 2, SETTINGS, 'audio tab', form=SETTINGS, iced_key='audio_tab')
        milestone(g, results, 'settings-audio', SETTINGS)
        menu_trigger(g, 3, SETTINGS, 'interface tab', form=SETTINGS, iced_key='interface_tab')
        milestone(g, results, 'settings-interface', SETTINGS)
        menu_trigger(g, 19, MAIN, 'settings closed', form=SETTINGS, iced_key='cancel')
        milestone(g, results, 'settings-closed', MAIN)
    menu_trigger(g, 0, SINGLE, 'single player')
    milestone(g, results, 'single-player', SINGLE)
    menu_trigger(g, 1, LOBBY, 'random map setup', form=SINGLE, iced_key='random_map')
    milestone(g, results, 'random-map-setup', LOBBY)
    time.sleep(5)   # local-server readiness and queued lobby updates
    if a.lobby or a.lobby_check:   # the lobby set up as ai-game's (e.g. --lobby-check 215=1: Reveal Map)
        summary['lobby'] = fixture_driver.setup_lobby(g, a)
    menu_trigger(g, 10, GAME, 'the game form', form=LOBBY, iced_key='start_game', timeout=150)
    g.note('UI ACTION Start Game queued')
    tel = fixture_driver.wait_running(g, timeout=60)
    if tel['world_players'] < 2:
        raise RuntimeError(f'only {tel["world_players"]} world players')
    summary['simulation'] = tel
    milestone(g, results, 'gameplay', GAME, check=True, differ='random-map-setup')
    g.note('GAME LAUNCHED: world rendered; physics ticks advancing')
    if a.play_seconds:
        played = fixture_driver.play(g, a, ai_game=False)
        summary['play'] = {k: v for k, v in played.items() if k != 'samples'}
        time.sleep(2)
        fixture_driver.dismiss(g, g.state())   # the form may open between the last sample and the capture
        milestone(g, results, 'play', GAME, check=True, minimap=a.play_seconds >= 10, differ='gameplay')
        if a.input_check:
            summary['input'] = input_check(g)
        if a.exercise == 'tour':
            summary['chat'] = chat_check(g)
        if a.view_check:
            summary['view_check'] = view_check(g)
    if a.box_select:
        summary['box_select'] = fixture_driver.box_select(g, GAME)
        g.note(f'BOX SELECT PASS: {len(summary["box_select"]["steps"])} steps (add grew the group: '
               f'{summary["box_select"]["grew"]})')
        try:   # the status box and command buttons with the selection (evidence only)
            summary['box_select']['capture'] = str(fixture_driver.capture_frame(g, 'box-selected'))
        except RuntimeError as error:
            g.note(f'CAPTURE box-selected skipped: {error}')
    if a.orders:
        summary['orders'] = fixture_driver.orders(g, GAME)
        g.note(f'ORDERS PASS: ran {summary["orders"]["ran"]} skipped {summary["orders"]["skipped"]}')
    if a.scroll_check:
        summary['scroll_check'] = fixture_driver.scroll_check(g, GAME)
    if a.zoom_captures:
        summary['zoom_captures'] = fixture_driver.zoom_captures(g, GAME, a.zoom_captures)
    if a.cast:
        summary['casts'] = fixture_driver.cast_calamities(g, GAME, a.cast, a.cast_offset, a.capture_every,
                                                          a.cast_captures)
        missing = [n for n, r in summary['casts'].items() if r['result'] != 'cast']
        if missing:
            raise RuntimeError(f'calamities not cast: {missing}')
        still = [n for n, r in summary['casts'].items() if r['alive_ms'] <= 0]
        if still:   # cast but never updated (the physics stopped: a calamity defeated the player first)
            raise RuntimeError(f'calamities that never aged: {still}')
    (g.out / 'rendering.json').write_text(json.dumps([r['rendering'] for r in results if 'rendering' in r],
                                                     indent=2) + '\n')
    summary['result'] = 'PASS'


# the editor exercise: the menus' screen events (ee_screens menus.rs), the editors' sub-menu, the editor form (no form
# id: UIForm id -1 as the fixture prints it), the exit question's "exit without saving" (scenario_editor.rs)
EDITORS_OPEN, EDITORS_SCENARIO_EDITOR, EDITORS = 0x0901, 0x0902, 9
EDITOR_FORMS = (0xffffffff, 0xffffffffffffffff)
EXIT_WITHOUT_SAVING = 0x242d


# the campaign editor step (form 24, ee_screens campaign_editor.rs): its events and controls
CAMPAIGN_EDITOR_OPEN, CAMPAIGN_EDITOR = 0x0903, 24
CE_ADD_SCENARIO, CE_SAVE, CE_SELECTED, CE_NEW, CE_MAIN_SCREEN = 0x1803, 0x1807, 0x1809, 0x180c, 0x180d
CE_NAME_EDIT, CE_FILE_LIST, CE_AVAILABLE_LIST, CE_SCENARIOS_LIST = 2, 10, 14, 40
CE_SCENARIOS = ('UI Test A', 'UI Test B')
CE_NAME = 4242   # the campaign's name (the fixture's editnum: a number into the name box)
MESSAGE_BOX = 0xffffffff   # the message box (EEUIFError: UIForm id -1 as the fixture prints it)


def stage_campaign_scenarios(tree):
    """Two synthetic scenarios in the stage's Data/Scenarios (TEST ONLY, never committed: derived from the tree's
    Pacific campaign by tools/harness/synth_scenario.py) for the campaign editor step."""
    import synth_scenario
    folder = STAGE / 'Data' / 'Scenarios'
    folder.mkdir(parents=True, exist_ok=True)
    first = folder / f'{CE_SCENARIOS[0]}.scn'
    argv = sys.argv
    sys.argv = ['synth_scenario', '--out', str(first), '--ssa', str(tree / 'Data' / 'Campaigns' / 'AOCPacific.ssa'),
                '--no-media']
    try:
        synth_scenario.main()
    finally:
        sys.argv = argv
    shutil.copy(first, folder / f'{CE_SCENARIOS[1]}.scn')


def window_size(g):
    """The game window's size in the game's pixels ("window <w> <h>" in ui-state.txt)."""
    for line in g.raw().splitlines():
        part = line.split(' ')
        if part[0] == 'window' and len(part) >= 3:
            return int(part[1]), int(part[2])
    raise RuntimeError('no window size in the fixture state')


def ui_lists(g):
    """The top form's lists ("list <i> sel <s> lines <n> a|b|.." in ui-state.txt): {index: (selection, lines)}."""
    out = {}
    for line in g.raw().splitlines():
        part = line.split(' ')
        if part[0] != 'list' or len(part) < 6:
            continue
        head, _, tail = line.partition(' lines ')
        count, _, names = tail.partition(' ')
        lines = names.split('|') if count.isdigit() and int(count) else []
        out[int(part[1])] = (int(head.split()[3]), lines)
    return out


def campaign_editor(g, results, form):
    """The campaign editor from the editors' menu: two scenarios added, the campaign named, saved, a new one, the
    saved one opened again (its two scenarios back), Back to the menus."""
    if form != EDITORS:
        screen_click(g, MAIN, EDITORS_OPEN, (EDITORS,), 'the editors menu again')
    screen_click(g, EDITORS, CAMPAIGN_EDITOR_OPEN, (CAMPAIGN_EDITOR,), 'the campaign editor', 120)

    boxes = []

    def lists_where(pred, what, timeout=60):
        end = time.monotonic() + timeout
        while True:
            g.check_alive()
            st = g.state()
            if st['form'] == MESSAGE_BOX:
                # a message the editor shows (none expected: the synthetic scenarios name no media): its OK, then on
                # its OK button (no trigger event to fire): a click at the button, centred, 62% down the window
                w, h = window_size(g)
                g.command(f'lclick {MESSAGE_BOX} {w // 2} {int(h * 0.621)}')
                g.wait(lambda s: s['form'] != MESSAGE_BOX, 'the message box closed', 30)
                boxes.append(what)
                g.note(f'UI campaign editor: a message box answered OK ({what})')
                continue
            lists = ui_lists(g)
            if st['form'] == CAMPAIGN_EDITOR and pred(lists):
                return lists
            if time.monotonic() > end:
                try:   # evidence: what the form shows (a message box)
                    fixture_driver.capture_frame(g, 'campaign-editor-timeout')
                except RuntimeError:
                    pass
                raise RuntimeError(f'timeout waiting for {what}: form {st["form"]} lists {lists}')
            time.sleep(0.25)

    def has(lists, control, name):
        return any(name.lower() in v.lower() for v in lists.get(control, (0, []))[1])

    def run(text, verdict, what):
        seq = g.command(text)
        g.wait(lambda s: s['command'] >= seq, what)
        if verdict is not None and g.verdict(seq) != verdict:
            raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r}')

    lists = lists_where(lambda l: all(has(l, CE_AVAILABLE_LIST, n) for n in CE_SCENARIOS), 'the staged scenarios')
    milestone(g, results, 'campaign-editor', CAMPAIGN_EDITOR, differ='editor-closed')
    for name in CE_SCENARIOS:
        lists = ui_lists(g)
        index = next(i for i, v in enumerate(lists[CE_AVAILABLE_LIST][1]) if name.lower() in v.lower())
        run(f'lselect {CAMPAIGN_EDITOR} {CE_AVAILABLE_LIST} {index}', 'list-selected', f'{name} selected')
        run(f'screenevent {CAMPAIGN_EDITOR} {CE_ADD_SCENARIO}', None, f'{name} added')
        lists = lists_where(lambda l, n=name: has(l, CE_SCENARIOS_LIST, n), f'{name} in the campaign')
        g.note(f'UI campaign editor: {name} added ({lists[CE_SCENARIOS_LIST][1]})')
    run(f'editnum {CAMPAIGN_EDITOR} {CE_NAME_EDIT} {CE_NAME}', 'edit-set', 'the campaign named')
    run(f'screenevent {CAMPAIGN_EDITOR} {CE_SAVE}', None, 'the campaign saved')
    lists = lists_where(lambda l: has(l, CE_FILE_LIST, str(CE_NAME)), 'the saved campaign', 120)
    g.note(f'UI campaign editor: saved ({lists[CE_FILE_LIST][1]})')
    run(f'screenevent {CAMPAIGN_EDITOR} {CE_NEW}', None, 'a new campaign')
    lists = lists_where(lambda l: not l.get(CE_SCENARIOS_LIST, (0, []))[1], 'a new campaign (no scenarios)')
    index = next(i for i, v in enumerate(lists[CE_FILE_LIST][1]) if str(CE_NAME) in v)
    run(f'lselect {CAMPAIGN_EDITOR} {CE_FILE_LIST} {index}', 'list-selected', 'the saved campaign selected')
    run(f'screenevent {CAMPAIGN_EDITOR} {CE_SELECTED}', None, 'the saved campaign opened')
    lists = lists_where(lambda l: all(has(l, CE_SCENARIOS_LIST, n) for n in CE_SCENARIOS), 'the campaign reloaded')
    milestone(g, results, 'campaign-reloaded', CAMPAIGN_EDITOR)
    g.note(f'CAMPAIGN EDITOR PASS: {CE_NAME} saved and reloaded with {lists[CE_SCENARIOS_LIST][1]}')
    seq = g.command(f'screenevent {CAMPAIGN_EDITOR} {CE_MAIN_SCREEN}')
    st = g.wait(lambda s: s['command'] >= seq and s['form'] in (MAIN, EDITORS), 'a menu after the campaign editor', 120)
    return {'name': CE_NAME, 'scenarios': lists[CE_SCENARIOS_LIST][1], 'form': st['form'], 'message_boxes': boxes}


def screen_click(g, form, code, then, what, timeout=60):
    """The fixture's clickevent (the control whose button-up event is the screen event code), then a form of then."""
    seq = g.command(f'clickevent {form} {code}')
    st = g.wait(lambda s: s['command'] >= seq and s['form'] in then, what, timeout)
    if g.verdict(seq) not in (None, 'triggered'):
        raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r}')
    g.note(f'UI {what}: form {form} screen event {code:#x} -> form {st["form"]}')
    return st


def lclick(g, form, x, y, what, settle=1.5):
    """A real left click at the form's logical pixel (x, y): the pointer's hit test, as a person's."""
    seq = g.command(f'lclick {form} {int(x)} {int(y)}')
    g.wait(lambda s: s['command'] >= seq, what, 30)
    if g.verdict(seq) not in (None, 'clicked'):
        raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r}')
    time.sleep(settle)
    g.note(f'UI {what}: click at {int(x)},{int(y)}')


def bmp_pixels(data):
    """A 32-bit BMP (the fixture's frames) -> (width, height, pixel(x, y) -> 4 bytes)."""
    import struct
    offset, = struct.unpack_from('<I', data, 10)
    width, height = struct.unpack_from('<ii', data, 18)
    stride = width * 4
    top_down = height < 0
    height = abs(height)

    def at(x, y):
        row = y if top_down else height - 1 - y
        i = offset + row * stride + x * 4
        return data[i:i + 3]
    return width, height, at


def changed(a, b, box, step=4):
    """The pixels (every step-th, both ways) inside box (x0, y0, x1, y1, exclusive) that differ between frames a and
    b -> (changed, sampled)."""
    _, _, pa = bmp_pixels(a)
    _, _, pb = bmp_pixels(b)
    x0, y0, x1, y1 = box
    points = [(x, y) for y in range(y0, y1, step) for x in range(x0, x1, step)]
    return sum(pa(x, y) != pb(x, y) for x, y in points), len(points)


def editor_players(g, results, form):
    """The editor's Players tab (a full-view tab: its own background, Scenfull, over the whole window and no 3D view):
    its frame, then a player's epoch list opened and closed again. Issue #8's checks: the tab's background covers the
    game view and, on a wide window, the strip right of the original's 1024 columns (else both keep the picture under
    them: the map, the loading screen), and the closed list's pixels are drawn over again (else the list stays)."""
    w, h = fixture_driver.window_state(g)['window'] or (1024, 768)
    lclick(g, form, 236, h - 18, 'the players tab')
    players = milestone(g, results, 'editor-players', form, differ='editor')
    editor = (g.out / 'editor.bmp').read_bytes()
    checks = {}
    n, of = changed(editor, players, (0, 200, 1024, 600))
    checks['view'] = f'{n}/{of}'
    if n < of // 2:
        raise RuntimeError(f'the players tab: its background did not cover the game view ({n} of {of} pixels changed)')
    if w > 1040:
        n, of = changed(editor, players, (1028, 0, w, 600))
        checks['right'] = f'{n}/{of}'
        if n < of // 2:
            raise RuntimeError(f'the players tab: the strip right of x 1024 was not drawn ({n} of {of} pixels changed)')
    lclick(g, form, 640, 147, 'an epoch list opened')
    opened = milestone(g, results, 'editor-players-list', form, differ='editor-players')
    lclick(g, form, 640, 147, 'the epoch list closed')
    closed = milestone(g, results, 'editor-players-closed', form)
    # the list's pixels (those the opened list changed) must be the tab's again once it is closed
    _, _, po = bmp_pixels(opened)
    _, _, pp = bmp_pixels(players)
    _, _, pc = bmp_pixels(closed)
    box = [(x, y) for y in range(160, min(h, 600), 2) for x in range(0, min(w, 1024), 2)]
    listed = [(x, y) for x, y in box if po(x, y) != pp(x, y)]
    stale = sum(pc(x, y) == po(x, y) for x, y in listed)
    checks['list'] = f'{len(listed)} changed, {stale} stale'
    if len(listed) < 500:
        raise RuntimeError(f'the players tab: no epoch list opened ({len(listed)} pixels changed)')
    if stale > len(listed) // 10:
        raise RuntimeError(f'the players tab: the closed list stays drawn ({stale} of {len(listed)} pixels)')
    results[-1]['checks'] = checks
    g.note(f'EDITOR PLAYERS PASS: {checks}')
    # the other tabs' frames, for the eye (elevation, terrain, units, triggers, instructions: 44 pixels apart)
    for tab, name in ((1, 'elevation'), (2, 'terrain'), (3, 'units'), (4, 'triggers'), (6, 'instructions')):
        lclick(g, form, 44 * tab + 15, h - 18, f'the {name} tab')
        milestone(g, results, f'editor-{name}', form)
    lclick(g, form, 15, h - 18, 'the map tab again')
    again = milestone(g, results, 'editor-map-again', form)
    if w > 1100:   # the map tab's game view and bottom panel reach the right edge: the tab's picture is gone there
        for name, box in (('right view', (1028, 0, w, 600)), ('right panel', (1080, 620, w, h - 10))):
            n, of = changed(closed, again, box)
            if n < of // 2:
                raise RuntimeError(f'the map tab: its {name} was not drawn ({n} of {of} pixels changed)')
            checks[name] = f'{n}/{of}'
        g.note(f'EDITOR MAP PASS: {checks}')


TEST_SCENARIO, RETURN_TO_EDITOR_YES = 0x242a, 0x1c12   # the editor's Test button; the options menu's "yes"


def editor_step(g, form, words, timeout=90):
    """One line of the scripted editor's language (tools/sim_editor/script.txt) run in the live editor (the fixture's
    editorstep; its end on stderr: "TEST UI editor-step done (seq N)")."""
    seq = g.command(f'editorstep {form} 0 {words}')
    mark = 'TEST UI editor-step '
    end = time.monotonic() + timeout
    while True:
        g.check_alive()
        lines = g.game_output().splitlines()
        at = next((k for k, v in enumerate(lines) if v.startswith(mark) and v.rstrip().endswith(f'(seq {seq})')), None)
        if at is not None:
            if not lines[at].startswith(mark + 'done'):
                raise RuntimeError(f'editor step {words!r}: {lines[at]}')
            out = [v.strip() for v in lines[at + 1:at + 20] if v.startswith('  ')]
            g.note(f'UI editor step: {words}' + (f' -> {out}' if out else ''))
            return out
        if g.verdict(seq) == 'rejected' or time.monotonic() > end:
            raise RuntimeError(f'editor step {words!r}: verdict {g.verdict(seq)!r}')
        time.sleep(0.25)


# the test scenario (sim_editor's steps): a blank grass map with a patch of Sand - Medium (dbterrain 39, whose
# textures 2..4 carry zero alpha: issue #8's sky-coloured holes) around a citizen of player 1, then Gaia's stone and
# gold mines picked from the unit tab's World > Resources list (the pick loads their media, as a person's click does)
# and placed through the tab's ghosts beside it (ghost PLAYER DBOBJECTS-ROW X Y YAW, placeghost PLAYER)
EDITOR_TEST_STEPS = ('tab 0', 'blank 40 40 3', 'tab 2', 'terrain 39 36 45 45 36', 'tab 3', 'place 1 32 40.5 40.5 0',
                     'radio %56', 'fire %56', 'radio %64', 'fire %64',
                     'unitpick Stone', 'ghost 0 38 43 40 0', 'placeghost 0', 'ghost 0 38 37 43 0', 'placeghost 0',
                     'unitpick Gold', 'ghost 0 50 44 44 0', 'placeghost 0', 'ghost 0 50 38 36 0', 'placeghost 0')


SKY = (178, 228, 251)   # the sky's colour at the test's hour: what shows where the terrain draws nothing


def sky_holes(frame, h):
    """The sampled pixels (every second one both ways) of the game view (below the top bar, above the bottom panel)
    in the sky's colour: terrain that drew nothing (issue #8: a texture reloaded with its file's zero alpha)."""
    w, _, at = bmp_pixels(frame)
    n = 0
    for y in range(30, int(h * 0.9), 2):
        for x in range(0, w, 2):
            b, g_, r = at(x, y)
            n += abs(r - SKY[0]) <= 8 and abs(g_ - SKY[1]) <= 8 and abs(b - SKY[2]) <= 8
    return n


def editor_test_play(g, results, form):
    """A scenario made through the fixture's editorstep, the editor's Test (the scenario played as a game: its view
    must not show the sky through the terrain) and the in-game menu's Return to Editor (an editor form again with the
    game alive). Issue #8's two bugs: textures reloaded at the screen change with their files' zero alpha, and a
    loaded unit freed while the test game's world was cleared."""
    for words in EDITOR_TEST_STEPS:
        editor_step(g, form, words)
    time.sleep(2)
    milestone(g, results, 'editor-placed', form)
    seq = g.command(f'screenevent {form} {TEST_SCENARIO}')
    g.wait(lambda s: s['command'] >= seq and s['form'] == GAME, 'the test game', 300)
    g.note('UI editor test: the game form')
    time.sleep(5)
    milestone(g, results, 'editor-test', GAME, differ='editor-map-again')
    frame = (g.out / 'editor-test.bmp').read_bytes()
    holes = sky_holes(frame, bmp_pixels(frame)[1])
    results[-1]['sky_holes'] = holes
    if holes > 100:
        raise RuntimeError(f'the test game: {holes} sampled pixels of the view show the sky through the terrain')
    seq = g.command(f'screenevent {GAME} {RETURN_TO_EDITOR_YES}')
    st = g.wait(lambda s: s['command'] >= seq and s['form'] in EDITOR_FORMS, 'the editor after the test', 300)
    time.sleep(5)
    g.check_alive()
    milestone(g, results, 'editor-returned', st['form'], differ='editor-test')
    g.check_alive()
    g.note(f'EDITOR TEST PASS: tested (sky holes {holes}), returned to the editor')
    return st['form']


def editor(g, a, summary):
    results = summary['milestones']
    screen_click(g, MAIN, EDITORS_OPEN, (EDITORS,), 'the editors menu')
    milestone(g, results, 'editors-menu', EDITORS)
    st = screen_click(g, EDITORS, EDITORS_SCENARIO_EDITOR, EDITOR_FORMS, 'the scenario editor', 300)
    time.sleep(5)   # the editor's own posted work (its tabs' loads)
    pixels = milestone(g, results, 'editor', st['form'], differ='editors-menu')
    from session_exercise import check_rendering
    try:
        results[-1]['rendering'] = check_rendering(pixels, 'editor', False)
    except Exception as error:   # evidence: the editor's frame is judged by eye too
        results[-1]['rendering_error'] = str(error)
    editor_players(g, results, st['form'])
    form = editor_test_play(g, results, st['form'])
    seq = g.command(f'screenevent {form} {EXIT_WITHOUT_SAVING}')
    st = g.wait(lambda s: s['command'] >= seq and s['form'] in (MAIN, EDITORS), 'a menu after the editor', 300)
    g.note(f'UI the editor closed (exit without saving): form {st["form"]}')
    time.sleep(3)
    milestone(g, results, 'editor-closed', st['form'])
    if g.proc.poll() is not None:
        raise RuntimeError(f'the game exited ({g.proc.returncode}) after the editor closed')
    summary['campaign_editor'] = campaign_editor(g, results, st['form'])
    summary['result'] = 'PASS'


def ai_game(g, a, summary):
    n = a.ai_players
    g.click(MAIN, 0, SINGLE, 'single player')
    g.click(SINGLE, 1, LOBBY, 'random map setup')
    summary['lobby'] = fixture_driver.setup_lobby(g, a)
    if not a.no_render:   # the null 3D device presents nothing a window capture sees: no captures then
        try:
            fixture_driver.capture_frame(g, 'ai-lobby')
        except RuntimeError as error:   # evidence only
            g.note(f'CAPTURE ai-lobby skipped: {error}')
    seq = g.command(f'click {LOBBY} 10')
    g.note('UI ACTION Start Game queued')
    g.wait(lambda s: s['command'] >= seq and s['form'] == GAME, 'the game form', 600)
    summary['civ_preempt'] = fixture_driver.civ_preempt(g)
    fixture_driver.wait_running(g, n + 2)
    if not a.no_render:
        try:
            fixture_driver.capture_frame(g, 'gameplay')
        except RuntimeError as error:
            g.note(f'CAPTURE gameplay skipped: {error}')
    played = fixture_driver.play(g, a, ai_game=True)
    time.sleep(3)   # as ai_game.py: the final sample 3 s after the stop
    final = g.state()['telemetry']
    local = final.get('local')
    rows = [p for p in final['players'] if p['index'] >= 1]
    outcome = {'max-game-seconds': 'time-cap', 'game-over': 'game-end', 'human-result': 'game-end'}.get(
        played['outcome'], played['outcome'])
    summary.update(
        outcome=outcome, final_pt=final.get('ticks'), final_ct=final.get('ct'), game_ms=final.get('game_ms'),
        game_over=final.get('over'), local_player=local, paused=final.get('paused'), clock=final.get('clock'),
        winners=[p['index'] for p in rows if p['result'] == 1], defeated=[p['index'] for p in rows if p['result'] == 2],
        players=[dict(index=p['index'], human=p['index'] == local, result=p['result'], units=p['population'],
                      victory_units=p['victory_units'], resources=p.get('stock')) for p in rows],
        alive_computers=[p['index'] for p in rows if p['index'] != local and p['victory_units'] > 0 and p['result'] != 2],
        defeat_order=played['defeat_order'], forms=played['forms'], wall_seconds=played['wall_seconds'])
    g.note(f'AI GAME {outcome}: PT {summary["final_pt"]} game s {(summary["game_ms"] or 0) / 1000:.0f} winners '
           f'{summary["winners"]} defeated {summary["defeated"]} units '
           + ' '.join(f'{p["index"]}:{p["units"]}/{p["victory_units"]}' for p in summary['players']))
    summary['result'] = 'PASS'


def scenes(g, a, summary):
    """--exercise scenes: one session of a reference set (render_scenes.py): its random map started (or, for an
    editor session, the scenario editor opened), then its steps; every shot taken with the simulation halted, the
    graphics thread's clock frozen and the pointer held."""
    import render_scenes as rs
    session = a.session
    shots, results = [], summary['milestones']

    def command(text, verdicts):
        return fixture_driver._command(g, text, verdicts, text)

    if session.get('editor'):
        screen_click(g, MAIN, EDITORS_OPEN, (EDITORS,), 'the editors menu')
        st = screen_click(g, EDITORS, EDITORS_SCENARIO_EDITOR, EDITOR_FORMS, 'the scenario editor', 300)
        form = st['form']
        time.sleep(5)   # the editor's own posted work (its tabs' loads)
        home = dict(tx=0.0, ty=0.0)
    else:
        form = GAME
        a.ai_players = session.get('ai_players', 1)
        a.lobby = [f'{k}={v}' for k, v in session.get('lobby', {}).items()]
        a.lobby_check = [f'{k}={v}' for k, v in session.get('lobby_check', {}).items()]
        g.click(MAIN, 0, SINGLE, 'single player')
        g.click(SINGLE, 1, LOBBY, 'random map setup')
        summary['lobby'] = fixture_driver.setup_lobby(g, a)
        # the first halt before the start: the game never runs past it, however long the start takes
        first = next(s['halt'] for s in session['steps'] if 'halt' in s)
        command(f'halt {LOBBY} 0 {first}', ('halted',))
        seq = g.command(f'click {LOBBY} 10')
        g.wait(lambda s: s['command'] >= seq and s['form'] == GAME, 'the game form', 600)
        g.wait(lambda s: s['telemetry'].get('map') and s['telemetry'].get('ticks', 0) >= first, f'PT {first}', 600)
        summary['civ_preempt'] = fixture_driver.civ_preempt(g)
        home = fixture_driver.camera(g)
    summary['home'] = home
    command(f'freeze {form} 1 {rs.FROZEN_MS}', ('frozen',))

    def halt_at(pt):
        command(f'halt {form} 0 {pt}', ('halted',))
        st = g.wait(lambda s: s['telemetry'].get('ticks', 0) >= pt, f'PT {pt}', 600)
        time.sleep(1.0)
        ticks = g.state()['telemetry'].get('ticks')
        if ticks != pt:
            raise RuntimeError(f'halt at PT {pt}: the simulation is at PT {ticks}')
        g.note(f'SCENE halted at PT {pt} (game ms {st["telemetry"].get("game_ms")})')

    for step in session['steps']:
        fixture_driver.dismiss(g, g.state())
        if 'halt' in step:
            command(f'freeze {form} 0 0', ('frozen',))
            halt_at(step['halt'])
            command(f'freeze {form} 1 {rs.FROZEN_MS}', ('frozen',))
        elif 'edit' in step:
            # edits with the simulation running (a unit placed while it is halted is drawn before its model is set:
            # the renderer faulted in drawn_complex), then held a few ticks on
            command(f'freeze {form} 0 0', ('frozen',))
            command(f'halt {form} 0 0', ('halted',))
            for words in step['edit']:
                editor_step(g, form, words)
            time.sleep(3.0)
            pt = g.state()['telemetry'].get('ticks', 0) + 20
            command(f'halt {form} 0 {pt}', ('halted',))
            try:
                g.wait(lambda s: s['telemetry'].get('ticks', 0) >= pt, f'PT {pt}', 20)
            except RuntimeError:
                g.note(f'SCENE the editor runs no ticks (PT {g.state()["telemetry"].get("ticks")}): held as it is')
            time.sleep(1.0)
            command(f'freeze {form} 1 {rs.FROZEN_MS}', ('frozen',))
        elif 'cast' in step:
            enum = fixture_driver.CALAMITIES[step['cast']]
            command(f'cast {form} {enum} {step.get("offset", 4)}', ('cast-started',))
            time.sleep(1.0)
        elif 'shot' in step:
            if 'abs' in step:
                x, y = step['abs']
            else:
                x, y = home['tx'] + step['at'][0], home['ty'] + step['at'][1]
            command(f'zoom {form} 0 {step["zoom"]}', ('zoomed',))
            command(f'camera {form} {round(x * 100)} {round(y * 100)}', ('camera-moved',))
            window = fixture_driver.window_state(g)['window'] or (1024, 768)
            park = (int(rs.PARK[0] * window[0]), int(rs.PARK[1] * window[1]))
            command(f'pointer {form} {park[0]} {park[1]} 60000', ('pointer-moved',))
            time.sleep(2.0)
            first = fixture_driver.frame(g, step['shot'])
            again = fixture_driver.frame(g, step['shot'] + '.again')
            (g.out / (step['shot'] + '.again.bmp')).unlink()
            cam = fixture_driver.camera(g)
            row = dict(milestone=step['shot'], pt=g.state()['telemetry'].get('ticks'), camera=cam,
                       steady=first == again)
            shots.append(row)
            results.append(row)
            g.note(f'SCENE {step["shot"]}: {fixture_driver._fmt(cam)} steady {first == again}')
    summary['shots'] = shots
    command(f'freeze {form} 0 0', ('frozen',))
    command(f'halt {form} 0 0', ('halted',))
    summary['result'] = 'PASS'


def run(a):
    out = pathlib.Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    tree = data_tree(a)
    pins = stage(a, tree)
    g = Game(a, out)
    summary = dict(exercise=a.exercise, exe=str(a.exe), data=str(tree), config=pins, started=time.strftime('%Y-%m-%d %H:%M:%S'),
                   time_factor=a.time_factor, seed=a.seed, no_render=a.no_render, result='FAIL', milestones=[])
    try:
        g.wait(lambda s: s['form'] == MAIN, 'the main menu', 180)
        summary['switches'] = switches_taken(g, a)
        g.note('MAIN MENU reached')
        time.sleep(2)
        milestone(g, summary['milestones'], 'main-menu', MAIN)
        if a.exercise == 'menu':
            summary['result'] = 'PASS'
        elif a.exercise == 'sp-shells':
            sp_shells(g, a, summary)
        elif a.exercise in ('tour', 'random-game'):
            tour(g, a, summary)
        elif a.exercise == 'editor':
            editor(g, a, summary)
        elif a.exercise == 'scenes':
            scenes(g, a, summary)
        else:
            ai_game(g, a, summary)
    except Exception as e:
        summary['error'] = str(e)
        g.note(f'FAIL {e}')
    finally:
        g.stop()
        try:
            summary['game_log'] = fixture_driver.copy_game_logs(STAGE, out)
        except OSError as error:
            summary['game_log_error'] = str(error)
        if a.exercise == 'ai-game' and summary.get('game_log') and summary['result'] == 'PASS':
            kinds = [p.get('kind') for p in summary['game_log']['players'].values()]
            # the computer seats' AIs (the game log's engine: the lobby's Classic plays the manifest's "classic" AI,
            # classic_lua since the C++ classic was deleted, main's stage 5)
            summary['engines'] = [p.get('engine', '?') for p in summary['game_log']['players'].values()
                                  if p.get('kind') == 'computer']
            if kinds.count('computer') != a.ai_players:
                summary['result'] = 'FAIL'
                summary['error'] = f'the game log names {kinds.count("computer")} computer players: {kinds}'
            elif a.engine_check and any(e != a.engine_check for e in summary['engines']):
                summary['result'] = 'FAIL'
                summary['error'] = f'the computer players run {summary["engines"]}, not {a.engine_check}'
        try:
            summary['gx_errors'] = gx_errors(g)
        except OSError:
            pass
        summary['log'] = g.log_lines
        (out / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    line = f'RESULT {summary["result"]} {a.exercise}'
    if a.exercise == 'ai-game' and 'outcome' in summary:
        line += (f' outcome {summary["outcome"]} PT {summary["final_pt"]} game_s {(summary["game_ms"] or 0) // 1000}'
                 f' units {[p["units"] for p in summary["players"]]} alive_computers {summary["alive_computers"]}'
                 f' engines {summary.get("engines", "?")}')
    if summary.get('error'):
        line += f' error: {summary["error"]}'
    print(f'EVIDENCE {out}', flush=True)
    print(line, flush=True)
    return summary


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0], formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog=__doc__.split('\n', 2)[2])
    ap.add_argument('--exe', type=pathlib.Path, default=default_exe(),
                    help='the game (default: the test-profile build)')
    ap.add_argument('--data', help='the unified open data tree to stage (default: build/open_data/tree)')
    ap.add_argument('--tree', choices=['open'], help='(kept for old command lines: open is the only tree)')
    ap.add_argument('--out', help='the evidence directory (default build/fixture_game/<time>[-s<K>])')
    ap.add_argument('--slot', type=int, help='the harness slot (default EE_HARNESS_SLOT; tools/harness/slot.py)')
    ap.add_argument('--exercise', choices=['menu', 'sp-shells', 'tour', 'random-game', 'editor', 'ai-game', 'scenes'],
                    default='tour')
    ap.add_argument('--scenes', metavar='SET:SESSION',
                    help='scenes: the reference session to play (render_scenes.py SETS; tools/render_compare.py)')
    ap.add_argument('--timeout', type=float, default=1800, help='wall seconds the whole run may take')
    ap.add_argument('--config', action='append', default=[], help='block.key=VALUE in the fresh config.yaml')
    ap.add_argument('--play-seconds', type=float, default=None, help='wall seconds of play after the start')
    ap.add_argument('--input-check', action='store_true', help='tour/random-game with --play-seconds: F3 twice')
    ap.add_argument('--view-check', action='store_true',
                    help='TEST ONLY, tour/random-game with --play-seconds: the read view in-game forms (SGVW)')
    ap.add_argument('--box-select', action='store_true',
                    help='tour/random-game: box selections in the game view (select, add with Shift, a dead unit)')
    ap.add_argument('--orders', action='store_true',
                    help='tour/random-game: orders through the real input path, each unit judged (fixture_driver.orders)')
    ap.add_argument('--scroll-check', action='store_true',
                    help='tour/random-game: the camera scrolled by arrow key and screen edge and zoomed by hot key and '
                         'wheel, each checked through the camera telemetry (fixture_driver.scroll_check)')
    ap.add_argument('--zoom-captures', type=int, nargs='*', default=[], metavar='P',
                    help='tour/random-game: once in the game set the camera zoom to each percent (100 = the original '
                         'farthest) and capture (as posix_game.py)')
    ap.add_argument('--cast', type=lambda v: v.split(','), default=[], metavar='NAME,...',
                    help='tour/random-game: cast each calamity (' + ', '.join(fixture_driver.CALAMITIES) + ') at the '
                         "camera's focus through the fixture's cast command and capture it (fixture_driver.cast_calamities)")
    ap.add_argument('--cast-offset', type=int, default=4, help="--cast: tiles east of the camera's focus")
    ap.add_argument('--capture-every', type=float, default=2.0, help='--cast: seconds between the captures')
    ap.add_argument('--cast-captures', type=int, default=6, help='--cast: captures per calamity at most')
    ap.add_argument('--ai-players', type=int, default=2)
    ap.add_argument('--engine-check', metavar='AI',
                    help="ai-game: fail unless every computer player's engine in the game log is this AI's id "
                         "(the gates: classic_lua, the lobby's Classic)")
    ap.add_argument('--map-size', default='Small')
    ap.add_argument('--map-type', default='Continental')
    ap.add_argument('--difficulty', default='Easy')
    ap.add_argument('--game-speed', default='Very Fast')
    ap.add_argument('--lobby', action='append', default=[], metavar='CONTROL=VALUE',
                    help="ai-game (and tour/random-game: the lobby then set up as ai-game's): any lobby combo")
    ap.add_argument('--lobby-check', action='append', default=[], metavar='CONTROL=0|1',
                    help='ai-game (and tour/random-game, as --lobby): a check box (215=1: Reveal Map)')
    ap.add_argument('--max-game-seconds', type=float, default=0, help='ai-game: stop at this game time (time-cap)')
    ap.add_argument('--time-factor', help='the harness clock: the game runs F (N/D, a decimal) x real time')
    ap.add_argument('--no-render', action='store_true', help="GX's null 3D device (EE_GX_NULL3D)")
    ap.add_argument('--render-key-ms', type=int, default=1000, help='with --no-render: one drawn scene every MS real ms')
    ap.add_argument('--seed', type=lambda v: int(v, 0), help='the start seed (EE_TEST_SEED)')
    ap.add_argument('--pt-rate', type=int, help='pin the PT rate (network.pt_rate.min = max = N)')
    a = ap.parse_args()
    if not 1 <= a.ai_players < VISIBLE_SLOTS:
        ap.error('--ai-players must be 1..7')
    if a.seed is not None and not 0 <= a.seed <= 0xffffffff:
        ap.error('--seed must fit in 32 bits')
    if a.time_factor:
        sys.path.insert(0, str(HERE))
        import timeshim
        try:
            timeshim.parse_factor(a.time_factor)
        except ValueError as error:
            ap.error(str(error))
    unknown = [n for n in a.cast if n not in fixture_driver.CALAMITIES]
    if unknown:
        ap.error(f'--cast: unknown calamities {unknown} (known: {", ".join(fixture_driver.CALAMITIES)})')
    if a.input_check and not a.play_seconds:
        ap.error('--input-check needs --play-seconds')
    if a.exercise in ('tour', 'random-game') and a.play_seconds is None:
        a.play_seconds = 0
    if a.exercise == 'scenes':
        import render_scenes
        name, _, session = (a.scenes or '').partition(':')
        found = [s for s in render_scenes.SETS.get(name, []) if s['name'] == session]
        if not found:
            ap.error(f'--scenes {a.scenes!r}: no such set:session in render_scenes.py')
        a.session = found[0]
    a.exe = a.exe.resolve()
    if not a.exe.exists():
        ap.error(f'{a.exe} does not exist: python -I tools/build_game.py --test-profile')
    a.out_kind = 'fixture_game'
    use_slot(a)
    return 0 if run(a)['result'] == 'PASS' else 1


if __name__ == '__main__':
    sys.exit(main())
