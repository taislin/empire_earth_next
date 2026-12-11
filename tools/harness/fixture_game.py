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
import re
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
    elif getattr(a, 'exercise', None) == 'iced':
        # custom_campaign pops up a modal "none found" (form 0xfffffffe) if Data/Campaigns has no non-builtin *.ssa
        camp_dir = STAGE / 'Data' / 'Campaigns'
        camp_dir.mkdir(parents=True, exist_ok=True)
        src_camp = camp_dir / 'AOCPacific.ssa'
        dst_camp = camp_dir / 'IcedTourCustom.ssa'
        if src_camp.is_file() and not dst_camp.exists():
            os.link(src_camp, dst_camp)
        elif not dst_camp.exists():
            dst_camp.write_bytes(b'')
    files = json.loads((tree / 'open_data.json').read_text()).get('files') if (tree / 'open_data.json').exists() else '?'
    print(f'data: {tree} ({files} files) staged in {STAGE}', flush=True)
    return pins


class Game(fixture_driver.Game):
    """The staged exe under the fixture; captures are window captures on Windows (fixture_driver.capture_frame)."""

    def __init__(self, a, out, label=None):
        env = harness_slot.game_env(os.environ, getattr(a, 'slot', None), label)
        for name in ('EE_TEST_TIME_FACTOR', 'EE_TEST_SEED', 'EE_TEST_NO_HUMAN_DEFEAT', 'EE_GX_NULL3D', 'EE_SIM_CAPTURE', 'EE_CONFIG',
                     'EE_DATA_ROOT', 'EE_RENDER_STATS', 'EE_TEST_FAKE_ADAPTER'):
            env.pop(name, None)   # only this run's switches
        env.update(getattr(a, 'extra_env', None) or {})   # a driver's own test switches (lan_game.py)
        if getattr(a, 'session', None) and a.session.get('render_stats'):
            env['EE_RENDER_STATS'] = str(a.session['render_stats'])
        if a.time_factor:
            env['EE_TEST_TIME_FACTOR'] = a.time_factor
        if a.seed is not None:
            env['EE_TEST_SEED'] = str(a.seed)
        if a.no_render:
            env['EE_GX_NULL3D'] = str(a.render_key_ms)
        if getattr(a, 'exercise', None) in ('scenes', 'iced') or a.seed is not None:
            # deterministic scenes/iced/seeded compares: the terrain's colour fractal seeded with 1, not the clock
            # (renderer/terrain_state.rs: set but empty, EE_SIM_CAPTURE opens no capture file)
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


def milestone(g, results, name, form, check=None, minimap=False, differ=None, view=None):
    """A milestone: the form on top, its frame captured (and checked: session_exercise.check_rendering). differ: the
    name of an earlier capture this one must differ from (a window that shows no new frame keeps its last picture).
    view: a function of the ui-state text naming the view this run shows (its identity, `view` in the milestone's row,
    which tools/iced_compare.py checks against the milestone's expected view on both runs)."""
    st = g.wait(lambda s: s['form'] == form, f'form {form} for {name}', 60)
    time.sleep(0.5)
    # frames drawn after the iced screens took this state (a loaded machine presented the in-game load screen at the
    # confirm dialog's capture, the closed civilization builder's pictures at gameplay's)
    wait_iced_synced(g, f'{name}: the iced screens drawn')
    pixels = fixture_driver.capture_frame(g, name)
    if differ is not None:
        before = (g.out / f'{differ}.bmp').read_bytes()
        if pixels == before:   # a running game changes its picture (units, the clock), if only a little (0.2%)
            raise RuntimeError(f'{name}: the window shows the same picture as {differ} (no new frame presented); '
                               f'GX errors: {gx_errors(g)}')
    raw = g.raw()
    (g.out / f'{name}.txt').write_text(raw, encoding='latin-1')
    post_st = fixture_driver.parse_state(raw)
    post_tel = fixture_driver.parse_telemetry(raw)
    post_box = fixture_driver.box_state(raw)
    if post_st.get('form') != form:
        raise RuntimeError(
            f'{name}: expected form {form} at capture time, got form {post_st.get("form")} '
            f'(stack {post_st.get("stack")}, iced_top_form {post_st.get("iced_top_form")})'
        )
    row = dict(milestone=name, form=post_st['form'], command=st['command'])
    if post_st.get('iced_top_form') is not None:
        row['iced_top_form'] = post_st['iced_top_form']
    if post_st.get('stack'):
        row['stack'] = post_st['stack']
    if post_st.get('editor_tab') is not None:
        row['editor_tab'] = post_st['editor_tab']
    if post_st.get('editor_trigger_sub') is not None:
        row['editor_trigger_sub'] = post_st['editor_trigger_sub']
    if post_st.get('editor_players_page') is not None:
        row['editor_players_page'] = post_st['editor_players_page']
    if post_st.get('editor_ui_hidden') is not None:
        row['editor_ui_hidden'] = post_st['editor_ui_hidden']
    if post_st.get('iced_editor_tab') is not None:
        row['iced_editor_tab'] = post_st['iced_editor_tab']
    if post_st.get('iced_trigger_sub') is not None:
        row['iced_trigger_sub'] = post_st['iced_trigger_sub']
    if post_st.get('iced_players_page') is not None:
        row['iced_players_page'] = post_st['iced_players_page']
    if post_st.get('iced_ui_hidden') is not None:
        row['iced_ui_hidden'] = post_st['iced_ui_hidden']
    if post_tel.get('ticks') is not None:
        row['pt'] = post_tel['ticks']
    if post_box.get('selection') is not None:
        row['selection'] = post_box['selection']
    if view is not None:
        row['view'] = view(raw)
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
    while (not st['iced'] or (iced_key is not None and not any(w['key'] == iced_key for w in st['iced'].values()))) \
            and time.monotonic() < end:
        time.sleep(0.2)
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


def view_moves(g, tiles=8.0):
    """The game view draws the world: the camera moved `tiles` east (fixture camera), the view must change (at most
    VIEW_MAX_SAME of its pixels as before); then moved back. A view whose 3D draws all fail keeps its last picture,
    lit and colourful, whatever the camera does (59b022549: the z buffer never cleared) -> evidence."""
    from session_exercise import view_unchanged_share
    home = fixture_driver.camera(g)
    before = (g.out / 'play.bmp').read_bytes()
    fixture_driver._command(g, f'camera {GAME} {round((home["tx"] + tiles) * 100)} {round(home["ty"] * 100)}',
                            ('camera-moved',), 'the camera moved east')
    time.sleep(2.0)
    after = fixture_driver.frame(g, 'view-moved')
    same = view_unchanged_share(after, before)
    fixture_driver._command(g, f'camera {GAME} {round(home["tx"] * 100)} {round(home["ty"] * 100)}',
                            ('camera-moved',), 'the camera moved back')
    g.note(f'VIEW MOVES: {same:.1%} of the view unchanged after the camera moved {tiles} tiles')
    if same > VIEW_MAX_SAME:
        raise RuntimeError(f'the game view did not follow the camera: {same:.1%} of it unchanged after a move of '
                           f'{tiles} tiles (most {VIEW_MAX_SAME:.0%}): no 3D drawn')
    return dict(unchanged=round(same, 4), tiles=tiles)


# the share of the game view that may stay the same after the camera moved 8 tiles (a drawn world: well under it)
VIEW_MAX_SAME = 0.8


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


def iced_layers_settle(g, form, screen, what, timeout=30):
    """With an iced screen up, waits until iced's screen stack (the game log's "iced: layers [...]") is `screen` alone
    and stays so: iced takes the toolkit's stack on its next pump, which runs on a window event, so after a quick open
    and close (the civilization builder civ_preempt opens and closes) it can still draw the closed screen a while.
    Pointer moves over the form (window events) make it pump; the stack must hold for 2 s with no new layers line."""
    end = time.monotonic() + timeout
    stable_since, seen = None, None
    n = 0
    while True:
        n += 1
        fixture_driver._command(g, f'pointer {form} {500 + n % 2 * 20} 300', ('pointer-moved',), what)
        layers = re.findall(r'iced: layers \[([^\]]*)\]', g.game_output())
        state = (len(layers), layers[-1] if layers else None)
        if state != seen:
            seen, stable_since = state, time.monotonic()
        if seen[1] == screen and time.monotonic() - stable_since >= 2.0:
            return
        if time.monotonic() > end:
            raise RuntimeError(f'{what}: iced draws [{seen[1]}], not [{screen}] alone')
        time.sleep(0.3)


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
    fixture_driver._command(g, f'halt {LOBBY} 0 {TOUR_HALT_GAMEPLAY_PT}', ('halted',), 'halt for gameplay')
    menu_trigger(g, 10, GAME, 'the game form', form=LOBBY, iced_key='start_game', timeout=150)
    g.note('UI ACTION Start Game queued')
    st = g.wait(lambda s: s['telemetry'].get('map') and s['telemetry'].get('ticks', 0) >= TOUR_HALT_GAMEPLAY_PT,
                f'PT {TOUR_HALT_GAMEPLAY_PT}', 180)
    tel = st['telemetry']
    if tel['world_players'] < 2:
        raise RuntimeError(f'only {tel["world_players"]} world players')
    summary['simulation'] = tel
    fixture_driver.civ_preempt(g)
    fixture_driver.dismiss(g, g.state())
    hud_iced = 'hud' in iced_switches(a)
    if hud_iced:
        iced_layers_settle(g, GAME, 'Hud', 'the HUD after the civilization builder')
    g.wait(
        lambda s: s['form'] == GAME and (not hud_iced or s.get('iced_top_form') == GAME),
        f'form {GAME}' + (f' (iced_top_form {GAME})' if hud_iced else '') + ' after civ preempt',
        30,
    )
    # the pointer at one place in both runs (the settle above moves it)
    fixture_driver._command(g, f'pointer {GAME} 500 300', ('pointer-moved',), 'the pointer for gameplay')
    time.sleep(0.5)
    fixture_driver._command(g, f'freeze {GAME} 1 {ICED_FROZEN_MS}', ('frozen',), 'freeze for gameplay')
    time.sleep(1.0)
    if hud_iced:   # the HUD drawn after the civilization builder closed (a stale frame showed its pictures)
        wait_iced_synced(g, 'the HUD for gameplay')
    milestone(g, results, 'gameplay', GAME, check=True, differ='random-map-setup')
    fixture_driver._command(g, f'freeze {GAME} 0 0', ('frozen',), 'unfreeze after gameplay')
    fixture_driver._command(g, f'halt {GAME} 0 0', ('halted',), 'unhalt after gameplay')
    g.note('GAME LAUNCHED: world rendered; physics ticks advancing')
    if a.play_seconds:
        played = fixture_driver.play(g, a, ai_game=False)
        summary['play'] = {k: v for k, v in played.items() if k != 'samples'}
        time.sleep(2)
        fixture_driver.dismiss(g, g.state())   # the form may open between the last sample and the capture
        milestone(g, results, 'play', GAME, check=True, minimap=a.play_seconds >= 10, differ='gameplay')
        if a.exercise == 'tour':
            summary['view_moves'] = view_moves(g)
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
MESSAGE_BOX = 0xfffffffe   # the message box (EEUIFError: FORM_MODAL_DIALOG = u32::MAX - 1)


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
    """The fixture's clickevent (the control whose button-up event is the screen event code), then a form of then.
    A model-backed screen has no toolkit control: its iced button (SCREEN_CLICK_KEYS) is clicked instead."""
    key = SCREEN_CLICK_KEYS.get((form, code))
    if key is not None:
        listing = iced_listing(g, form, True, settle=10, keys=(key,))
        match = [i for i, w in listing.items() if w['key'] == key]
        if match:
            seq = g.command(f'iclick {form} {match[0]}')
            st = g.wait(lambda s: s['command'] >= seq and s['form'] in then, what, timeout)
            if g.verdict(seq) not in (None, 'iced-clicked'):
                raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r}')
            g.note(f'UI {what}: form {form} iclick {key} -> form {st["form"]}')
            return st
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


def pclick(g, form, x, y, what, settle=1.5):
    """A person's left click at the form's logical pixel (x, y). The window's events reach the top iced screen
    first, so where the screen draws a widget under the point (its probed rectangle; the smallest of those there)
    the click is that widget's (iclick); elsewhere, or with no iced screen, it is the toolkit's hit test (lclick: the
    fixture's input reaches the toolkit only, under any iced screen)."""
    under = sorted((w['rect'][2] * w['rect'][3], i, w['key']) for i, w in g.state()['iced'].items()
                   if w['rect'][0] <= x < w['rect'][0] + w['rect'][2] and w['rect'][1] <= y < w['rect'][1] + w['rect'][3])
    if not under:
        lclick(g, form, x, y, what, settle)
        return
    _, index, key = under[0]
    # the game's pointer to the point first, as the person's hand puts it there (the captures show it)
    seq = g.command(f'pointer {form} {int(x)} {int(y)} 0')
    g.wait(lambda s: s['command'] >= seq, what, 30)
    seq = g.command(f'iclick {form} {index}')
    g.wait(lambda s: s['command'] >= seq, what, 30)
    if g.verdict(seq) not in (None, 'iced-clicked'):
        raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r} for iclick {key}')
    time.sleep(settle)
    g.note(f'UI {what}: iclick {key} at {int(x)},{int(y)}')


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


def assert_civ_builder_list_not_blank(frame):
    """Verify the Civ Builder 'Available Bonuses' list (control type 1011) rendered visible item text."""
    if os.environ.get('EE_TEST_BLANK_GLYPHS'):
        return
    w, h, at = bmp_pixels(frame)
    x0, x1 = int(0.505 * w), int(0.735 * w)
    y0, y1 = int(0.250 * h), int(0.760 * h)
    dark = total = 0
    for y in range(y0, y1, 2):
        for x in range(x0, x1, 2):
            total += 1
            if sum(at(x, y)) < 420:
                dark += 1
    share = (dark / total) if total else 0.0
    if share < 0.01:
        raise RuntimeError(
            f'civ-builder: Available Bonuses list appears blank ({dark}/{total} dark pixels, {share * 100:.2f}% < 1.0%)'
        )


def editor_players(g, results, form):
    """The editor's Players tab (a full-view tab: its own background, Scenfull, over the whole window and no 3D view):
    its frame, then a player's epoch list opened and closed again. Issue #8's checks: the tab's background covers the
    game view and, on a wide window, the strip right of the original's 1024 columns (else both keep the picture under
    them: the map, the loading screen), and the closed list's pixels are drawn over again (else the list stays)."""
    w, h = fixture_driver.window_state(g)['window'] or (1024, 768)
    iced_editor = bool(g.state()['iced'])
    pclick(g, form, 236, h - 18, 'the players tab')
    if iced_editor:   # the iced tab's first frame (its Scenfull tiles load on its first open)
        start = time.monotonic()
        iced_listing(g, form, True, settle=30, keys=('esub_players_general',))
        g.note(f'UI the iced players tab drawn after {time.monotonic() - start:.1f} s more')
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
    pclick(g, form, 640, 147, 'an epoch list opened')
    wait_combo_view(g, 'combo_open', 'the players tab')
    opened = milestone(g, results, 'editor-players-list', form, differ='editor-players')
    pclick(g, form, 640, 147, 'the epoch list closed')
    wait_combo_view(g, 'combo_closed', 'the players tab')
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
    editor_players_controls(g, results, form)
    # the other tabs' frames, for the eye (elevation, terrain, units, triggers, instructions: 44 pixels apart)
    for tab, name in ((1, 'elevation'), (2, 'terrain'), (3, 'units'), (4, 'triggers'), (6, 'instructions')):
        pclick(g, form, 44 * tab + 15, h - 18, f'the {name} tab')
        milestone(g, results, f'editor-{name}', form)
    pclick(g, form, 15, h - 18, 'the map tab again')
    again = milestone(g, results, 'editor-map-again', form)
    editor_map_mode(g, results, form)
    if w > 1100:   # the map tab's game view and bottom panel reach the right edge: the tab's picture is gone there
        for name, box in (('right view', (1028, 0, w, 600)), ('right panel', (1080, 620, w, h - 10))):
            n, of = changed(closed, again, box)
            if n < of // 2:
                raise RuntimeError(f'the map tab: its {name} was not drawn ({n} of {of} pixels changed)')
            checks[name] = f'{n}/{of}'
        g.note(f'EDITOR MAP PASS: {checks}')


def checked_boxes(raw):
    """The toolkit's checked check boxes and radios of the top form (ui-state `check <index> 1` lines)."""
    return {line.split()[1] for line in raw.splitlines() if line.startswith('check ') and line.split()[2:3] == ['1']}


def editor_players_controls(g, results, form):
    """The Players tab's AI page as a person uses it (P3-5b): a click on the All Players row's Active box checks the
    toolkit's box (one more checked box in the form's `check` lines) and clicks on its citizen track page the toolkit's
    slider (the thumb moves); a click on the box again unchecks it. Then back to page 1."""
    _, win_h = g.state().get('window') or (1024, 768)
    s = win_h / 768
    pclick(g, form, int(375 * s), int(12 * s), 'the AI Settings page')
    iced_listing(g, form, bool(g.state()['iced']), settle=10, keys=('esub_players_ai_check',))
    before = checked_boxes(g.raw())
    frame0 = fixture_driver.capture_frame(g, 'editor-players-ai-before')
    pclick(g, form, int(192 * s), int(84 * s), 'the Active box')
    time.sleep(1.0)
    after = checked_boxes(g.raw())
    if len(after - before) != 1 or before - after:
        raise RuntimeError(f'the AI page: the Active box did not check the toolkit box ({sorted(before)} -> '
                           f'{sorted(after)})')
    for _ in range(6):
        pclick(g, form, int(676 * s), int(84 * s), 'the citizen track', settle=0.5)
    time.sleep(1.0)
    frame1 = milestone(g, results, 'editor-players-ai-edited', form)
    n, of = changed(frame0, frame1, (int(570 * s), int(74 * s), int(690 * s), int(94 * s)), step=1)
    if n < 20:
        raise RuntimeError(f'the AI page: the citizen slider did not move ({n} of {of} pixels changed)')
    pclick(g, form, int(192 * s), int(84 * s), 'the Active box again')
    time.sleep(1.0)
    if checked_boxes(g.raw()) != before:
        raise RuntimeError('the AI page: a second click did not uncheck the Active box')
    results[-1]['checks'] = dict(active='checked and unchecked', slider=f'{n}/{of}')
    g.note(f'EDITOR AI PASS: {results[-1]["checks"]}')
    pclick(g, form, int(75 * s), int(12 * s), 'Player Page 1 again')
    time.sleep(1.0)


def editor_map_mode(g, results, form):
    """The map tab's radios as a person uses them (P3-5b): Random shows the random map's boxes (its size and style
    in place of the width, height, terrain and elevation file: two combo boxes, not four; captured), Blank shows the
    blank map's again."""
    def combos():
        return sum(1 for w in g.state()['iced'].values() if w['key'] == 'se_map_combo')

    def combos_become(want, timeout=30):
        """The boxes once they number `want` (a loaded machine shows the switch seconds late), or as they stand then."""
        end = time.monotonic() + timeout
        n = combos()
        while n != want and time.monotonic() < end:
            time.sleep(0.25)
            n = combos()
        return n
    if not g.state()['iced']:
        return
    _, win_h = g.state().get('window') or (1024, 768)
    s = win_h / 768
    blank = combos()
    pclick(g, form, int(60 * s), int(646 * s), 'the Random radio')
    random = combos_become(2)
    time.sleep(0.5)
    milestone(g, results, 'editor-map-random', form)
    pclick(g, form, int(60 * s), int(626 * s), 'the Blank radio')
    again = combos_become(4)
    if (blank, random, again) != (4, 2, 4):
        raise RuntimeError(f'the map tab: the radios did not switch its boxes ({blank}, {random}, {again} boxes)')
    g.note(f'EDITOR MAP MODE PASS: blank {blank}, random {random} combo boxes')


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


# the iced exercise (docs/progress/iced-migration-plan.md, "Fixture coverage"): every iced screen reached, listed,
# clicked and captured, with its switch off (the toolkit) or on, so tools/iced_compare.py covers them all. Each step is
# a button of the form on top: the iced widget (iclick by its probe key) when the form's screen is iced, else the
# toolkit's screen event that button sends (the fixture's screenevent). A form whose switch is on must list the key.
ICED_SWITCH = {12: 'main_menu', 5: 'settings', 6: 'single_player', 8: 'campaign', 34: 'custom_campaign',
               33: 'campaign_scenario', 35: 'civ_choice', 19: 'scenario_intro', 13: 'load_save', 4: 'load_save',
               20: 'scenario_picker', 23: 'splash', 26: 'random_map', 11: 'hud', 28: 'pause_menu', 29: 'chat_log',
               18: 'chat_input', 27: 'diplomacy', 3: 'save_game', 25: 'post_game', 9: 'game_tools',
               7: 'civ_builder', 15: 'civ_builder', 16: 'civ_builder', 17: 'civ_builder', 24: 'campaign_editor',
               MESSAGE_BOX: 'modal_dialog'}
PLAY_CAMPAIGN, SP_LOAD, IN_GAME_LOAD, SCENARIO_LOAD, CUSTOM_CAMPAIGN, CAMPAIGN_SCENARIO, CIV_CHOICE, SCENARIO_INTRO, SPLASH = \
    8, 13, 4, 20, 34, 33, 35, 19, 23
PAUSE, CHAT_LOG, CHAT_INPUT, DIPLOMACY, SAVE_GAME, POST_GAME, CIV_BUILDER, CIV_NAME, CIV_SAVE, CIV_LOAD = \
    28, 29, 18, 27, 3, 25, 7, 15, 16, 17
EV = dict(main_single=0x0c02, sp_main=0x0606, sp_campaign=0x0602, sp_random=0x0607, sp_load=0x0605,
          pc_back=0x0801, pc_campaign_1=0x0802, pc_campaign_2=0x0803, pc_custom=0x0807, cc_cancel=0x2205,
          cs_start=0x2106, cs_back=0x2107, pdcs_ok=0x2304, pdcs_cancel=0x2305,
          si_back=0x1303, si_briefing=0x1304, si_hints=0x1305, si_history=0x1306, si_map=0x1307,
          mg_civ=0x0b08, mg_options=0x0b0b, mg_chat=0x0b09, mg_diplomacy=0x0b0a, mg_prev=0x0b26,
          go_return=0x1c01, go_resign=0x1c02, go_load=0x1c05, go_save=0x1c06, go_prev=0x1c08, go_resign_yes=0x1c10, go_exit_yes=0x1c13,
          cl_close=0x1d02, ch_escape=0x120a, ds_cancel=0x1b08, sl_cancel=0x0307,
          pgs_summary=0x1901, pgs_timeline=0x1902, pgs_military=0x1903, pgs_economy=0x1904,
          pgs_epoch=0x1905, pgs_society=0x1906, pgs_misc=0x1907, pgs_exit=0x1908,
          editors_open=0x0901, editors_scenario=0x0902, editors_campaign=0x0903, editors_main=0x0904,
          editors_civ=0x0905, cb_show_name=0x0701, cb_show_load=0x0703, cb_show_save=0x0705,
          cb_cancel_save=0x0706, cb_cancel_load=0x0707, cb_cancel_name=0x0708,
          cb_cancel=0x0710, ce_main=0x180d, go_settings=0x1c0b)
TOUR_HALT_GAMEPLAY_PT = 30
ICED_HALT_HUD_PT = 30
# the HUD's selection states' ticks: each 1,000 PTs past the one before, past the lag of an input given while halted
# (about 32 PTs a second halted: a milestone's capture holds some 10 s)
ICED_HALT_SELECTED_PT = 1000
ICED_HALT_ONE_UNIT_PT = 2000
ICED_HALT_BUILDING_PT = 3000
# the Citizen clicks checked (hud-training-queue), or later when the server has scheduled them past it (the server runs
# on while halted: a loaded machine's slow clicks and captures leave it further ahead); short of the milestone's tick by
# ICED_HALT_CHECK_ROOM at most
ICED_HALT_TRAINING_CHECK_PT = 3600
ICED_HALT_CHECK_ROOM = 100
ICED_HALT_TRAINING_PT = 4000
# the quit to the post-game summary: the communications ticks held at this server tick (the test profile's commhold)
# from the hud-training-queue milestone on, so the quit given while halted executes here in every run (the summary's
# end time and timeline); past ICED_HALT_TRAINING_PT and the lag the server has at that milestone (some 400 PTs)
ICED_EXIT_PT = 5000
ICED_PT_PER_CT = 8   # PTs per communications tick when the telemetry has no local server pace (a 44 PT/s run has 15)
ICED_TRAINED = 4   # citizens queued at the capitol (about 600 PTs each: the queue still trains at the milestone)
ICED_CITIZEN_BUTTON = (246 / 1024, 674 / 768)   # the capitol's Citizen: the command grid's second button (control 79)
ICED_CAPITOL_TYPE = 0x29   # kUnitTypeCapitol (ee/EEUnitClassIDs.h)
ICED_FROZEN_MS = 10000
DIK_C = 46
# The pace the HUD milestones assume. Left to itself, the server's CPU tuning (ee_net tune.rs tune_for_slow_cpu) sets
# the PTs a second from the physics' average tick work in whole ms, 1000 / (ms * 3.33) narrowed to a byte as the
# original did: 1 ms -> 300 -> 44 PT/s, 2 ms -> 150 -> 125 (the maximum). A physics tick that averages 2 ms or more
# (a slower build, or a machine busy with other games) almost triples the rate, and the server, which runs on in real
# time while the simulation is halted, then stands thousands of PTs ahead: the inputs given while halted land past
# their milestone ticks (Wave 5's media table scan, 8a38841b3: the second HUD selection missed its tick, the server
# at PT 23282 by hud-training-queue against some 4400). So the exercise pins the rate (--pt-rate, unless given) at
# ICED_PT_RATE, the healthy 44's pace (15 PTs a communications tick) just under it: a 1 ms tick's 44 is then cut to
# the maximum, not counted as a slow CPU (a pin at 44 would count it, and report the local player as lagging). The
# server's lead over the halted simulation at each HUD milestone is checked against ICED_MAX_LEAD (a healthy run:
# some 150 to 450 PTs).
ICED_PT_RATE = 43
ICED_MAX_LEAD = 900
# The server's lead over the halted simulation, capped: at each HUD halt the communications ticks are held (commhold)
# this far past the halt's tick, so a halt that lasts long (a loaded machine's slow box selection and capture: 16 s at
# 43 PTs a second is 690 PTs) leaves the server no further ahead than a healthy run's lead (some 150 to 450 PTs: the
# hold never binds there). An input given while halted then executes by the cap's tick at the latest.
ICED_LEAD_CAP = 600


def check_iced_pace(pace):
    """A HUD milestone's pace (hold_at's `pace`: the PT, the server's PT and lead, the PT rate, the PTs a communications
    tick, the average physics tick) -> raises when the server runs further ahead of the halted simulation than a
    healthy run does, naming the pace that put it there."""
    lead = pace.get('lead')
    if lead is None or lead <= ICED_MAX_LEAD:
        return
    raise RuntimeError(
        f'iced_tour: {pace["milestone"]}: the server stands {lead} PTs ahead of the halted simulation (PT {pace["pt"]}, '
        f'server PT {pace["server_pt"]}; at most {ICED_MAX_LEAD} in a healthy run) at {pace["pt_rate"]} PTs a second, '
        f'{pace["per_ct"]} a communications tick, the physics tick averaging {pace["tick_ms"]} ms: a slower physics '
        f'tick (2 ms or more on average) almost triples the PT rate (tune_for_slow_cpu), and the inputs given while '
        f'halted then land past their milestones')


def iced_check_tick(pt, due, per_ct):
    """The halt of a check no capture compares (hud-training-queue's clicks landed): `pt`, or, when the server has
    scheduled the input (`due`, its PT) at or past it, the next communications tick after the input's and one more
    (the server stands further ahead of a simulation halted longer: a loaded machine's slower clicks and captures)."""
    return max(pt, due + 2 * per_ct)


# The game's ui_iced switches (crates/ee_game/src/app/settings.rs), all on by default since Phase 3
# (docs/progress/iced-phase3-plan.md): a run draws the toolkit's form only where it pins ui_iced.<screen>=false.
ICED_SWITCHES = ('main_menu', 'single_player', 'settings', 'random_map', 'campaign', 'load_save', 'scenario_picker',
                 'pause_menu', 'chat_log', 'post_game', 'civ_builder', 'hud', 'save_game', 'game_tools',
                 'scenario_intro', 'diplomacy', 'scenario_editor', 'custom_campaign', 'campaign_scenario',
                 'civ_choice', 'chat_input', 'splash', 'editor_subscreens', 'campaign_editor', 'editor_triggers',
                 'lan_lobby', 'won_internet', 'won_dialogs', 'won_staging', 'modal_dialog')


# The model-backed screens (docs/progress/iced-phase3-plan.md, "The pattern"; crates/ee_game/src/iced_ui/nav.rs): no
# toolkit form, so iced always draws them, whatever their switch says.
MODEL_BACKED = ('main_menu', 'game_tools', 'single_player', 'campaign', 'custom_campaign', 'campaign_scenario',
                'civ_choice', 'civ_builder', 'random_map')
# The model-backed game tools' buttons the editor exercises click (its screen events' iced keys).
SCREEN_CLICK_KEYS = {(EDITORS, EDITORS_SCENARIO_EDITOR): 'scenario_editor',
                     (EDITORS, CAMPAIGN_EDITOR_OPEN): 'campaign_editor'}


def iced_count(raw, name):
    """The fixture's `<name> <n>` line (iced_pumps, iced_drawn): n, or None without the line."""
    for line in raw.splitlines():
        part = line.split()
        if part[:1] == [name] and len(part) >= 2:
            return int(part[1])
    return None


def wait_iced_synced(g, what, frames=2, timeout=60):
    """Waits until the UI thread finished a pump of the iced screens begun after this call (they took the game's
    state as it stands now: the pump copies the toolkit's stack and the screens' snapshots) and the graphics thread
    then drew `frames` frames (a capture shows that state). A loaded machine can hold the pump back for seconds, so a
    capture after a fixed sleep could show the screen as it was before (the multiplayer loading screen without its
    full bars, a lobby without its dialog). Nothing to wait for without iced (no iced_pumps line)."""
    start = iced_count(g.raw(), 'iced_pumps')
    if start is None:
        return
    end = time.monotonic() + timeout
    drawn = None
    while True:
        raw = g.raw()
        pumps, now = iced_count(raw, 'iced_pumps'), iced_count(raw, 'iced_drawn')
        if drawn is None and pumps is not None and pumps >= start + 2:
            drawn = now
        if drawn is not None and now is not None and now >= drawn + frames:
            return
        if time.monotonic() > end:
            raise RuntimeError(f'{what}: the iced screens not synced (pumps {start} -> {pumps}, drawn {drawn} -> {now}) '
                               f'within {timeout} s')
        time.sleep(0.1)


def wait_iced_help(g, what, timeout=30):
    """Waits until the graphics thread drew the top iced screen's help banner (the ui-state's `iced_help 1`: the
    pointer rested over a control the screen's help delay)."""
    g.wait(lambda s: 'iced_help 1' in g.raw(), what, timeout)


def iced_switches(a):
    """The ui_iced switches on in the run: every switch (the game's default), less those it pins off
    (--config ui_iced.<screen>=false); the last pin of a switch wins, as in the config file. A model-backed screen's
    is always on."""
    on = set(ICED_SWITCHES)
    for c in a.config:
        c = c.replace(' ', '')
        if not c.startswith('ui_iced.') or '=' not in c:
            continue
        key, value = c.split('=', 1)
        key = key.split('.', 1)[1]
        if value.lower() in ('true', '1', 'yes'):
            on.add(key)
        else:
            on.discard(key)
    on.update(MODEL_BACKED)
    return on


def iced_listing(g, form, wanted, settle=60.0, keys=None):
    """The top form's iced widgets once its screen has drawn ({index: {key, rect}}; empty for a toolkit form).
    When `keys` is given and `wanted` is true, waits up to `settle` s for one of `keys` to appear so a stale listing
    from the previous form on the frame of a transition does not cause a spurious miss. The wait ends at the listing:
    iced takes the toolkit's new form on the UI thread's next pump, which a loaded machine can hold back for over
    10 s (the pause menu opened again in a gate run: no pump within the fixture's 2 s, no listing within 10 s)."""
    st = g.wait(lambda s: s['form'] == form, f'form {form}', 60)
    end = time.monotonic() + (settle if wanted else 0.5)
    while time.monotonic() < end:
        listing = st['iced']
        if listing and (not keys or any(w['key'] in keys for w in listing.values())):
            return listing
        time.sleep(0.2)
        st = g.state()
    return st['iced']


def press(g, a, coverage, form, key, event, then, what, timeout=60):
    """A button of form: its iced widget `key` (iclick) when the form's screen is iced, else the toolkit's screen
    event `event` (screenevent). Then a form of `then` on top -> the state. Records the form's listing in coverage."""
    wanted = ICED_SWITCH.get(form) in iced_switches(a)
    listing = iced_listing(g, form, wanted, keys=(key,))
    keys = sorted({w['key'] for w in listing.values()})
    seen = coverage.setdefault(str(form), dict(switch=ICED_SWITCH.get(form), iced=bool(listing), keys=keys, clicked=[]))
    if wanted and not listing:
        raise RuntimeError(f'{what}: form {form} ({ICED_SWITCH[form]} on) lists no iced widget')
    match = [i for i, w in listing.items() if w['key'] == key]
    if listing and not match:
        raise RuntimeError(f'{what}: no iced widget {key!r} on form {form}: {keys}')
    if match:
        seq, want, how = g.command(f'iclick {form} {match[0]}'), 'iced-clicked', f'iclick {key}'
        seen['clicked'].append(key)
    else:
        seq, want, how = g.command(f'screenevent {form} {event}'), 'screen-event', f'screenevent {event:#x}'
    st = g.wait(lambda s: s['command'] >= seq and s['form'] in then, what, timeout)
    end = time.monotonic() + 5
    while g.verdict(seq) is None and time.monotonic() < end:
        time.sleep(0.1)
    if g.verdict(seq) != want:
        raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r} for {how} on form {form}')
    g.note(f'UI {what}: form {form} {how} -> form {st["form"]}')
    return st


def editor_tab(g, a, coverage, form, tab, keys, what):
    """An editor tab: its iced tab button (one of `keys`: the main shell's, the sub-dialogs') when the editor's screen
    lists one, else the scripted editor's `tab N` (editorstep)."""
    wanted = bool(iced_switches(a) & {'scenario_editor', 'editor_subscreens', 'editor_triggers'})
    listing = iced_listing(g, form, wanted, keys=keys)
    seen = coverage.setdefault('editor', dict(switch='scenario_editor/editor_subscreens/editor_triggers', keys=[],
                                              clicked=[]))
    seen['keys'] = sorted(set(seen['keys']) | {w['key'] for w in listing.values()})
    match = [(i, w['key']) for i, w in listing.items() if w['key'] in keys]
    if match:
        seq = g.command(f'iclick {form} {match[0][0]}')
        g.wait(lambda s: s['command'] >= seq and s.get('editor_tab') == tab, what, 30)
        if g.verdict(seq) not in (None, 'iced-clicked'):
            raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r} for iclick {match[0][1]}')
        seen['clicked'].append(match[0][1])
        g.note(f'UI {what}: iclick {match[0][1]}')
    else:
        editor_step(g, form, f'tab {tab}')
        g.wait(lambda s: s.get('editor_tab') == tab, what, 30)
    time.sleep(2)


def editor_trigger_sub(g, a, coverage, form, sub_idx, key, what):
    """A trigger-editor sub-tab (`Trigger`/`Condition`/`Effect`/`Object`/`Area`): clicks its iced sub-tab button when
    `editor_triggers` is active, else runs `editorstep trigger N`."""
    wanted = bool(iced_switches(a) & {'editor_triggers'})
    listing = iced_listing(g, form, wanted, keys=(key,))
    seen = coverage.setdefault('editor', dict(switch='scenario_editor/editor_subscreens/editor_triggers', keys=[],
                                              clicked=[]))
    seen['keys'] = sorted(set(seen['keys']) | {w['key'] for w in listing.values()})
    match = [(i, w['key']) for i, w in listing.items() if w['key'] == key]
    if match:
        seq = g.command(f'iclick {form} {match[0][0]}')
        g.wait(lambda s: s['command'] >= seq and s.get('editor_trigger_sub') == sub_idx, what, 30)
        if g.verdict(seq) not in (None, 'iced-clicked'):
            raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r} for iclick {match[0][1]}')
        seen['clicked'].append(match[0][1])
        g.note(f'UI {what}: iclick {match[0][1]}')
    else:
        editor_step(g, form, f'trigger {sub_idx}')
        g.wait(lambda s: s.get('editor_trigger_sub') == sub_idx, what, 30)
    time.sleep(1.5)


def editor_trigger_new_entry(g, a, coverage, form, what):
    """Create a live entry on the active trigger sub-tab so the detail workbench (conditions/effects/objects/areas) renders."""
    wanted = bool(iced_switches(a) & {'editor_triggers'})
    listing = iced_listing(g, form, wanted, keys=('et_btn_new',))
    seen = coverage.setdefault('editor', dict(switch='scenario_editor/editor_subscreens/editor_triggers', keys=[],
                                              clicked=[]))
    seen['keys'] = sorted(set(seen['keys']) | {w['key'] for w in listing.values()})
    match = [(i, w['key']) for i, w in listing.items() if w['key'] == 'et_btn_new']
    if match:
        seq = g.command(f'iclick {form} {match[0][0]}')
        g.wait(lambda s: s['command'] >= seq, what, 30)
        if g.verdict(seq) not in (None, 'iced-clicked'):
            raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r} for iclick {match[0][1]}')
        seen['clicked'].append(match[0][1])
        g.note(f'UI {what}: iclick {match[0][1]}')
    else:
        editor_step(g, form, 'newentry')
    time.sleep(1.0)


def editor_players_page(g, a, coverage, form, page_idx, key, what):
    """Switch to one of the 5 Players sub-pages (0=Page1, 1=Page2, 2=AI, 3=Tech, 4=Options/Diplomacy)."""
    wanted = bool(iced_switches(a) & {'editor_subscreens'})
    listing = iced_listing(g, form, wanted, keys=(key,))
    seen = coverage.setdefault('editor', dict(switch='scenario_editor/editor_subscreens/editor_triggers', keys=[],
                                              clicked=[]))
    seen['keys'] = sorted(set(seen['keys']) | {w['key'] for w in listing.values()})
    match = [(i, w['key']) for i, w in listing.items() if w['key'] == key]
    if match:
        seq = g.command(f'iclick {form} {match[0][0]}')
        g.wait(lambda s: s['command'] >= seq, what, 30)
        if g.verdict(seq) not in (None, 'iced-clicked'):
            raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r} for iclick {match[0][1]}')
        seen['clicked'].append(match[0][1])
        g.note(f'UI {what}: iclick {match[0][1]}')
    else:
        # Top 5 EESETab buttons: x = 0, 151, 302, 453, 604; w = 150, h = 25 (screens/editor_players.rs:678-688).
        lclick(g, form, 75 + page_idx * 151, 12, what, settle=0.5)
    time.sleep(1.5)


def editor_toggle_hide_ui(g, a, coverage, form, what):
    """Toggle the Scenario Editor Hide UI checkbox (849, 718, 20x20) on the Triggers tab."""
    wanted = bool(iced_switches(a) & {'editor_triggers', 'scenario_editor'})
    listing = iced_listing(g, form, wanted, keys=('et_chk_hide_ui', 'se_chk_hide_ui'))
    seen = coverage.setdefault('editor', dict(switch='scenario_editor/editor_subscreens/editor_triggers', keys=[],
                                              clicked=[]))
    seen['keys'] = sorted(set(seen['keys']) | {w['key'] for w in listing.values()})
    match = [(i, w['key']) for i, w in listing.items() if w['key'] in ('et_chk_hide_ui', 'se_chk_hide_ui')]
    if match:
        seq = g.command(f'iclick {form} {match[0][0]}')
        g.wait(lambda s: s['command'] >= seq, what, 30)
        if g.verdict(seq) not in (None, 'iced-clicked'):
            raise RuntimeError(f'{what}: the fixture says {g.verdict(seq)!r} for iclick {match[0][1]}')
        seen['clicked'].append(match[0][1])
        g.note(f'UI {what}: iclick {match[0][1]}')
    else:
        # Click left side of Hide UI checkbox (849..869, 718..738) strictly left of the minimap (x >= 854.16).
        lclick(g, form, 851, 728, what, settle=0.5)
    time.sleep(1.5)
    # the live round trip: the toolkit's game view hidden (606 high) or shown (447), and the iced triggers screen
    # drawing only its box when hidden, its panels again when shown
    hide = what.endswith(' on')
    view = ' '.join(editor_step(g, form, 'view'))
    if f'hidden={int(hide)}' not in view:
        raise RuntimeError(f"{what}: the toolkit editor's view says {view!r}")
    if wanted and iced_switches(a) & {'editor_triggers'}:
        keys = {w['key'] for w in g.state()['iced'].values()}
        panels = any(k.startswith('et_') and k != 'et_chk_hide_ui' for k in keys)
        if 'et_chk_hide_ui' not in keys or panels == hide:
            raise RuntimeError(f'{what}: the iced triggers screen draws {sorted(keys)} (panels expected {not hide})')
    g.note(f'UI {what}: the toolkit view {view}; the iced screen follows')


# The views a forced or opened state shows, from the ui-state text (milestone(view=...)): the toolkit's own state
# line, and, when an iced screen draws (its probed widgets listed), the iced widgets that view draws, so a run whose
# iced screen shows another view names that one instead.
MODAL_DIALOG_KEYS = {'message': {'ok'}, 'question': {'ok', 'no'}, 'yes_no_cancel': {'ok', 'no', 'cancel'},
                     'password': {'input', 'ok'}, 'cancel': {'cancel'}}
# The forced message boxes (the fixture's `dialog <form> <kind>`, fixture/force.rs): milestone, kind, mode, the
# button that closes it, that button's centre at 1024 x 768 (screens/dialog.rs open's layout)
FORCED_DIALOGS = (('modal-message', 0, 'message', 'ok', (512, 478)),
                  ('modal-yes-no-cancel', 2, 'yes_no_cancel', 'cancel', (638, 478)),
                  ('modal-password', 3, 'password', 'ok', (512, 478)),
                  ('modal-cancel', 4, 'cancel', 'cancel', (512, 478)))
RANDOM_MAP_COMBO = ('map_size', (644.5 / 1024, 170 / 768))   # the Map Size combo box: its iced key, its box's centre


def iced_keys(raw):
    return {line.split()[2] for line in raw.splitlines() if line.split()[:1] == ['iced'] and len(line.split()) >= 3}


def modal_dialog_view(raw):
    """'modal_dialog:<mode>' (the toolkit box's mode line), '...:iced=<keys>' when the iced box draws other buttons."""
    modes = [line.split()[2] for line in raw.splitlines() if line.split()[:2] == ['modal_dialog', 'mode']]
    if not modes:
        return 'none'
    view = f'modal_dialog:{modes[-1]}'
    keys = iced_keys(raw)
    if keys and keys != MODAL_DIALOG_KEYS.get(modes[-1]):
        view += ':iced=' + ','.join(sorted(keys))
    return view


def combo_open_view(raw):
    """'combo_open' when the run's drawn random map shows an open drop-down (the iced popup, or with no iced screen
    the toolkit combo box's open list), else 'combo_closed'."""
    keys = iced_keys(raw)
    if keys:
        return 'combo_open' if 'combo_popup' in keys else 'combo_closed'
    return 'combo_open' if any(line.split()[:1] == ['comboopen'] for line in raw.splitlines()) else 'combo_closed'


CHAT_RADIO_KEYS = {'ally', 'all', 'enemy', 'custom'}   # the iced chat input's recipient radios (chat_input.rs)


def chat_input_view(raw):
    """'chat_input:observer' when the toolkit's chat input was opened as an observer's (the fixture's line: the
    observer answer yes and none of its four recipient radios shown) and, when iced draws, no iced radio either;
    'chat_input:player' with the radios; '...:iced=<keys>' when the iced screen draws other widgets."""
    lines = [line.split() for line in raw.splitlines() if line.split()[:2] == ['chat_input', 'observer']]
    if not lines or len(lines[-1]) < 5:
        return 'none'
    observer, radios = lines[-1][2] == '1', int(lines[-1][4])
    view = 'chat_input:observer' if observer and radios == 0 else f'chat_input:player radios {radios}'
    keys = iced_keys(raw)
    if keys and (keys & CHAT_RADIO_KEYS) != (set() if observer else CHAT_RADIO_KEYS):
        view += ':iced=' + ','.join(sorted(keys))
    return view


def forced_dialogs(g, a, cov, results):
    """Each message box mode the game shows, forced over the main menu (fixture `dialog`), captured, then closed by
    its own button (the iced one when the iced box draws)."""
    wanted = ICED_SWITCH.get(MESSAGE_BOX) in iced_switches(a)
    for name, kind, mode, close_key, (cx, cy) in FORCED_DIALOGS:
        g.wait(lambda s: s['form'] == MAIN, f'the main menu for {name}', 60)
        seq = g.command(f'dialog {MAIN} {kind}')
        g.wait(lambda s: s['command'] >= seq and s['form'] == MESSAGE_BOX, f'{name}: the message box', 60)
        end = time.monotonic() + 5
        while g.verdict(seq) is None and time.monotonic() < end:
            time.sleep(0.1)
        if g.verdict(seq) != 'dialog-shown':
            raise RuntimeError(f'{name}: the fixture says {g.verdict(seq)!r} for dialog {MAIN} {kind}')
        listing = iced_listing(g, MESSAGE_BOX, wanted, keys=(close_key,))
        if wanted and not listing:
            raise RuntimeError(f'{name}: form {MESSAGE_BOX} (modal_dialog on) lists no iced widget')
        time.sleep(1)
        milestone(g, results, name, MESSAGE_BOX, view=modal_dialog_view)
        if results[-1]['view'] != f'modal_dialog:{mode}':
            raise RuntimeError(f'{name}: the run shows {results[-1]["view"]!r}, not modal_dialog:{mode}')
        listing = iced_listing(g, MESSAGE_BOX, wanted, keys=(close_key,))
        match = [i for i, w in listing.items() if w['key'] == close_key]
        seen = cov.setdefault(str(MESSAGE_BOX), dict(switch=ICED_SWITCH.get(MESSAGE_BOX), iced=bool(listing),
                                                     keys=sorted({w['key'] for w in listing.values()}), clicked=[]))
        if match:
            seq = g.command(f'iclick {MESSAGE_BOX} {match[0]}')
            seen['clicked'].append(close_key)
        else:
            win_w, win_h = g.state().get('window') or (1024, 768)
            seq = g.command(f'lclick {MESSAGE_BOX} {int(win_w * cx / 1024)} {int(win_h * cy / 768)}')
        g.wait(lambda s: s['command'] >= seq and s['form'] == MAIN, f'{name} closed by {close_key}', 60)
        g.note(f'UI {name}: closed by {close_key}')


def random_map_combo(g, a, cov, results):
    """The random map's Map Size combo box opened (its iced box, else a click on the toolkit's), captured, closed."""
    key, (fx, fy) = RANDOM_MAP_COMBO
    wanted = ICED_SWITCH.get(LOBBY) in iced_switches(a)

    def toggle(open_):
        listing = iced_listing(g, LOBBY, wanted, keys=(key,))
        match = [i for i, w in listing.items() if w['key'] == key]
        if match:
            seq = g.command(f'iclick {LOBBY} {match[0]}')
            cov.setdefault(str(LOBBY), dict(switch=ICED_SWITCH.get(LOBBY), iced=True, keys=[], clicked=[]))[
                'clicked'].append(key)
        else:
            win_w, win_h = g.state().get('window') or (1024, 768)
            seq = g.command(f'lclick {LOBBY} {int(win_w * fx)} {int(win_h * fy)}')
        want = 'combo_open' if open_ else 'combo_closed'
        end = time.monotonic() + 15
        while combo_open_view(g.raw()) != want or g.state()['command'] < seq:
            if time.monotonic() > end:
                raise RuntimeError(f'random-map-combo-open: the combo box is not {want} ({combo_open_view(g.raw())})')
            time.sleep(0.2)
        time.sleep(0.5)

    toggle(True)
    milestone(g, results, 'random-map-combo-open', LOBBY, differ='random-map-setup', view=combo_open_view)
    toggle(False)
    g.note('UI random-map-combo-open: opened and closed')


# The Players tab's Human row End Epoch combo box (620, 130, 175 x 20 at 1024 x 768): the point clicked to open and
# close its list. The editor keeps its 1024-pixel places on a wide window, so the point scales with the height.
EDITOR_EPOCH_COMBO = (707, 139)


def wait_combo_view(g, want, what, timeout=15):
    """Until the top form shows a combo box's list open ('combo_open') or none ('combo_closed'), then a second for
    the frame that draws it (a loaded machine presents it after the state says so)."""
    end = time.monotonic() + timeout
    while combo_open_view(g.raw()) != want:
        if time.monotonic() > end:
            raise RuntimeError(f'{what}: the combo box is not {want} ({combo_open_view(g.raw())})')
        time.sleep(0.2)
    time.sleep(1.0)


def editor_epoch_list(g, results, form):
    """The Players tab's End Epoch combo box opened by a click (the toolkit's list, or the iced drop-down over the
    toolkit-drawn tab), captured, and closed by a click on the box again."""
    def toggle(open_):
        _, win_h = g.state().get('window') or (1024, 768)
        s = win_h / 768
        x, y = (int(v * s) for v in EDITOR_EPOCH_COMBO)
        pclick(g, form, x, y, 'the epoch list ' + ('opened' if open_ else 'closed'), settle=0)
        wait_combo_view(g, 'combo_open' if open_ else 'combo_closed', 'editor-players-epoch-list')

    toggle(True)
    milestone(g, results, 'editor-players-epoch-list', form, differ='editor-players-tab', view=combo_open_view)
    toggle(False)
    g.note('UI editor-players-epoch-list: opened and closed')


# The Players tab's edited states (P3-5b), at 1024 x 768 (the editor keeps its 1024-pixel places): the All Players
# row's Active box and citizen percentage track on the AI page (a new scenario's player 2 is no computer, so it has
# no AI row); the Teams Locked and Use Carbon Resource boxes on
# the options page. Each is clicked as a person does (pclick: the iced widget, or the toolkit's control in run A).
EDITOR_AI_EDITS = (('the Active box', 192, 84), ) + tuple(('the citizen track', 676, 84) for _ in range(6))
# (Not the diplomacy pair: the toolkit's button shows its help in the editor form's help label, which stays drawn
# over the next tabs in run A; iced shows no help label.)
EDITOR_OPTIONS_EDITS = (('the Teams Locked box', 680, 224), ('the Use Carbon Resource box', 680, 299))


def editor_players_edits(g, form, edits, what):
    """`edits` (name, x, y at 1024 x 768) clicked in turn on the Players tab, each given a second to draw."""
    _, win_h = g.state().get('window') or (1024, 768)
    s = win_h / 768
    for name, x, y in edits:
        pclick(g, form, int(x * s), int(y * s), f'{what}: {name}', settle=1.0)
    # the pointer off the controls (on the toolkit's side a pointer left on a control shows its help balloon, which
    # the next milestones would capture in run A only)
    seq = g.command(f'pointer {form} {int(900 * s)} {int(420 * s)} 0')
    g.wait(lambda st: st['command'] >= seq, f'{what}: the pointer away', 30)
    time.sleep(1.5)


def iced_tour(g, a, summary):
    """--exercise iced: settings, the single-player shells (campaign picker, custom campaign, scenario select / civ
    choice, load game, scenario picker, random map), a deterministic random map game's HUD (unselected and with a unit
    selected showing command grid & portrait) and its dialogs over it (pause menu, chat log, chat input, diplomacy,
    save game), resign to the post-game summary, game tools, the civilization builder and its name dialog, the
    scenario editor (main shell and map/players/triggers/terrain tabs), and the campaign editor."""
    results = summary['milestones']
    cov = summary['iced_coverage'] = {}
    ms = lambda name, form, **k: milestone(g, results, name, form, **k)   # noqa: E731

    def cmd(text, verdicts):
        return fixture_driver._command(g, text, verdicts, text)

    # game settings (video, audio, interface)
    menu_trigger(g, 3, SETTINGS, 'game settings', iced_key='game_settings')
    ms('settings-video', SETTINGS)
    menu_trigger(g, 2, SETTINGS, 'audio tab', form=SETTINGS, iced_key='audio_tab')
    ms('settings-audio', SETTINGS)
    menu_trigger(g, 3, SETTINGS, 'interface tab', form=SETTINGS, iced_key='interface_tab')
    ms('settings-interface', SETTINGS)
    menu_trigger(g, 19, MAIN, 'settings closed', form=SETTINGS, iced_key='cancel')
    forced_dialogs(g, a, cov, results)

    # the game tools: the civilization builder, the scenario editor and its tabs, the campaign editor
    press(g, a, cov, MAIN, 'game_tools', EV['editors_open'], (EDITORS,), 'game tools')
    ms('game-tools', EDITORS)
    press(g, a, cov, EDITORS, 'civ_builder', EV['editors_civ'], (CIV_BUILDER,), 'civilization builder', 120)
    time.sleep(2)
    assert_civ_builder_list_not_blank(ms('civ-builder', CIV_BUILDER))
    seq_name = g.command(f'screenevent {CIV_BUILDER} {EV["cb_show_name"]}')
    g.wait(lambda s: s['command'] >= seq_name and s['form'] == CIV_NAME, 'civilization name dialog', 60)
    time.sleep(0.5)
    ms('civ-name', CIV_NAME, differ='civ-builder')
    press(g, a, cov, CIV_NAME, 'new_civ_cancel', EV['cb_cancel_name'], (CIV_BUILDER,), 'name dialog cancelled')
    press(g, a, cov, CIV_BUILDER, 'save_civ', EV['cb_show_save'], (CIV_SAVE,), 'civilization save dialog')
    ms('civ-save', CIV_SAVE, differ='civ-builder')
    press(g, a, cov, CIV_SAVE, 'save_cancel', EV['cb_cancel_save'], (CIV_BUILDER,), 'save dialog cancelled')
    press(g, a, cov, CIV_BUILDER, 'load_civ', EV['cb_show_load'], (CIV_LOAD,), 'civilization load dialog')
    ms('civ-load', CIV_LOAD, differ='civ-save')
    press(g, a, cov, CIV_LOAD, 'load_cancel', EV['cb_cancel_load'], (CIV_BUILDER,), 'load dialog cancelled')
    press(g, a, cov, CIV_BUILDER, 'exit_civ', EV['cb_cancel'], (EDITORS, MAIN), 'civilization builder closed', 120)
    time.sleep(0.5)
    if g.state()['form'] == MAIN:
        press(g, a, cov, MAIN, 'game_tools', EV['editors_open'], (EDITORS,), 'game tools again')
    st = press(g, a, cov, EDITORS, 'scenario_editor', EV['editors_scenario'], EDITOR_FORMS, 'the scenario editor', 300)
    form = st['form']
    time.sleep(5)   # the editor's own posted work (its tabs' loads)
    ms('editor', form)
    editor_tab(g, a, cov, form, 5, ('se_tab_players', 'esub_tab_players'), 'editor-players-tab')
    ms('editor-players-tab', form, differ='editor')
    editor_epoch_list(g, results, form)
    prev_pl = 'editor-players-tab'
    for name, page_idx, key in (('editor-players-page2', 1, 'esub_players_diplomacy'),
                                ('editor-players-ai', 2, 'esub_players_ai'),
                                ('editor-tech-tab', 3, 'esub_tab_tech'),
                                ('editor-players-options', 4, 'esub_players_options')):
        editor_players_page(g, a, cov, form, page_idx, key, name)
        ms(name, form, differ=prev_pl)
        prev_pl = name
        edits = {2: EDITOR_AI_EDITS, 4: EDITOR_OPTIONS_EDITS}.get(page_idx)
        if edits:   # a checked box, a moved slider, a toggled pair: the controls work and draw as the toolkit's
            editor_players_edits(g, form, edits, f'{name}-edited')
            ms(f'{name}-edited', form, differ=name)
    editor_tab(g, a, cov, form, 6, ('se_tab_instructions', 'esub_tab_instructions'), 'editor-instructions-tab')
    ms('editor-instructions-tab', form, differ=prev_pl)
    editor_tab(g, a, cov, form, 4, ('se_tab_triggers', 'et_tab_triggers'), 'editor-triggers-tab')
    ms('editor-triggers-tab', form, differ='editor-instructions-tab')
    prev_trig = 'editor-triggers-tab'
    for name, sub_idx, key in (('editor-triggers-conditions', 1, 'et_tab_conditions'),
                               ('editor-triggers-effects', 2, 'et_tab_effects'),
                               ('editor-triggers-objects', 3, 'et_tab_objects'),
                               ('editor-triggers-areas', 4, 'et_tab_areas')):
        editor_trigger_sub(g, a, cov, form, sub_idx, key, name)
        editor_trigger_new_entry(g, a, cov, form, f'{name} new entry')
        ms(name, form, differ=prev_trig)
        prev_trig = name
    editor_toggle_hide_ui(g, a, cov, form, 'editor-hidden-ui on')
    ms('editor-hidden-ui', form, differ=prev_trig)
    editor_toggle_hide_ui(g, a, cov, form, 'editor-hidden-ui off')
    editor_tab(g, a, cov, form, 2, ('se_tab_terrain',), 'editor-terrain-tab')
    ms('editor-terrain-tab', form, differ=prev_trig)
    editor_tab(g, a, cov, form, 1, ('se_tab_elevation',), 'editor-elevation-tab')
    ms('editor-elevation-tab', form, differ='editor-terrain-tab')
    editor_tab(g, a, cov, form, 3, ('se_tab_units',), 'editor-units-tab')
    ms('editor-units-tab', form, differ='editor-elevation-tab')
    editor_tab(g, a, cov, form, 0, ('se_tab_map', 'esub_tab_map'), 'editor-map-tab')
    editor_step(g, form, 'blank 40 40 3')
    time.sleep(1.5)
    ms('editor-map-tab', form, differ='editor')
    seq = g.command(f'screenevent {form} {EXIT_WITHOUT_SAVING}')
    st = g.wait(lambda s: s['command'] >= seq and s['form'] in (MAIN, EDITORS), 'a menu after the editor', 300)
    if st['form'] == MAIN:
        press(g, a, cov, MAIN, 'game_tools', EV['editors_open'], (EDITORS,), 'game tools for the campaign editor')
    press(g, a, cov, EDITORS, 'campaign_editor', EV['editors_campaign'], (CAMPAIGN_EDITOR,), 'the campaign editor', 120)
    time.sleep(2)
    ms('campaign-editor', CAMPAIGN_EDITOR)
    st = press(g, a, cov, CAMPAIGN_EDITOR, 'ce_btn_main_menu', EV['ce_main'], (MAIN, EDITORS),
               'campaign editor closed', 120)
    if st['form'] == EDITORS:
        press(g, a, cov, EDITORS, 'return_to_main', EV['editors_main'], (MAIN,), 'main menu after game tools')

    # the single player shells
    press(g, a, cov, MAIN, 'single_player', EV['main_single'], (SINGLE,), 'single player')
    ms('single-player', SINGLE)
    press(g, a, cov, SINGLE, 'campaign', EV['sp_campaign'], (PLAY_CAMPAIGN,), 'campaign picker')
    ms('campaign-picker', PLAY_CAMPAIGN)
    press(g, a, cov, PLAY_CAMPAIGN, 'custom_campaign', EV['pc_custom'], (CUSTOM_CAMPAIGN,), 'custom campaign')
    ms('custom-campaign', CUSTOM_CAMPAIGN)
    press(g, a, cov, CUSTOM_CAMPAIGN, 'cancel', EV['cc_cancel'], (PLAY_CAMPAIGN,), 'custom campaign cancelled')
    press(g, a, cov, PLAY_CAMPAIGN, 'campaign_1', EV['pc_campaign_1'], (CAMPAIGN_SCENARIO,), 'campaign scenario')
    time.sleep(1.0)
    ms('campaign-scenario', CAMPAIGN_SCENARIO)
    press(g, a, cov, CAMPAIGN_SCENARIO, 'start', EV['cs_start'], (SCENARIO_INTRO,), 'scenario intro')
    time.sleep(1.0)
    ms('scenario-intro', SCENARIO_INTRO)
    prev_si = 'scenario-intro'
    blank_glyphs = os.environ.get('EE_TEST_BLANK_GLYPHS') == '1'
    for name, key, ev_key in (
        ('scenario-intro-hints', 'hints', 'si_hints'),
        ('scenario-intro-history', 'history', 'si_history'),
        ('scenario-intro-map', 'map', 'si_map'),
    ):
        press(g, a, cov, SCENARIO_INTRO, key, EV[ev_key], (SCENARIO_INTRO,), name)
        time.sleep(0.5)
        ms(name, SCENARIO_INTRO, differ=None if blank_glyphs else prev_si)
        prev_si = name
    st = press(g, a, cov, SCENARIO_INTRO, 'back', EV['si_back'], (CAMPAIGN_SCENARIO, PLAY_CAMPAIGN), 'scenario intro closed')
    if st['form'] == CAMPAIGN_SCENARIO:
        press(g, a, cov, CAMPAIGN_SCENARIO, 'back', EV['cs_back'], (PLAY_CAMPAIGN,), 'campaign scenario closed')
    press(g, a, cov, PLAY_CAMPAIGN, 'back', EV['pc_back'], (SINGLE,), 'campaign picker closed')
    press(g, a, cov, SINGLE, 'load_game', EV['sp_load'], (SP_LOAD,), 'load game')
    time.sleep(0.5)   # the file list fills asynchronously
    ms('load-game', SP_LOAD)
    menu_trigger(g, 2, SINGLE, 'load game closed', form=SP_LOAD, iced_key='cancel')
    menu_trigger(g, 3, SCENARIO_LOAD, 'scenario picker', form=SINGLE, iced_key='scenario')
    time.sleep(0.5)
    ms('scenario-picker', SCENARIO_LOAD)
    menu_trigger(g, 1, SINGLE, 'scenario picker closed', form=SCENARIO_LOAD, iced_key='cancel')

    # a deterministic random map game: splash, civ-choice, HUD (unselected & unit-selected), dialogs, and post-game
    press(g, a, cov, SINGLE, 'random_map', EV['sp_random'], (LOBBY,), 'random map setup')
    ms('random-map-setup', LOBBY)
    time.sleep(5)   # local-server readiness and queued lobby updates
    random_map_combo(g, a, cov, results)
    # disable Allow Custom Civilizations (control 216) so clicking hud_civ_builder in-game opens form 35 (civ-choice)
    if g.state()['checks'].get(216) != 0:
        seq_cc = g.command(f'mcheck {LOBBY} 216 0')
        g.wait(lambda s2: s2['command'] >= seq_cc and s2['checks'].get(216) == 0, 'disable custom civs', 30)
        time.sleep(0.5)
    cmd(f'halt {LOBBY} 0 {ICED_HALT_HUD_PT}', ('halted',))
    # the load held before it begins, so the splash is captured as it opens (no progress, no status text: the frozen
    # toolkit capture's state), in every run
    cmd(f'loadhold {LOBBY} 1 1', ('load-held',))
    # trigger Start Game and capture the Splash / Loading screen (form 23) before landing on GAME (form 11)
    st_lobby = g.wait(lambda s: s['form'] == LOBBY, f'form {LOBBY}', 60)
    end_iced = time.monotonic() + 3
    while (not st_lobby['iced'] or not any(w['key'] == 'start_game' for w in st_lobby['iced'].values())) \
            and time.monotonic() < end_iced:
        time.sleep(0.2)
        st_lobby = g.state()
    if st_lobby['iced']:
        start_idx = next(idx for idx, w in st_lobby['iced'].items() if w['key'] == 'start_game')
        seq_start = g.command(f'iclick {LOBBY} {start_idx}')
    else:
        seq_start = g.command(f'mclick {LOBBY} 10 0')
    st_load = g.wait(lambda s: s['command'] >= seq_start and s['form'] in (SPLASH, GAME), 'splash or game form', 150)
    if st_load['form'] == SPLASH:
        g.wait(lambda s: 'loadstart 1 1' in g.raw(), 'the load held at its start', 60)
        time.sleep(1.0)   # the splash's frames with the held state
        pixels = fixture_driver.capture_frame(g, 'splash')
        raw = g.raw()
        (g.out / 'splash.txt').write_text(raw, encoding='latin-1')
        post_st = fixture_driver.parse_state(raw)
        row = dict(milestone='splash', form=SPLASH, command=st_load['command'])
        if post_st.get('stack'):
            row['stack'] = post_st['stack']
        results.append(row)
        (g.out / 'milestones.json').write_text(json.dumps(results, indent=2) + '\n')
        g.note(f'UI MILESTONE splash: form {SPLASH}')
        cmd(f'loadhold {SPLASH} 1 0', ('load-held',))
        g.wait(lambda s: s['form'] == GAME, 'the game form after splash', 150)
    else:
        g.note('UI splash: form 23 transitioned directly to form 11 before poll')
        cmd(f'loadhold {GAME} 1 0', ('load-held',))
    g.wait(lambda s: s['telemetry'].get('map') and s['telemetry'].get('ticks', 0) >= ICED_HALT_HUD_PT,
           f'PT {ICED_HALT_HUD_PT}', 180)
    # the server's lead capped from the first halt on (ICED_LEAD_CAP)
    cmd(f'commhold {GAME} 0 {ICED_HALT_HUD_PT + ICED_LEAD_CAP}', ('comm-held',))
    cmd(f'freeze {GAME} 1 {ICED_FROZEN_MS}', ('frozen',))
    time.sleep(1.0)
    # open the Predefined Civilization Choice screen (form 35) while halted at ICED_HALT_HUD_PT, capture, then cancel
    # (which also preempts the civ timer so it does not fire later during the tour)
    press(g, a, cov, GAME, 'hud_civ_builder', EV['mg_civ'], (CIV_CHOICE,), 'civ choice')
    time.sleep(1.0)
    ms('civ-choice', CIV_CHOICE)
    press(g, a, cov, CIV_CHOICE, 'ok', EV['pdcs_ok'], (GAME,), 'civ choice closed')
    fixture_driver.dismiss(g, g.state())
    time.sleep(0.5)
    ms('hud', GAME, differ='random-map-setup')

    # The HUD's selection states, each at its own held tick. An input (a selection, an order) is a game message the
    # local server schedules for its latest communications tick ("comm ... last"), which runs on while the physics is
    # halted: the message executes once the physics has caught up to that tick, some hundred PTs past the halted one
    # (the lag grows with the time spent halted). So every input is given while halted, the halt is then moved on to
    # a fixed tick well past the message's (checked from the telemetry before moving on), and the step waits for the
    # simulation to stand there with the input applied: the same PT in both runs (A and B), and never a halt that
    # stops the simulation short of the input.
    bst = fixture_driver.box_state(g.raw())
    if not bst['view']:
        raise RuntimeError('iced_tour: the fixture reports no game view for unit selection')
    left, top, right, bottom = bst['view']
    vw, vh = right - left, bottom - top

    def comm_hold_state():
        """The fixture's `commhold <pt> <server pt>` line -> (pt, server pt); -1 for none."""
        for line in g.raw().splitlines():
            p = line.split()
            if len(p) == 3 and p[0] == 'commhold':
                return int(p[1]), int(p[2])
        raise RuntimeError('iced_tour: the fixture reports no commhold line (not a test-profile build?)')

    halted_since = [time.monotonic()]

    def cap_lead(pt):
        """The server's communications ticks held ICED_LEAD_CAP past the halt at `pt` (ICED_LEAD_CAP)."""
        cmd(f'commhold {GAME} 0 {pt + ICED_LEAD_CAP}', ('comm-held',))

    def hold_at(pt, what, latest=None, given=True):
        """Moves the halt on to `pt` and waits for the simulation to stand there -> the PT it stands at. Raises, before
        moving it, when the input just given is scheduled past `pt` (its communications tick's PT, from the
        telemetry). With `latest` (a halt no capture compares: its PT need not match between runs) the halt is the
        server's own schedule instead when that is later: the input's PT and a margin (iced_check_tick), raising only
        from `latest` on. `given=False`: no input since the last halt (nothing to schedule; the pace is still checked)."""
        tel = g.state()['telemetry']
        ticks, ct, last = tel.get('ticks', 0), tel.get('ct', 0), tel.get('last_tick', 0)
        server_pt, per_ct = tel.get('server_pt', -1), tel.get('per_ct', -1)
        if server_pt >= 0 and per_ct >= 0:
            # the local server's own tick: the input goes out with its next communications tick or the one after
            due = server_pt + 2 * per_ct
        else:
            due = ticks + (max(last - ct, 0) + 2) * ICED_PT_PER_CT
        halted_s = round(time.monotonic() - halted_since[0], 1)
        pace = dict(milestone=what, pt=ticks, server_pt=server_pt, lead=server_pt - ticks if server_pt >= 0 else None,
                    pt_rate=tel.get('pt_rate'), per_ct=per_ct, tick_ms=tel.get('tick_ms'), halted_s=halted_s)
        if latest is not None:
            pt = iced_check_tick(pt, due, per_ct if per_ct > 0 else ICED_PT_PER_CT)
            pace['halt'] = pt
        summary.setdefault('hud_pace', []).append(pace)
        g.note(f'HUD {what}: PT {ticks} ct {ct} last {last} server PT {server_pt} ({per_ct} a communications tick, '
               f'{pace["pt_rate"]} PTs a second, average physics tick {pace["tick_ms"]} ms, halted {halted_s} s): the '
               f'input executes by about PT {due}; halt at {pt}')
        check_iced_pace(pace)
        late = pt >= latest if latest is not None else given and due >= pt
        if late:
            limit = pt if latest is None else latest
            raise RuntimeError(f'iced_tour: {what}: the input is scheduled for about PT {due} (comm ct {ct}, last '
                               f'{last}, server PT {server_pt}), past the milestone tick {limit}: the simulation was '
                               f'halted too long ({halted_s} s)')
        cap_lead(pt)
        cmd(f'halt {GAME} 0 {pt}', ('halted',))
        g.wait(lambda s: s['telemetry'].get('ticks', 0) >= pt, f'PT {pt} ({what})', 120)
        time.sleep(0.5)
        ticks_now = g.state()['telemetry'].get('ticks')
        if ticks_now != pt:
            raise RuntimeError(f'iced_tour: {what}: the halt at PT {pt} landed on PT {ticks_now}')
        halted_since[0] = time.monotonic()
        return pt

    def selected_kinds(what, want, timeout=30):
        """Waits for the selection to hold `want(selection, kinds)` -> (selection, kinds); raises with both."""
        end = time.monotonic() + timeout
        while True:
            fixture_driver.dismiss(g, g.state())
            st = fixture_driver.box_state(g.raw())
            sel, kinds = st['selection'] or [], st['kinds']
            if sel and all(i in kinds for i in sel) and want(sel, kinds):
                return sel, kinds
            if time.monotonic() > end:
                raise RuntimeError(f'iced_tour: {what}: selection {sel} kinds {kinds}')
            time.sleep(0.3)

    def box_at_held_tick(name, box, pt):
        seq = fixture_driver.box_drag(g, GAME, name, 'select', box)
        hold_at(pt, name)
        return fixture_driver.box_settle(g, seq, name, 'select', box)

    def capture_held(name):
        fixture_driver.dismiss(g, g.state())
        cmd(f'freeze {GAME} 1 {ICED_FROZEN_MS}', ('frozen',))
        time.sleep(1.0)
        ms(name, GAME)
        cmd(f'freeze {GAME} 0 0', ('frozen',))

    cmd(f'freeze {GAME} 0 0', ('frozen',))
    # 1. several units (the command grid and the group's icons): the middle of the view
    sel_box = (left + 0.2 * vw, top + 0.2 * vh, right - 0.2 * vw, bottom - 0.2 * vh)
    sel_step = box_at_held_tick('iced-select', sel_box, ICED_HALT_SELECTED_PT)
    sel, kinds = selected_kinds('hud-selected', lambda sel, k: len(sel) > 1 and not any(k[i]['building'] for i in sel))
    summary['hud_selection'] = sel_step
    capture_held('hud-selected')

    # 2. one unit (its portrait and command grid): the citizen right of the capitol
    one_box = (left + 0.55 * vw, top + 0.35 * vh, right - 0.25 * vw, bottom - 0.25 * vh)
    one_step = box_at_held_tick('iced-select-one', one_box, ICED_HALT_ONE_UNIT_PT)
    one_sel, kinds = selected_kinds('hud-one-unit', lambda sel, k: len(sel) == 1 and not k[sel[0]]['building'])
    summary['hud_one_unit'] = dict(step=one_step, kinds=kinds)
    capture_held('hud-one-unit')

    # 3. a building: a left click on the capitol where the game's picker finds it (pickselect)
    cmd(f'pickselect {GAME} {ICED_CAPITOL_TYPE} 0', ('pick-started',))
    picked = re.compile(r'^TEST UI pickselect (\S+)', re.M)
    end = time.monotonic() + 60
    while not picked.search(g.game_output()):
        if time.monotonic() > end:
            raise RuntimeError('iced_tour: pickselect: the picker reported nothing')
        time.sleep(0.2)
    if picked.search(g.game_output()).group(1) == 'none':
        raise RuntimeError('iced_tour: pickselect: the picker found no capitol in the game view')
    time.sleep(1.5)   # the click's press and release (orders.rs click: 0.8 s)
    hold_at(ICED_HALT_BUILDING_PT, 'hud-building')
    bldg_sel, kinds = selected_kinds(
        'hud-building',
        lambda sel, k: len(sel) == 1 and k[sel[0]]['building'] and k[sel[0]]['type'] == ICED_CAPITOL_TYPE)
    summary['hud_building'] = dict(selection=bldg_sel, kinds=kinds)
    capture_held('hud-building')

    # 4. the capitol's training queue: a person's clicks on its Citizen command button (control 79, the command
    # grid's second: the first is the gather point flag), four times (the 200 food buy four; longer than the milestone's
    # PTs: the queue still trains there). The hotkey (C) is not used: the game reads keys only while its window has
    # the focus, which the other harness slots' games take.
    # Each click's press and release (orders.rs lclick: 300 ms, then 200 ms) ends before the next starts. A loaded
    # machine can starve the UI thread so that it never sees a press and its release: the clicks are checked at an
    # earlier held tick (the queue grown) and given once more when none landed, before the milestone's tick.
    queue_before = kinds[bldg_sel[0]]['queue']
    win_w, win_h = g.state().get('window') or (1024, 768)

    def citizen_clicks():
        for _ in range(ICED_TRAINED):
            lclick(g, GAME, ICED_CITIZEN_BUTTON[0] * win_w, ICED_CITIZEN_BUTTON[1] * win_h, 'the Citizen button', 1.0)

    citizen_clicks()
    check_pt = hold_at(ICED_HALT_TRAINING_CHECK_PT, 'hud-training-queue (the clicks landed)',
                       latest=ICED_HALT_TRAINING_PT - ICED_HALT_CHECK_ROOM)
    queue_now = fixture_driver.box_state(g.raw())['kinds'].get(bldg_sel[0], {}).get('queue', 0)
    requeued = queue_now <= queue_before
    if requeued:
        g.note(f'HUD hud-training-queue: no Citizen click landed by PT {check_pt} (queue '
               f'{queue_now}): the clicks again')
        summary['hud_training_requeued'] = True
        citizen_clicks()
    hold_at(ICED_HALT_TRAINING_PT, 'hud-training-queue', given=requeued)
    _, kinds = selected_kinds(
        'hud-training-queue',
        lambda sel, k: sel == bldg_sel and k[sel[0]]['queue'] > queue_before)
    summary['hud_training_queue'] = dict(selection=bldg_sel, queue_before=queue_before, kinds=kinds)
    fixture_driver.dismiss(g, g.state())
    cmd(f'freeze {GAME} 1 {ICED_FROZEN_MS}', ('frozen',))
    time.sleep(1.0)
    ms('hud-training-queue', GAME)
    # the communications ticks held at ICED_EXIT_PT from here (the server stands well short of it: it runs some 32 PTs
    # a second ahead of the halted simulation), so the quit to the post-game summary executes there in both runs
    cmd(f'commhold {GAME} 0 {ICED_EXIT_PT}', ('comm-held',))
    end = time.monotonic() + 30
    while comm_hold_state()[1] < 0 and time.monotonic() < end:
        time.sleep(0.2)
    held_at = comm_hold_state()[1]
    g.note(f'COMM HOLD at PT {ICED_EXIT_PT}: the server at PT {held_at}')
    if not 0 <= held_at <= ICED_EXIT_PT:
        raise RuntimeError(f'iced_tour: the communications tick hold at PT {ICED_EXIT_PT}: the server stands at PT '
                           f'{held_at} (none or past it)')

    dialogs = (('pause-menu', 'hud_options', EV['mg_options'], PAUSE, 'return_to_game', EV['go_return']),
               ('chat-input', 'hud_chat', EV['mg_chat'], CHAT_INPUT, None, EV['ch_escape']),
               ('diplomacy', 'hud_diplomacy', EV['mg_diplomacy'], DIPLOMACY, 'cancel', EV['ds_cancel']))
    for name, key, event, form, close, close_event in dialogs:
        fixture_driver.dismiss(g, g.state())
        press(g, a, cov, GAME, key, event, (form,), name)
        time.sleep(1)
        ms(name, form)
        if close is None:   # the chat input's cancel is its Escape (no button)
            seq = g.command(f'screenevent {form} {close_event}')
            g.wait(lambda s, f=form: s['command'] >= seq and s['form'] != f, f'{name} closed', 30)
        else:
            press(g, a, cov, form, close, close_event, (GAME,), f'{name} closed')
    # the chat input as an observer's (the test profile's chatobserver: the toolkit's own open hides the recipients;
    # a LAN game seats no observer), the same forced answer in both runs
    fixture_driver.dismiss(g, g.state())
    cmd(f'chatobserver {GAME} 0 1', ('chat-observer',))
    press(g, a, cov, GAME, 'hud_chat', EV['mg_chat'], (CHAT_INPUT,), 'chat-input-observer')
    time.sleep(1)
    ms('chat-input-observer', CHAT_INPUT, view=chat_input_view)
    seq = g.command(f'screenevent {CHAT_INPUT} {EV["ch_escape"]}')
    g.wait(lambda s: s['command'] >= seq and s['form'] != CHAT_INPUT, 'chat-input-observer closed', 30)
    cmd(f'chatobserver {GAME} 0 0', ('chat-observer',))
    # Previous Messages button is hidden in single-player on both HUD and Pause Menu; open form 29 via mg_prev
    # (0xb26) and close it via its own 'close' button (iclick when ui_iced.chat_log is on).
    fixture_driver.dismiss(g, g.state())
    seq = g.command(f'screenevent {GAME} {EV["mg_prev"]}')
    g.wait(lambda s: s['command'] >= seq and s['form'] == CHAT_LOG, 'chat-log', 60)
    time.sleep(1)
    ms('chat-log', CHAT_LOG)
    press(g, a, cov, CHAT_LOG, 'close', EV['cl_close'], (GAME,), 'chat-log closed')
    press(g, a, cov, GAME, 'hud_options', EV['mg_options'], (PAUSE,), 'pause menu again')
    press(g, a, cov, PAUSE, 'game_settings', EV['go_settings'], (SETTINGS,), 'in-game settings')
    time.sleep(1)
    ms('settings-in-game', SETTINGS)
    # its Cancel goes back to the game (as the original's), so the pause menu is opened again for the save
    menu_trigger(g, 19, GAME, 'in-game settings closed', form=SETTINGS, iced_key='cancel')
    press(g, a, cov, GAME, 'hud_options', EV['mg_options'], (PAUSE,), 'pause menu for the save')
    press(g, a, cov, PAUSE, 'save_game', EV['go_save'], (SAVE_GAME,), 'save game')
    time.sleep(1)
    ms('save-game', SAVE_GAME)
    press(g, a, cov, SAVE_GAME, 'cancel', EV['sl_cancel'], (PAUSE, GAME), 'save game cancelled')
    # In-Game Load Game (Form 4) via Pause Menu -> Play Saved Game
    if g.state()['form'] != PAUSE:
        press(g, a, cov, GAME, 'hud_options', EV['mg_options'], (PAUSE,), 'pause menu for in-game load')
    press(g, a, cov, PAUSE, 'play_saved_game', EV['go_load'], (IN_GAME_LOAD,), 'in-game load')
    time.sleep(1)
    ms('in-game-load', IN_GAME_LOAD)
    ig_wanted = ICED_SWITCH.get(IN_GAME_LOAD) in iced_switches(a)
    ig_listing = iced_listing(g, IN_GAME_LOAD, ig_wanted, keys=('cancel',))
    ig_seen = cov.setdefault(str(IN_GAME_LOAD), dict(switch=ICED_SWITCH.get(IN_GAME_LOAD), iced=bool(ig_listing),
                                                     keys=sorted({w['key'] for w in ig_listing.values()}), clicked=[]))
    if ig_wanted and not ig_listing:
        raise RuntimeError(f'in-game load cancelled: form {IN_GAME_LOAD} (load_save on) lists no iced widget')
    ig_match = [i for i, w in ig_listing.items() if w['key'] == 'cancel']
    if ig_match:
        seq = g.command(f'iclick {IN_GAME_LOAD} {ig_match[0]}')
        ig_seen['clicked'].append('cancel')
        g.wait(lambda s: s['command'] >= seq and s['form'] in (PAUSE, GAME), 'in-game load cancelled', 60)
    else:
        seq = g.command(f'click {IN_GAME_LOAD} 2')
        g.wait(lambda s: s['command'] >= seq and s['form'] in (PAUSE, GAME), 'in-game load cancelled', 60)
    # Generic modal confirmation dialog (EEUIFError Question Yes/No) via Pause Menu -> Resign -> No
    if g.state()['form'] != PAUSE:
        press(g, a, cov, GAME, 'hud_options', EV['mg_options'], (PAUSE,), 'pause menu for confirm dialog')
    press(g, a, cov, PAUSE, 'resign', EV['go_resign'], (MESSAGE_BOX,), 'confirm dialog')
    time.sleep(1)
    ms('confirm-dialog', MESSAGE_BOX, view=modal_dialog_view)
    md_wanted = ICED_SWITCH.get(MESSAGE_BOX) in iced_switches(a)
    md_listing = iced_listing(g, MESSAGE_BOX, md_wanted, keys=('no',))
    md_seen = cov.setdefault(str(MESSAGE_BOX), dict(switch=ICED_SWITCH.get(MESSAGE_BOX), iced=bool(md_listing),
                                                    keys=sorted({w['key'] for w in md_listing.values()}), clicked=[]))
    if md_wanted and not md_listing:
        raise RuntimeError(f'confirm dialog dismissed: form {MESSAGE_BOX} (modal_dialog on) lists no iced widget')
    md_match = [i for i, w in md_listing.items() if w['key'] == 'no']
    if md_match:
        seq = g.command(f'iclick {MESSAGE_BOX} {md_match[0]}')
        md_seen['clicked'].append('no')
        g.wait(lambda s: s['command'] >= seq and s['form'] in (PAUSE, GAME), 'confirm dialog dismissed', 60)
    else:
        win_w, win_h = g.state().get('window') or (1024, 768)
        seq = g.command(f'lclick {MESSAGE_BOX} {int(win_w * 575 / 1024)} {int(win_h * 478 / 768)}')
        g.wait(lambda s: s['command'] >= seq and s['form'] in (PAUSE, GAME), 'confirm dialog dismissed', 60)
    # unfreeze and unhalt before exiting to post-game summary (form 25) so leave_map completes cleanly. The quit
    # executes at the local server's latest communications tick, which runs on in real time while the simulation is
    # halted; held at ICED_EXIT_PT (commhold above), the summary ends at the same game time in both runs. Close the
    # pause menu first if still open after confirm-dialog: while form 28 is open the server is paused (`pts = 0`) and
    # cannot advance to ICED_EXIT_PT.
    if g.state()['form'] == PAUSE and comm_hold_state()[1] < ICED_EXIT_PT:
        press(g, a, cov, PAUSE, 'return_to_game', EV['go_return'], (GAME,), 'pause menu closed for commhold')
    g.wait(lambda s: comm_hold_state()[1] == ICED_EXIT_PT, f'the server at the held PT {ICED_EXIT_PT}', 120)
    cur_form = g.state()['form']
    cmd(f'freeze {cur_form} 0 0', ('frozen',))
    cmd(f'halt {cur_form} 0 0', ('halted',))
    if cur_form != PAUSE:
        press(g, a, cov, GAME, 'hud_options', EV['mg_options'], (PAUSE,), 'pause menu for post-game')
    seq = g.command(f'screenevent {PAUSE} {EV["go_exit_yes"]}')
    g.wait(lambda s: s['command'] >= seq and s['form'] == POST_GAME, 'post-game summary', 120)
    cmd(f'commhold {POST_GAME} 0 0', ('comm-held',))
    time.sleep(1.0)
    ms('post-game', POST_GAME)
    prev_pgs = 'post-game'
    for name, key, ev_key in (
        ('post-game-timeline', 'tab_timeline', 'pgs_timeline'),
        ('post-game-military', 'tab_military', 'pgs_military'),
        ('post-game-economy', 'tab_economy', 'pgs_economy'),
        ('post-game-epoch', 'tab_epoch', 'pgs_epoch'),
        ('post-game-society', 'tab_society', 'pgs_society'),
        ('post-game-misc', 'tab_misc', 'pgs_misc'),
    ):
        press(g, a, cov, POST_GAME, key, EV[ev_key], (POST_GAME,), name)
        # the pointer off the tabs in both runs (an iced click leaves it on the tab, whose help then shows)
        fixture_driver.pointer(g, POST_GAME, 0.02, 0.5)
        ms(name, POST_GAME, differ=prev_pgs)
        prev_pgs = name
    press(g, a, cov, POST_GAME, 'exit', EV['pgs_exit'], (SINGLE, MAIN), 'post-game closed', 120)
    on = iced_switches(a)
    missing = [f for f, v in cov.items() if v.get('switch') in on and not v['clicked']]
    if missing:
        raise RuntimeError(f'iced screens listed but never clicked: {missing}')
    g.note(f'ICED TOUR PASS: {len(cov)} forms, {sum(len(v["clicked"]) for v in cov.values())} iced clicks')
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
    seq = g.command(f'mclick {LOBBY} 10 0')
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


def _fixture_drag_start(g, form, x0, y0, x1, y1):
    """Cross-platform fixture drag: press button 1 at (x0, y0) and drag to (x1, y1) through the game's own input path,
    holding button 1 down until the returned release function sends `dragrelease`."""
    seq = g.command(f'draghold {form} {int(x0)} {int(y0)} {int(x1)} {int(y1)}')
    end = time.monotonic() + 30
    done = ('drag-held', 'drag-stalled', 'box-busy', 'rejected')
    while g.verdict(seq) not in done and time.monotonic() < end:
        g.check_alive()
        time.sleep(0.1)
    verdict = g.verdict(seq)
    if verdict != 'drag-held':
        raise RuntimeError(f'scene drag: the fixture says {verdict!r} for draghold {x0},{y0}->{x1},{y1}')

    def release():
        rseq = g.command(f'dragrelease {form} 0')
        rend = time.monotonic() + 20
        while g.verdict(rseq) not in ('drag-released', 'rejected') and time.monotonic() < rend:
            g.check_alive()
            time.sleep(0.1)
    return release


def _check_minimap_region(pixels):
    """Verify the HUD minimap region (0.83875..0.99875, 0.7258..0.9392) is non-blank -> dict(distinct, ok)."""
    w, h, at = bmp_pixels(pixels)
    x0, x1 = int(w * 0.84), int(w * 0.995)
    y0, y1 = int(h * 0.73), int(h * 0.935)
    colors = set()
    for y in range(y0, y1, 2):
        for x in range(x0, x1, 2):
            colors.add(at(x, y))
    return dict(box=[x0, y0, x1, y1], distinct=len(colors), ok=len(colors) >= 16)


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
        seq = g.command(f'mclick {LOBBY} 10 0')
        g.wait(lambda s: s['command'] >= seq and s['form'] == GAME, 'the game form', 600)
        g.wait(lambda s: s['telemetry'].get('map') and s['telemetry'].get('ticks', 0) >= first, f'PT {first}', 600)
        summary['civ_preempt'] = fixture_driver.civ_preempt(g)
        home = fixture_driver.camera(g)
    summary['home'] = home
    command(f'freeze {form} 1 {rs.FROZEN_MS}', ('frozen',))
    stats_offset = len(g.game_output())
    game1_render_stats = None

    def parse_render_stats(offset):
        import re
        tail = g.game_output()[offset:]
        matches = re.findall(r'(\d+) static, (\d+) dynamic, (\d+) dynamic_rebuilds', tail)
        if not matches:
            return None
        rows = [(int(s), int(d), int(r)) for s, d, r in matches]
        total_static = sum(s for s, _, _ in rows)
        total_dynamic = sum(d for _, d, _ in rows)
        total_draws = total_static + total_dynamic
        return dict(
            frames=len(rows),
            max_static=max(s for s, _, _ in rows),
            min_rebuilds=min(r for _, _, r in rows),
            total_static=total_static,
            total_dynamic=total_dynamic,
            total_rebuilds=sum(r for _, _, r in rows),
            static_share=(total_static / total_draws) if total_draws > 0 else 0.0,
        )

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
        if 'halt' in step and 'box_select' not in step and 'order' not in step:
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
        elif 'screenevent' in step:
            command(f'screenevent {form} {step["screenevent"]}', ('screen-event',))
            time.sleep(step.get('sleep', 0.5))
        elif 'key' in step:
            command(f'key {form} {step["key"]} {step.get("ms", 100)}', ('key-pressed',))
            time.sleep(step.get('sleep', 0.5))
        elif 'lclick' in step:
            window = fixture_driver.window_state(g)['window'] or (1024, 768)
            fx, fy = step['lclick']
            lclick(g, form, int(fx * window[0]), int(fy * window[1]),
                   step.get('what', f'lclick {fx},{fy}'), settle=step.get('sleep', 0.5))
        elif 'camera' in step:
            x, y = (home['tx'], home['ty']) if step['camera'] == 'home' else step['camera']
            command(f'camera {form} {round(x * 100)} {round(y * 100)}', ('camera-moved',))
            if 'pointer' in step:
                window = fixture_driver.window_state(g)['window'] or (1024, 768)
                px, py = int(step['pointer'][0] * window[0]), int(step['pointer'][1] * window[1])
                command(f'pointer {form} {px} {py} 60000', ('pointer-moved',))
            time.sleep(step.get('sleep', 0.3))
        elif 'box_select' in step:
            command(f'freeze {form} 0 0', ('frozen',))
            command(f'halt {form} 0 0', ('halted',))
            bst = fixture_driver.box_state(g.raw())
            left, top, right, bottom = bst['view'] or (0, 0, 1024, 768)
            vw, vh = right - left, bottom - top
            fx0, fy0, fx1, fy1 = step['box_select']
            sel_box = (left + fx0 * vw, top + fy0 * vh, left + fx1 * vw, top + fy1 * vh)
            fixture_driver.box_step(g, form, step.get('name', 'scene-select'), step.get('mode', 'select'), sel_box)
            if 'halt' in step:
                halt_at(step['halt'])
            command(f'freeze {form} 1 {rs.FROZEN_MS}', ('frozen',))
        elif 'order' in step:
            command(f'freeze {form} 0 0', ('frozen',))
            command(f'halt {form} 0 0', ('halted',))
            fixture_driver.order_step(g, form, step['order'])
            if 'halt' in step:
                halt_at(step['halt'])
            command(f'freeze {form} 1 {rs.FROZEN_MS}', ('frozen',))
        elif 'restart_game' in step:
            game1_render_stats = parse_render_stats(stats_offset)
            if game1_render_stats is not None:
                summary['game1_render_stats'] = game1_render_stats
                g.note(f'SCENE game1 render stats: {game1_render_stats}')
            command(f'freeze {form} 0 0', ('frozen',))
            command(f'halt {form} 0 0', ('halted',))
            seq = g.command(f'screenevent {GAME} {EV["mg_options"]}')
            g.wait(lambda s: s['command'] >= seq and s['form'] == PAUSE, 'pause menu for restart', 60)
            seq = g.command(f'screenevent {PAUSE} {EV["go_exit_yes"]}')
            g.wait(lambda s: s['command'] >= seq and s['form'] == POST_GAME, 'post-game summary', 120)
            seq = g.command(f'screenevent {POST_GAME} {EV["pgs_exit"]}')
            st = g.wait(lambda s: s['command'] >= seq and s['form'] in (SINGLE, MAIN), 'menu after post-game', 120)
            if st['form'] == MAIN:
                g.click(MAIN, 0, SINGLE, 'single player (game 2)')
            g.click(SINGLE, 1, LOBBY, 'random map setup (game 2)')
            summary['lobby_game2'] = fixture_driver.setup_lobby(g, a)
            first2 = step['restart_game']
            command(f'halt {LOBBY} 0 {first2}', ('halted',))
            seq = g.command(f'mclick {LOBBY} 10 0')
            g.wait(lambda s: s['command'] >= seq and s['form'] == GAME, 'the game form (game 2)', 600)
            g.wait(lambda s: s['telemetry'].get('map') and s['telemetry'].get('ticks', 0) >= first2,
                   f'PT {first2} (game 2)', 600)
            summary['civ_preempt_game2'] = fixture_driver.civ_preempt(g)
            home = fixture_driver.camera(g)
            summary['home_game2'] = home
            command(f'freeze {form} 1 {rs.FROZEN_MS}', ('frozen',))
            stats_offset = len(g.game_output())
            g.note(f'SCENE restarted game 2 at PT {first2} ({fixture_driver._fmt(home)})')
        elif 'assert_static_draws' in step:
            stats_info = parse_render_stats(stats_offset)
            if stats_info is None:
                raise RuntimeError('SCENE assert_static_draws: no renderer stats lines recorded in game 2')
            summary['game2_render_stats'] = stats_info
            g.note(f'SCENE game2 render stats: {stats_info}')
            if game1_render_stats is None or game1_render_stats['total_static'] <= 0:
                raise RuntimeError(
                    f'SCENE assert_static_draws: expected static_draws > 0 in game 1 baseline, got {game1_render_stats}')
            if stats_info['total_static'] <= 0 or stats_info['max_static'] <= 0:
                raise RuntimeError(f'SCENE assert_static_draws: expected static_draws > 0 in game 2, got {stats_info}')
            if stats_info['min_rebuilds'] != 0:
                raise RuntimeError(
                    f'SCENE assert_static_draws: expected steady frame with 0 dynamic_rebuilds in game 2, got {stats_info}')
            g1_share = game1_render_stats['static_share']
            g2_share = stats_info['static_share']
            min_share = 0.9 * g1_share
            if g2_share < min_share:
                raise RuntimeError(
                    f'SCENE assert_static_draws: game 2 static draw share {g2_share:.4f} dropped below '
                    f'0.9 * game 1 share ({min_share:.4f}; game1={game1_render_stats}, game2={stats_info})')
        elif 'shot' in step:
            if 'zoom' in step:
                command(f'zoom {form} 0 {step["zoom"]}', ('zoomed',))
            if 'abs' in step:
                x, y = step['abs']
                command(f'camera {form} {round(x * 100)} {round(y * 100)}', ('camera-moved',))
            elif 'at' in step:
                x, y = home['tx'] + step['at'][0], home['ty'] + step['at'][1]
                command(f'camera {form} {round(x * 100)} {round(y * 100)}', ('camera-moved',))
            window = fixture_driver.window_state(g)['window'] or (1024, 768)
            drag_release = None
            try:
                if 'drag' in step:
                    bst = fixture_driver.box_state(g.raw())
                    left, top, right, bottom = bst['view'] or (0, 0, window[0], window[1])
                    vw, vh = right - left, bottom - top
                    fx0, fy0, fx1, fy1 = step['drag']
                    x0, y0 = int(left + fx0 * vw), int(top + fy0 * vh)
                    x1, y1 = int(left + fx1 * vw), int(top + fy1 * vh)
                    drag_release = _fixture_drag_start(g, form, x0, y0, x1, y1)
                    time.sleep(0.3)
                else:
                    default_park = rs.EDITOR_PARK if session.get('editor') else rs.PARK
                    pf = step.get('pointer', default_park)
                    px, py = int(pf[0] * window[0]), int(pf[1] * window[1])
                    command(f'pointer {form} {px} {py} 60000', ('pointer-moved',))
                    time.sleep(2.0)
                # the first frame presented after a request may have been begun before the camera moved (a busy machine
                # draws a frame for seconds under WARP): with everything held, frames are taken until two in a row agree
                first = fixture_driver.frame(g, step['shot'])
                again = fixture_driver.frame(g, step['shot'] + '.again')
                settle = 0
                while first != again and settle < rs.SETTLE_FRAMES:
                    settle += 1
                    g.note(f'SCENE {step["shot"]}: the frame moved; another ({settle})')
                    first = again
                    again = fixture_driver.frame(g, step['shot'] + '.again')
                (g.out / (step['shot'] + '.bmp')).write_bytes(first)
                (g.out / (step['shot'] + '.again.bmp')).unlink()
            finally:
                if drag_release is not None:
                    drag_release()
            cam = fixture_driver.camera(g)
            row = dict(milestone=step['shot'], pt=g.state()['telemetry'].get('ticks'), camera=cam,
                       steady=first == again, settle_frames=settle)
            if step.get('minimap_check'):
                mm = _check_minimap_region(first)
                row['minimap'] = mm
                if not mm['ok']:
                    raise RuntimeError(f'SCENE {step["shot"]}: minimap region blank ({mm["distinct"]} colors)')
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
        if 'main_menu' in iced_switches(a):
            # the pointer rests on Multiplayer from the start: the capture waits for its help banner, which the
            # toolkit's form shows after its help delay (2 s) and the frozen captures show, not for a time
            wait_iced_help(g, 'the main menu help banner')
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
        elif a.exercise == 'iced':
            iced_tour(g, a, summary)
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
    ap.add_argument('--exercise', choices=['menu', 'sp-shells', 'tour', 'random-game', 'editor', 'ai-game', 'scenes',
                                           'iced'],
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
    ap.add_argument('--pt-rate', type=int,
                    help=f'pin the PT rate (network.pt_rate.min = max = N; iced: {ICED_PT_RATE} unless given)')
    a = ap.parse_args()
    if a.exercise == 'iced' and not a.pt_rate:
        a.pt_rate = ICED_PT_RATE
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
    if a.exercise == 'iced' and a.seed is None:
        a.seed = 2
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
