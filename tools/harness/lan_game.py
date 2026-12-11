"""TEST ONLY: a LAN game between two instances of the game on this machine, through the WON lobby's own UI.

The host and the joiner are the test-profile exe started directly under the UI fixture (fixture_driver.Game;
EETestFixture.cpp, its lobby hooks: "lobby ..." / "wonctl ..." / "wonlist ..." lines in ui-state.txt and the
"wonclick" / "wonkey" / "wonselect" commands, run on the lobby's own message loop). Nothing reads the game's memory.
mp_game.py bypasses the lobby; this driver does not: the host opens MultiPlayer -> Other Multiplayer (the LAN
screen) -> Host Game -> a name -> Create; the joiner opens the LAN screen, waits for the game in the LAN list (the
discovery broadcasts), selects it, Join, Ready; the host presses Start; both go through the connect dialog into the
game, and the game must run (physics ticks advancing in both, the same player count) for --play-seconds.

  python -I tools/harness/lan_game.py [--exe EXE] [--data TREE] [--out DIR] [--play-seconds 60] [--timeout 900] [--slot K]
                                     [--config ui_iced.lan_lobby=false]

Iced: the ui_iced switches are on by default (--config ui_iced.<screen>=false draws the toolkit's screen): the LAN screen and its game room are the iced screens
(crates/ee_game/src/iced_ui/lan_lobby.rs) standing in for the lobby's windows: both ends set their name, host,
join, ready and start through them ("iclick 30 <n>" on their probed widgets, "itype 30 <char>" into their inputs);
the lobby's own windows still open the lobby and its LAN screen. The lobby lines (game, host, clients, ready) come
from the lobby either way.

Evidence: --out (default build/lan_game/<time>[-s<K>]): host/ and joiner/ (game.log, ui/, the frames), summary.json;
the last line printed is "RESULT PASS|FAIL lan-game ...". Exit 0 on PASS.
Slot: --slot K (else EE_HARNESS_SLOT; tools/harness/slot.py run) holds both ends: they share the stage
build/fixture_game/stage-s<K> and one port offset 16 * (K + 1) (the TCP protocol's 33334/33335, the LAN discovery
broadcast 8585 and the lobby port 8888: the joiner reaches the host's game port by its own offset, and another slot's
games broadcast on another port, so its LAN list shows only this slot's game); the mutexes are s<K>-host and
s<K>-joiner. Unslotted, the ends use the default ports: then no other LAN game may run.
"""
import argparse
import json
import os
import pathlib
import re
import socket
import sys
import time

HERE = pathlib.Path(__file__).resolve().parent
ROOT = HERE.parents[1]
sys.path.insert(0, str(HERE))
import fixture_driver
import fixture_game
from ai_game import GAME
from fixture_driver import MAIN

MULTIPLAYER = 1              # main menu: 'MultiPlayer' (EEUIEMSEMultiPlayer -> EEStartExternalLobby)
GAME_SCREEN = 30             # the form EELobbyShowGameScreen pushes when the lobby game starts
# WONLobbyResourceGlobals.h LobbyResourceCtrlId (200000 + n) and WONLobbyGUI.h ControlIdType
ID_LAN, ID_LOGOUT, ID_HOST, ID_JOIN, ID_LEAVE, ID_START, ID_REFRESH = 200009, 200010, 200011, 200013, 200014, 200015, 200016
ID_ADD_LAN_NAME = 200019
ID_CHOOSE_ADAPTER = 200023   # Options -> Choose Network Adapter... (lobbyids.rs ID_ChooseNetworkAdapter)
# TEST ONLY (test profile, ctlgame.rs adapter_list): one more adapter after this machine's, the same on both ends
FAKE_ADAPTER = 'Fixture Adapter,10.11.12.13'
# the saved games the host's file dialog lists (the stage's Data/Saved Games: data\Saved Games\*.ees)
FIXTURE_SAVES = ('Fixture Game', 'Fixture Game 2')
ID_OK, ID_CANCEL = 100001, 100002
TAB_DIRECT, TAB_GAME, TAB_OPTIONS, TAB_HELP = 1, 2, 3, 4   # the LAN screen's tab buttons (WONTabCtrl: ids by index; the LAN tab is 0)
LOBBY_KEYS = ('shown', 'screen', 'lan', 'login', 'modal', 'game', 'host', 'clients', 'ready', 'allready', 'name')


def parse_lobby(text):
    """The fixture's lobby lines -> dict(open, lobby={...}, won_subview, won_dialog, ctls={...}, lists=[...])"""
    out = dict(open=False, lobby=None, won_subview=None, won_dialog=None, ctls={}, lists=[])
    for line in text.splitlines():
        p = line.split()
        try:
            if p[:2] == ['lobbyopen', '1']:
                out['open'] = True
            elif p[:1] == ['lobby'] and len(p) >= 23:
                row = {}
                for k in range(1, 23, 2):
                    row[p[k]] = p[k + 1] if p[k] == 'name' else int(p[k + 1])
                out['lobby'] = row
            elif p[:1] == ['wonstate'] and len(p) >= 5 and p[1] == 'subview' and p[3] == 'dialog':
                out['won_subview'] = p[2]
                out['won_dialog'] = p[4]
            elif p[:1] == ['wonctl'] and len(p) >= 8:
                out['ctls'][int(p[1])] = dict(x=int(p[2]), y=int(p[3]), w=int(p[4]), h=int(p[5]), enabled=int(p[6]),
                                              text=p[7])
            elif p[:1] == ['wonlist'] and len(p) >= 6:
                out['lists'].append(dict(items=int(p[3]), sel=int(p[5])))
            elif p[:1] == ['wontext'] and len(p) >= 2:
                out.setdefault('texts', []).append(p[1])
            elif p[:1] == ['wondirect'] and len(p) >= 3:
                out['direct'] = [] if p[1] == '0' else p[2].split('|')
        except (IndexError, ValueError):
            pass
    return out


LAN_FORM = 30                # the iced LAN lobby's form (iced_ui/lan_lobby.rs FORM_LAN_LOBBY)


def iced_on(a):
    """The run drives the iced LAN lobby (ui_iced.lan_lobby: on unless the run pins it off; fixture_game.iced_switches)."""
    return 'lan_lobby' in fixture_game.iced_switches(a)


def pause_iced_on(a):
    """The run draws the iced pause menu (ui_iced.pause_menu: on unless the run pins it off; fixture_game.iced_switches)."""
    return 'pause_menu' in fixture_game.iced_switches(a)


def dialogs_iced_on(a):
    """The run draws the lobby's dialogs with iced WonDialogs (ui_iced.won_dialogs: on unless the run pins it off; fixture_game.iced_switches)."""
    return 'won_dialogs' in fixture_game.iced_switches(a)


def staging_iced_on(a):
    """The run drives the iced staging room (ui_iced.won_staging: on unless the run pins it off; fixture_game.iced_switches)."""
    return 'won_staging' in fixture_game.iced_switches(a)


class End(fixture_game.Game):
    """One end of the LAN game: the staged exe under the fixture, its evidence in out/<label>."""

    def __init__(self, a, out, label):
        self.label = label
        self.rows = []   # the milestones' rows with their views (summary.json "milestones")
        # its own single-instance mutex (EECreateInstanceMutex, TEST ONLY: EE_TEST_INSTANCE <label> or s<K>-<label>)
        super().__init__(a, pathlib.Path(out) / label, label)

    def note(self, text):
        super().note(f'[{self.label}] {text}')

    def lobby(self):
        return parse_lobby(self.raw())

    def wait_lobby(self, pred, what, timeout=60):
        end = time.monotonic() + timeout
        while True:
            self.check_alive()
            st = self.lobby()
            if pred(st):
                return st
            if time.monotonic() > end:
                lines = [v for v in self.raw().splitlines()
                         if v.split(' ')[0] in ('lobbyopen', 'lobby', 'wonctl', 'wonlist', 'wontext', 'form', 'stack')]
                raise RuntimeError(f'[{self.label}] timeout waiting for {what}; the lobby state:\n' + '\n'.join(lines))
            time.sleep(0.25)

    def lobby_verdict(self, seq, timeout=15):
        end = time.monotonic() + timeout
        while time.monotonic() < end:
            self.check_alive()
            found = re.findall(rf'^TEST UI (lobby-\S+) .*\(seq {seq}, top form', self.game_output(), re.M)
            done = [v for v in found if v != 'lobby-posted']
            if done:
                return done[-1]
            if found and self.proc.poll() is not None:
                break
            time.sleep(0.2)
        return None

    def wonclick(self, control, what, timeout=60):
        """Waits for the control (visible, enabled), clicks it through the lobby's event queue."""
        self.wait_lobby(lambda s: s['ctls'].get(control, {}).get('enabled') == 1, f'control {control} ({what}) enabled', timeout)
        seq = self.command(f'wonclick {control} 0')
        verdict = self.lobby_verdict(seq)
        if verdict != 'lobby-clicked':
            raise RuntimeError(f'[{self.label}] {what}: the lobby says {verdict!r} for wonclick {control}')
        self.note(f'LOBBY {what}: control {control} clicked')
        return seq

    def wonclickat(self, x, y, what):
        seq = self.command(f'wonclickat {x} {y}')
        verdict = self.lobby_verdict(seq)
        if verdict != 'lobby-clicked':
            raise RuntimeError(f'[{self.label}] {what}: the lobby says {verdict!r} for wonclickat {x} {y}')
        self.note(f'LOBBY {what}: clicked at {x},{y}')

    def wontype(self, text, what):
        for ch in text:
            seq = self.command(f'wonkey {ord(ch)} 0')
            verdict = self.lobby_verdict(seq)
            if verdict != 'lobby-typed':
                raise RuntimeError(f'[{self.label}] {what}: the lobby says {verdict!r} for wonkey {ord(ch)}')
        self.note(f'LOBBY {what}: typed {text!r}')

    def wonselect(self, index, item, what):
        seq = self.command(f'wonselect {index} {item}')
        verdict = self.lobby_verdict(seq)
        if verdict != 'lobby-selected':
            raise RuntimeError(f'[{self.label}] {what}: the lobby says {verdict!r} for wonselect {index} {item}')
        self.note(f'LOBBY {what}: list {index} item {item} selected')

    def woninternet(self, mode, what):
        seq = self.command(f'woninternet {mode} 0')
        verdict = self.lobby_verdict(seq)
        if verdict != 'lobby-clicked':
            raise RuntimeError(f'[{self.label}] {what}: the lobby says {verdict!r} for woninternet {mode}')
        self.note(f'LOBBY {what}: woninternet {mode}')

    def iced_index(self, key, what, timeout=60):
        """Waits for the iced LAN lobby's widget `key`; its index in the probe list."""
        end = time.monotonic() + timeout
        while True:
            self.check_alive()
            st = self.state()
            found = [i for i, w in st['iced'].items() if w['key'] == key]
            if found:
                return found[0]
            if time.monotonic() > end:
                raise RuntimeError(f'[{self.label}] timeout waiting for the iced widget {key} ({what}); iced {st["iced"]}')
            time.sleep(0.25)

    def iced_verdict(self, seq, want, what, timeout=10):
        end = time.monotonic() + timeout
        while self.verdict(seq) is None and time.monotonic() < end:
            time.sleep(0.1)
        verdict = self.verdict(seq)
        if verdict != want:
            raise RuntimeError(f'[{self.label}] {what}: the fixture says {verdict!r}')

    def iclick(self, key, what, timeout=60):
        """Clicks the iced LAN lobby's widget `key` (once it is listed)."""
        n = self.iced_index(key, what, timeout)
        seq = self.command(f'iclick {LAN_FORM} {n}')
        self.iced_verdict(seq, 'iced-clicked', what)
        self.note(f'ICED {what}: {key} clicked')
        time.sleep(0.5)   # the click's message runs at the next frame, its action at the next lobby pass

    def itype(self, key, text, what):
        """Focuses the iced input `key`, clears it and types `text`."""
        self.iclick(key, what)
        for ch in [None, *text]:
            seq = self.command(f'itype {LAN_FORM} {0 if ch is None else ord(ch)}')
            self.iced_verdict(seq, 'iced-typed', what)
            time.sleep(0.05)
        self.note(f'ICED {what}: typed {text!r}')
        time.sleep(0.5)

    def capture(self, name, view=None):
        """The frame `<label>-<name>`; with `view` (a function of the ui-state text) its row names the view this run
        shows (tools/iced_compare.py EXPECTED_VIEWS checks it on both runs)."""
        raw = self.raw() if view is not None else None
        try:
            pixels = fixture_driver.capture_frame(self, f'{self.label}-{name}')
            (self.out / f'{self.label}-{name}.txt').write_text(self.raw(), encoding='latin-1')
        except RuntimeError as error:   # evidence only
            self.note(f'CAPTURE {name} skipped: {error}')
            return None
        if view is not None:
            self.rows.append(dict(milestone=f'{self.label}-{name}', view=view(raw)))
            self.note(f'VIEW {name}: {self.rows[-1]["view"]}')
        return pixels


def find_wonctl_by_text(g, text_needle, timeout=30):
    """Find a visible wonctl line by its label text (handles duplicate control IDs such as id=1)."""
    end = time.monotonic() + timeout
    while True:
        g.check_alive()
        for line in g.raw().splitlines():
            p = line.split()
            if p[:1] == ['wonctl'] and len(p) >= 8 and p[7] == text_needle:
                return dict(id=int(p[1]), x=int(p[2]), y=int(p[3]), w=int(p[4]), h=int(p[5]),
                            enabled=int(p[6]), text=p[7])
        if time.monotonic() > end:
            raise RuntimeError(f'[{g.label}] timed out waiting for wonctl {text_needle!r}')
        time.sleep(0.2)


def iced_keys(raw):
    return {line.split()[2] for line in raw.splitlines() if line.split()[:1] == ['iced'] and len(line.split()) >= 3}


def lobby_dialog(raw):
    """The lobby's active lobbyops / logicshell dialog kind (the fixture's "wonstate ... dialog <kind>"), or None."""
    kind = parse_lobby(raw).get('won_dialog')
    return None if kind in (None, 'none') else kind


# A view and the iced widgets it draws when iced stands in for the lobby (its probe keys)
LOBBY_VIEW_KEYS = {'lan_password_prompt': {'lan_join_password', 'lan_join_confirm', 'lan_join_cancel'},
                   'message_box': {'won_error_back'},
                   'yes_no': {'won_confirm_ok', 'won_confirm_cancel'},
                   'lan_name': {'won_lan_name_input', 'won_lan_name_ok', 'won_lan_name_cancel'},
                   'lan_port': {'won_lan_port_input', 'won_lan_port_ok', 'won_lan_port_cancel'},
                   'choose_adapter': {'won_adapter_ok', 'won_adapter_cancel'},
                   'lobby_file': {'won_file_delete', 'won_file_load', 'won_file_cancel'},
                   'direct_connect': {'won_dc_name', 'won_dc_address', 'won_dc_add', 'won_dc_cancel'}}
# the connect dialog's one button: the host's Abort Launch, a player's Leave Game
CONNECT_KEYS = {True: {'won_connect_abort'}, False: {'won_connect_leave'}}


def lobby_view(raw):
    """The lobby's view in this run, from the lobby's own state and, when an iced screen draws, its widgets:
    'message_box' (the lobby's OK box: lobbyops MessageBox), 'lan_password_prompt' (asked for a protected game's
    password: the lobby's own PasswordDialog, a modal of the lobby's with the OK button, or the iced LAN screen's
    prompt), 'modal' (another modal of the lobby's) or 'none'; '...:iced=<keys>' when the iced widgets drawn are not
    that view's."""
    st = parse_lobby(raw)
    keys = iced_keys(raw)
    kind = lobby_dialog(raw)
    if kind == 'password' and st.get('won_subview') == 'lan':
        view = 'lan_password_prompt'   # the LAN logic's PasswordDialog (logicshell LanPasswordDialog)
    elif kind is not None:
        view = kind
    elif keys & LOBBY_VIEW_KEYS['lan_password_prompt']:
        view = 'lan_password_prompt'
    elif st['lobby'] is not None and st['lobby']['modal'] == 1 and ID_OK in st['ctls'] and 'Password' in ' '.join(
            st.get('texts', [])):
        view = 'lan_password_prompt'
    elif st['lobby'] is not None and st['lobby']['modal'] == 1:
        view = 'modal'
    else:
        view = 'none'
    want = LOBBY_VIEW_KEYS.get(view)
    if view == 'connect_wait' and st['lobby'] is not None:
        want = CONNECT_KEYS[st['lobby']['host'] == 1]
    if keys and want is not None and not want <= keys:
        view += ':iced=' + ','.join(sorted(keys))
    return view


def capture_lobby_tabs(g):
    """From the LAN screen, visit Direct Connect, Options, and Help tabs, capturing each, then return to LAN."""
    dc = find_wonctl_by_text(g, 'Direct_Connect')
    g.wonclickat(dc['x'] + dc['w'] // 2, dc['y'] + dc['h'] // 2, 'Direct Connect tab')
    time.sleep(1)
    g.capture('direct-connect')
    capture_direct_connect_dialog(g)

    opt = find_wonctl_by_text(g, 'Options')
    g.wonclickat(opt['x'] + opt['w'] // 2, opt['y'] + opt['h'] // 2, 'Options tab')
    time.sleep(1)
    g.capture('lobby-options')
    capture_lan_name_port(g)

    hlp = find_wonctl_by_text(g, 'Help')
    g.wonclickat(hlp['x'] + hlp['w'] // 2, hlp['y'] + hlp['h'] // 2, 'Help tab')
    time.sleep(1)
    g.capture('lobby-help')

    # Return to the LAN tab (sits directly left of Direct_Connect).
    g.wonclickat(dc['x'] - dc['w'] // 2, dc['y'] + dc['h'] // 2, 'the LAN tab')
    g.wait_lobby(lambda s: s['ctls'].get(ID_HOST, {}).get('enabled') == 1, 'the LAN tab restored', 30)


# the Direct Connect tab's Add button at 1024 x 768 (measured from its captures: no control id the fixture lists)
DIRECT_ADD_BUTTON = (294, 662)
DIRECT_NAME, DIRECT_ADDRESS = 'loopback', '127.0.0.1'


def open_direct_connect_dialog(g):
    """The Direct Connect tab's Add (the lobby's own button, in both runs): its DirectConnectDialog."""
    g.wonclickat(*scaled(g, DIRECT_ADD_BUTTON), 'Add (Direct Connect)')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'direct_connect', 'the Direct Connect dialog', 30)


def capture_direct_connect_dialog(g):
    """On the Direct Connect tab: Add (the lobby's DirectConnectDialog), captured with its identity, cancelled."""
    open_direct_connect_dialog(g)
    time.sleep(1)
    g.capture('dialog-direct-connect', view=lobby_view)
    close_lobby_dialog(g, 'direct_connect', 'won_dc_cancel')


def direct_connect_check(g, iced):
    """The joiner's Direct Connect -> Add with a name and the loopback address (through iced WonDialogs or the lobby's
    own dialog): the lobby lists the game on its Direct Connect tab under that name. Back to the LAN tab after."""
    dc = find_wonctl_by_text(g, 'Direct_Connect')
    g.wonclickat(dc['x'] + dc['w'] // 2, dc['y'] + dc['h'] // 2, 'Direct Connect tab')
    open_direct_connect_dialog(g)
    if iced:
        g.itype('won_dc_name', DIRECT_NAME, 'the Direct Connect name')
        g.itype('won_dc_address', DIRECT_ADDRESS, 'the Direct Connect address')
        g.iclick('won_dc_add', 'Add (the Direct Connect dialog)')
    else:
        g.wontype(DIRECT_NAME, 'the Direct Connect name')   # the name input has the focus (RequestFocus)
        st = g.wait_lobby(lambda s: ID_OK in s['ctls'], "the dialog's Add", 30)
        add = st['ctls'][ID_OK]
        # the address input: 10 above Add, centred over the dialog (DirectConnectDialog.cfg)
        g.wonclickat(add['x'] + add['w'], add['y'] - 10 - (add['h'] - 8) // 2, 'the Direct Connect address')
        g.wontype(DIRECT_ADDRESS, 'the Direct Connect address')
        g.wonclick(ID_OK, 'Add (the Direct Connect dialog)')
    st = g.wait_lobby(lambda s: s.get('won_dialog') == 'none' and DIRECT_NAME in s.get('direct', []),
                      'the loopback game in the Direct Connect list', 60)
    g.note(f'LOBBY Direct Connect list: {st.get("direct")}')
    g.direct_connect = st.get('direct')
    g.wonclickat(dc['x'] - dc['w'] // 2, dc['y'] + dc['h'] // 2, 'the LAN tab')
    g.wait_lobby(lambda s: s['ctls'].get(ID_HOST, {}).get('enabled') == 1, 'the LAN tab restored', 30)


def close_lobby_dialog(g, kind, cancel_key):
    """Cancels the lobby's dialog `kind`: its iced Cancel when iced draws it, else the lobby's own Cancel."""
    if cancel_key in iced_keys(g.raw()):
        g.iclick(cancel_key, f'Cancel ({kind})')
    else:
        g.wonclick(ID_CANCEL, f'Cancel ({kind})')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'none' and s['lobby'] is not None and s['lobby']['modal'] == 0,
                 f'the {kind} dialog closed', 30)


def capture_lan_name_port(g):
    """On the LAN screen's Options tab: Add (the lobby's LAN name dialog) and Change (its LAN port dialog), each
    captured with its identity (the lobby's wonstate dialog, the iced dialog's widgets when iced draws it) and
    cancelled."""
    g.wonclick(ID_ADD_LAN_NAME, 'Add (LAN name)')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'lan_name', 'the LAN name dialog', 30)
    time.sleep(1)
    g.capture('dialog-lan-name', view=lobby_view)
    close_lobby_dialog(g, 'lan_name', 'won_lan_name_cancel')
    change = find_wonctl_by_text(g, 'Change')
    g.wonclickat(change['x'] + change['w'] // 2, change['y'] + change['h'] // 2, 'Change (LAN port)')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'lan_port', 'the LAN port dialog', 30)
    time.sleep(1)
    g.capture('dialog-lan-port', view=lobby_view)
    close_lobby_dialog(g, 'lan_port', 'won_lan_port_cancel')
    # Choose Network Adapter...: the lobby's adapter dialog (the test profile's fake adapter after this machine's)
    g.wonclick(ID_CHOOSE_ADAPTER, 'Choose Network Adapter')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'choose_adapter', 'the adapter dialog', 30)
    time.sleep(1)
    g.capture('dialog-adapter', view=lobby_view)
    close_lobby_dialog(g, 'choose_adapter', 'won_adapter_cancel')


def capture_file_dialog(g):
    """The host's Game Type -> Saved Game (the lobby's own change, on both runs: the fixture's wongametype): the lobby's
    file dialog lists the stage's saved games; captured with its identity and cancelled (the room stays a random
    map)."""
    seq = g.command('wongametype 1 0')
    verdict = g.lobby_verdict(seq)
    if verdict != 'lobby-selected':
        raise RuntimeError(f'[{g.label}] Game Type -> Saved Game: the lobby says {verdict!r}')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'lobby_file', 'the file dialog', 30)
    time.sleep(1)
    fixture_game.wait_iced_synced(g, 'the file dialog drawn')
    g.capture('dialog-file', view=lobby_view)
    close_lobby_dialog(g, 'lobby_file', 'won_file_cancel')


def write_fixture_saves():
    """The saved games the file dialog lists (empty files: only their names are read until one is loaded)."""
    folder = fixture_game.STAGE / 'Data' / 'Saved Games'
    folder.mkdir(parents=True, exist_ok=True)
    for name in FIXTURE_SAVES:
        (folder / f'{name}.ees').write_bytes(b'')


def capture_staging_team_chat(host, joiner, staging_iced=False):
    """Switch both host and joiner to the staging Team Chat tab and capture both views: the iced room's tab
    (ws_tab_team_chat) when ui_iced.won_staging is on, else the lobby's own Team_Chat control."""
    for g in (host, joiner):
        if staging_iced:
            g.iclick('ws_tab_team_chat', 'Team Chat tab')
            continue
        tc = find_wonctl_by_text(g, 'Team_Chat')
        g.wonclickat(tc['x'] + tc['w'] // 2, tc['y'] + tc['h'] // 2, 'Team Chat tab')
    time.sleep(1)
    host.capture('staging-team-chat')
    joiner.capture('staging-team-chat')


def capture_leave_confirm(g, iced):
    """The host's Leave in the staging room: the lobby asks to dissolve the game (stagingobj leave_game: lobbyops
    YesNo, drawn by the lobby or by iced WonDialogs' Confirm); captured, answered No (the game stays)."""
    if iced:
        g.iclick('ws_leave', 'Leave')
    else:
        g.wonclick(ID_LEAVE, 'Leave')
    g.wait_lobby(lambda s: lobby_dialog(g.raw()) == 'yes_no', 'the dissolve question', 60)
    if iced:
        g.iced_index('won_confirm_cancel', 'the iced question')
    time.sleep(1)
    g.capture('dialog-confirm', view=lobby_view)
    if iced:
        g.iclick('won_confirm_cancel', 'No (stay)')
    else:
        g.wonclick(ID_CANCEL, 'No (stay)')
    g.wait_lobby(lambda s: lobby_dialog(g.raw()) is None and s['lobby'] is not None and s['lobby']['game'] == 1,
                 'the question answered, still in the game', 60)


SPLASH = 23                  # the loading screen (form 23)
PAUSE = 28                   # the pause menu (form 28)
MP_HALT_PT = 60              # the tick both ends stand at for the multiplayer pause menu (the same in runs A and B)
MP_FROZEN_MS = 10000         # their graphics clock, pinned (fixture_game.py ICED_FROZEN_MS)
MP_SEED = 2                  # EE_TEST_SEED of both ends with --launch-holds: the same map in runs A and B


def splash_line(raw):
    """The fixture's loading screen line -> dict(load=(cur, max), players=n, rows=[(name, cur, max)]) or None."""
    for line in raw.splitlines():
        p = line.split()
        if p[:2] == ['splash', 'load'] and len(p) >= 7 and p[3] == 'players' and p[5] == 'rows':
            cur, mx = (int(v) for v in p[2].split('/'))
            rows = []
            if p[6] != '-':
                for r in p[6].split(','):
                    name, bar = r.rsplit(':', 1)
                    rc, rm = (int(v) for v in bar.split('/'))
                    rows.append((name, rc, rm))
            return dict(load=(cur, mx), players=int(p[4]), rows=rows)
    return None


def load_held(raw):
    """The fixture's load hold has been reached ("loadhold 1 1")."""
    return any(line.split() == ['loadhold', '1', '1'] for line in raw.splitlines())


def splash_view(raw):
    """The loading screen's view in this run: 'splash_multiplayer' when the toolkit's form 23 shows a full main bar
    and a full row for each of the two players (the hold's frame), with the iced splash's bar drawn when iced draws;
    else what it shows."""
    st = fixture_driver.parse_state(raw)
    sp = splash_line(raw)
    if st.get('form') != SPLASH or sp is None:
        return f'form {st.get("form")}'
    full = sp['load'][0] == sp['load'][1] and sp['players'] == 2 and all(c == m for _, c, m in sp['rows'])
    view = 'splash_multiplayer' if full else f'splash load {sp["load"]} rows {sp["rows"]}'
    keys = iced_keys(raw)
    if keys and 'load_progress' not in keys:
        view += ':iced=' + ','.join(sorted(keys))
    return view


def pause_view(raw):
    """The pause menu's view: 'pause_menu_multiplayer' (form 28 in a multiplayer session; its iced Return to Game when
    iced draws)."""
    st = fixture_driver.parse_state(raw)
    multiplayer = fixture_driver.parse_telemetry(raw).get('multiplayer')
    if st.get('form') != PAUSE:
        return f'form {st.get("form")}'
    view = 'pause_menu_multiplayer' if multiplayer else 'pause_menu_single'
    keys = iced_keys(raw)
    if keys and 'return_to_game' not in keys:
        view += ':iced=' + ','.join(sorted(keys))
    return view


def iced_drawn(raw):
    """The fixture's 'iced_drawn <frames> <screens...>' line: the graphics thread's iced frames and the screens its
    last one drew (None without the line)."""
    for line in raw.splitlines():
        part = line.split()
        if part[:1] == ['iced_drawn'] and len(part) >= 2:
            return int(part[1]), part[2:]
    return None


def wait_iced_drawn(g, screen, what, frames=3, timeout=60):
    """Waits until the graphics thread drew `frames` more iced frames, the last with `screen` up."""
    start = iced_drawn(g.raw())
    if start is None:
        raise RuntimeError(f'[{g.label}] {what}: the fixture reports no iced_drawn line')
    end = time.monotonic() + timeout
    while True:
        now = iced_drawn(g.raw())
        if now and now[0] >= start[0] + frames and screen in now[1]:
            g.note(f'ICED {what}: frame {now[0]} drew {" ".join(now[1])}')
            return now
        if time.monotonic() > end:
            raise RuntimeError(f'[{g.label}] {what}: iced_drawn {now} (from {start}) within {timeout} s')
        time.sleep(0.2)


def fixture_cmd(g, line, want, what, timeout=15):
    """A fixture command and its verdict."""
    seq = g.command(line)
    end = time.monotonic() + timeout
    while g.verdict(seq) is None and time.monotonic() < end:
        time.sleep(0.1)
    if g.verdict(seq) != want:
        raise RuntimeError(f'[{g.label}] {what}: the fixture says {g.verdict(seq)!r} for {line!r}')
    g.note(f'FIXTURE {what}: {line}')


def launch_holds(host, joiner, a, launch, summary):
    """--launch-holds: the staged game started with both ends' load held (the test profile's loadhold), the loading
    screens captured at the same frame (bars full, waiting for the players), then both ends halted at MP_HALT_PT and
    the host's pause menu captured over the same world in both runs."""
    ends = (host, joiner)
    for g in ends:   # set before the start (any top form): the load must not report itself loaded before the hold
        fixture_cmd(g, 'loadhold 0 0 1', 'load-held', 'the load hold')
    # the launch's connect dialog held as listed on both ends (the test profile's wonhold: the players' connection
    # statuses wait), captured, then let go on
    for g in ends:
        seq = g.command('wonhold 1 0')
        if g.lobby_verdict(seq) != 'lobby-held':
            raise RuntimeError(f'[{g.label}] the connect hold: the lobby says {g.lobby_verdict(seq)!r}')
    launch()
    for g in ends:
        g.wait_lobby(lambda s, g=g: lobby_dialog(g.raw()) == 'connect_wait', 'the connect dialog', 120)
    time.sleep(1)
    for g in ends:
        g.capture('connect-wait', view=lobby_view)
    for g in ends:
        seq = g.command('wonhold 0 0')
        if g.lobby_verdict(seq) != 'lobby-held':
            raise RuntimeError(f'[{g.label}] the connect hold released: the lobby says {g.lobby_verdict(seq)!r}')
    for g in ends:
        g.wait(lambda s: s['form'] == SPLASH, 'the loading screen', 180)
    for g in ends:
        g.wait(lambda s, g=g: load_held(g.raw()), 'the load held', 240)
    # the players' 100 percent reaches the other end as a message; then both screens stand still
    for g in ends:
        g.wait(lambda s, g=g: splash_view(g.raw()).startswith('splash_multiplayer'), 'both players loaded', 60)
    for g in ends:   # the pointer at one place in both runs (an iced Start click moved it)
        fixture_driver.pointer(g, SPLASH, *fixture_driver.PARK)
    time.sleep(1)
    for g in ends:
        fixture_game.wait_iced_synced(g, 'the loading screen drawn loaded')
    for g in ends:
        g.capture('splash-mp', view=splash_view)
        fixture_cmd(g, f'halt {SPLASH} 0 {MP_HALT_PT}', 'halted', 'the halt')
        fixture_cmd(g, f'freeze {SPLASH} 1 {MP_FROZEN_MS}', 'frozen', 'the frozen clock')
    for g in ends:
        fixture_cmd(g, 'loadhold 0 0 0', 'load-held', 'the load released')
    for g in ends:
        g.wait(lambda s: s['form'] == GAME and s['telemetry'].get('map') and s['telemetry'].get('ticks', 0) >= MP_HALT_PT,
               f'PT {MP_HALT_PT}', 240)
    time.sleep(1)
    for g in ends:
        ticks = g.state()['telemetry'].get('ticks')
        if ticks != MP_HALT_PT:
            raise RuntimeError(f'[{g.label}] the halt at PT {MP_HALT_PT} landed on PT {ticks}')
        fixture_driver.dismiss(g, g.state())
    summary['halt_pt'] = MP_HALT_PT
    fixture_game.press(host, a, {}, GAME, 'hud_options', fixture_game.EV['mg_options'], (PAUSE,), 'the pause menu')
    # the halted multiplayer game presents few frames: an iced menu takes some seconds to reach one. With the iced
    # pause menu on, wait for its widgets (its frame drawn: up to 60 s on a loaded machine); then the same wait in
    # both runs
    if pause_iced_on(a):
        host.iced_index('return_to_game', 'the iced pause menu drawn', timeout=60)
    time.sleep(5)
    fixture_driver.pointer(host, PAUSE, *fixture_driver.PARK)   # off the menu, at one place in both runs
    if pause_iced_on(a):
        # the halted game draws a frame or two a second: the capture waits for frames drawn with the menu after the
        # pointer moved (the iced_drawn line: the graphics thread's frames and the screens they drew)
        wait_iced_drawn(host, 'PauseMenu', 'the iced pause menu drawn after the pointer moved')
    host.capture('pause-menu-mp', view=pause_view)
    fixture_game.press(host, a, {}, PAUSE, 'return_to_game', fixture_game.EV['go_return'], (GAME,), 'the pause menu closed')


def capture_internet_screens(g):
    """From LoginScreen, exercise Login, Create Account, TOU, Credits, Internet Lobby, and Add Friend."""
    # 1. Simulate online init complete -> LoginCtrl enabled on LoginScreen
    g.woninternet(1, 'init complete -> Login')
    g.wait_lobby(lambda s: s.get('won_subview') == 'login' and s.get('won_dialog') == 'none',
                 'Login sub-view', 30)
    time.sleep(1)
    g.capture('internet-login')

    # 2. Switch LoginScreen right panel to CreateAccountCtrl
    g.woninternet(2, 'Create Account')
    g.wait_lobby(lambda s: s.get('won_subview') == 'create_account' and s.get('won_dialog') == 'none',
                 'Create Account sub-view', 30)
    time.sleep(1)
    g.capture('internet-create-account')
    g.woninternet(0, 'restore MOTD panel')
    g.wait_lobby(lambda s: s.get('won_subview') == 'login', 'MOTD panel restored', 30)
    time.sleep(0.5)

    # 3. Modal Terms of Use dialog
    g.woninternet(3, 'Terms of Use dialog')
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['modal'] == 1 and s.get('won_dialog') == 'tou',
                 'TOU dialog open', 30)
    time.sleep(1)
    g.capture('internet-tou')
    g.woninternet(7, 'close TOU dialog')
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['modal'] == 0 and s.get('won_dialog') == 'none',
                 'TOU dialog closed', 30)

    # 4. Modal Credits dialog
    g.woninternet(4, 'Credits dialog')
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['modal'] == 1 and s.get('won_dialog') == 'credits',
                 'Credits dialog open', 30)
    time.sleep(1)
    g.capture('internet-credits')
    g.woninternet(7, 'close Credits dialog')
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['modal'] == 0 and s.get('won_dialog') == 'none',
                 'Credits dialog closed', 30)

    # 5. Internet Lobby & Rooms screen
    g.woninternet(5, 'Internet Lobby screen')
    g.wait_lobby(
        lambda s: (s['lobby'] is not None and s['lobby']['screen'] == 2
                   and s.get('won_subview') == 'internet_lobby' and s.get('won_dialog') == 'none'),
        'Internet Lobby screen', 30,
    )
    time.sleep(1)
    g.capture('internet-lobby')

    # 6. Modal Add Friend dialog over Internet Lobby
    g.woninternet(6, 'Add Friend dialog')
    g.wait_lobby(
        lambda s: s['lobby'] is not None and s['lobby']['modal'] == 1 and s.get('won_dialog') == 'add_friend',
        'Add Friend dialog open', 30,
    )
    time.sleep(1)
    g.capture('dialog-add-friend')
    g.woninternet(7, 'close Add Friend dialog')
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['modal'] == 0 and s.get('won_dialog') == 'none',
                 'Add Friend dialog closed', 30)

    # Return to LoginScreen so Other Multiplayer -> LAN proceeds identically
    g.woninternet(8, 'return to LoginScreen')
    g.wait_lobby(
        lambda s: s['lobby'] is not None and s['lobby']['login'] == 1 and s.get('won_subview') == 'login',
        'LoginScreen restored', 30,
    )
    time.sleep(0.5)


def open_lan_screen(g, visit_internet=False):
    """Main menu -> MultiPlayer -> the lobby -> Other Multiplayer (the LAN screen)."""
    g.wait(lambda s: s['form'] == MAIN, 'the main menu', 180)
    g.note('MAIN MENU reached')
    seq = g.command(f'click {MAIN} {MULTIPLAYER}')
    g.wait(lambda s: s['command'] >= seq, 'the MultiPlayer click', 30)
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['shown'] == 1, 'the lobby shown', 120)
    g.note('LOBBY shown')
    time.sleep(2)
    g.capture('lobby-open')
    if visit_internet:
        capture_internet_screens(g)
    g.wonclick(ID_LAN, 'Other Multiplayer', 90)
    st = g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['lan'] == 1, 'the LAN screen', 60)
    g.note(f'LOBBY LAN screen: lists {st["lists"]}')
    time.sleep(1)
    g.capture('lan-screen')


def set_lan_name(g, name):
    """The LAN player name through the Options tab (Add -> the name dialog -> OK), then back to the LAN tab.
    The default name carries a number made from the local IP address, so both instances start with the same one
    and the host refuses the joiner ("already being used by another player")."""
    g.wonclick(TAB_OPTIONS, 'the Options tab')
    g.wonclick(ID_ADD_LAN_NAME, 'Add (LAN name)')
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['modal'] == 1 and ID_OK in s['ctls'], 'the LAN name dialog', 30)
    g.wontype(name, 'the LAN name')
    g.wonclick(ID_OK, 'OK (LAN name)')
    st = g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['modal'] == 0 and TAB_DIRECT in s['ctls'],
                      'the name dialog closed', 30)
    tab = st['ctls'][TAB_DIRECT]   # the LAN tab (id 0: not listed) sits left of the Direct Connect tab
    g.wonclickat(tab['x'] - tab['w'] // 2, tab['y'] + tab['h'] // 2, 'the LAN tab')
    g.wait_lobby(lambda s: s['ctls'].get(ID_HOST, {}).get('enabled') == 1, 'the LAN tab shown', 30)
    g.note(f'LOBBY LAN name set to {name!r}')


def set_lan_name_iced(g, name):
    """The LAN name in the iced browser's name field (the lobby's name is saved as it changes)."""
    g.itype('lan_player_name', name, 'the LAN name')
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['lan'] == 1, 'the LAN screen', 30)
    g.note(f'LOBBY LAN name set to {name!r}')


GAME_PASSWORD, WRONG_PASSWORD = 'pw1', 'bad'
# the toolkit's Create Game dialog at 1024 x 768 (measured from its captures): the Password radio and the password
# input below it, shown once the radio is chosen (neither has a control id the fixture lists)
CREATE_PASSWORD_RADIO, CREATE_PASSWORD_INPUT = (392, 406), (560, 440)


def scaled(g, at):
    w, h = g.state().get('window') or (1024, 768)
    return int(at[0] * w / 1024), int(at[1] * h / 768)


def host_game_iced(g, name, launch_key='lan_launch', password=None):
    g.iclick('lan_host', 'Host Game')
    # the capture waits for frames that drew the dialog (a capture taken at once can show the LAN screen without it):
    # its name box probed (a frame laid it out), then frames drawn after that one (the dialog is the LAN screen's)
    g.iced_index('lan_create_name', 'the Create Game dialog')
    wait_iced_drawn(g, 'LanLobby', 'the Create Game dialog drawn')
    g.capture('create-dialog')
    g.itype('lan_create_name', name, 'the game name')
    if password:
        g.itype('lan_create_password', password, 'the game password')
    g.iclick('lan_create_confirm', 'Create Game')
    st = g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['game'] == 1 and s['lobby']['host'] == 1, 'the hosted game', 60)
    g.note(f'LOBBY hosting {st["lobby"]["name"]!r}: clients {st["lobby"]["clients"]}')
    g.iced_index(launch_key, 'the iced game room')
    time.sleep(1)
    g.capture('staging-host')


def iced_lan(raw):
    """The iced LAN lobby's selection line ("iced_lan selected <0|1> joinable <0|1>", while it is the top screen) ->
    (selected, joinable), None without it."""
    for line in raw.splitlines():
        p = line.split()
        if p[:2] == ['iced_lan', 'selected'] and len(p) >= 5 and p[3] == 'joinable':
            return int(p[2]), int(p[4])
    return None


def select_joinable_game(g, what, timeout=90):
    """The first iced LAN game selected, then waited for until the lobby lists it as joinable (its details still
    arriving on a loaded machine): Join is enabled before it is clicked, so one click starts the join. The row is
    clicked again only when the screen says no game is selected (the selection is dropped when the game leaves the
    list)."""
    end = time.monotonic() + timeout
    while True:
        g.check_alive()
        st = iced_lan(g.raw())
        if st == (1, 1):
            g.note(f'ICED {what}: the selected game is joinable')
            return
        if time.monotonic() > end:
            raise RuntimeError(f'[{g.label}] {what}: the iced LAN game is not selected and joinable in {timeout} s '
                               f'(iced_lan {st})')
        if st is not None and st[0] == 0:
            g.iclick('lan_game_row_0', f'the first LAN game ({what})')
            settle = time.monotonic() + 10
            while (iced_lan(g.raw()) or (0, 0))[0] == 0 and time.monotonic() < settle:
                g.check_alive()
                time.sleep(0.1)
        else:
            time.sleep(0.2)


def iced_join_prompt(g, what, timeout=90):
    """The first iced LAN game selected and, once joinable, joined until its password prompt shows."""
    select_joinable_game(g, what, timeout)
    g.iclick('lan_join', f'Join Game ({what})')
    g.iced_index('lan_join_password', f'the password prompt ({what})', timeout=30)


def join_password_iced(g):
    """The protected game's join through the iced LAN screen: its password prompt captured, a wrong password (the
    lobby's message box, drawn by iced, captured and closed: the join ends), then the right one."""
    iced_join_prompt(g, 'the join')
    time.sleep(1)
    g.capture('lan-password', view=lobby_view)
    g.itype('lan_join_password', WRONG_PASSWORD, 'a wrong password')
    g.iclick('lan_join_confirm', 'OK (wrong password)')
    g.wait_lobby(lambda s: lobby_dialog(g.raw()) == 'message_box', 'the wrong password message', 90)
    g.iced_index('won_error_back', 'the iced message box')
    time.sleep(1)
    g.capture('dialog-error', view=lobby_view)
    g.iclick('won_error_back', 'OK (the message)')
    g.wait_lobby(lambda s: lobby_dialog(g.raw()) is None and s['lobby'] is not None and s['lobby']['game'] == 0,
                 'the join ended', 60)
    iced_join_prompt(g, 'the join again')
    g.itype('lan_join_password', GAME_PASSWORD, 'the password')
    g.iclick('lan_join_confirm', 'OK (the password)')


def join_password(g):
    """The protected game's join through the lobby's own windows: its password dialog captured, a wrong password (the
    lobby's message box, captured and closed: the dialog asks again), then the right one."""
    st = g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['modal'] == 1 and ID_OK in s['ctls'],
                      'the password dialog', 60)
    g.note(f'LOBBY password dialog: texts {st.get("texts")}')
    time.sleep(1)
    g.capture('lan-password', view=lobby_view)
    g.wontype(WRONG_PASSWORD, 'a wrong password')
    g.wonclick(ID_OK, 'OK (wrong password)')
    g.wait_lobby(lambda s: lobby_dialog(g.raw()) == 'message_box', 'the wrong password message', 90)
    time.sleep(1)
    g.capture('dialog-error', view=lobby_view)
    g.wonclick(ID_CANCEL, 'OK (the message)')   # the lobby's message box: its one button carries the Cancel id
    g.wait_lobby(lambda s: lobby_dialog(g.raw()) in (None, 'password') and s['lobby'] is not None
                 and s['lobby']['modal'] == 1 and ID_OK in s['ctls'], 'the password dialog again', 60)
    g.wontype(GAME_PASSWORD, 'the password')
    g.wonclick(ID_OK, 'OK (the password)')


def join_game_iced(g, name, timeout, ready_key='lan_ready', password=False):
    """Waits for the iced LAN list to show a game (Refresh every 20 s), selects the first and joins it."""
    end = time.monotonic() + timeout
    last_refresh = time.monotonic()
    while not any(w['key'] == 'lan_game_row_0' for w in g.state()['iced'].values()):
        g.check_alive()
        if time.monotonic() > end:
            raise RuntimeError(f'[{g.label}] no LAN game appeared in {timeout} s in the iced list')
        if time.monotonic() - last_refresh > 20:
            last_refresh = time.monotonic()
            g.iclick('lan_refresh', 'Refresh')
        time.sleep(1)
    g.capture('lan-list')
    if password:
        join_password_iced(g)
    else:
        select_joinable_game(g, 'the join')
        g.iclick('lan_join', 'Join Game')
    st = g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['game'] == 1, 'the joined game', 90)
    if name and st['lobby']['name'] != name:
        raise RuntimeError(f'[{g.label}] joined {st["lobby"]["name"]!r}, not {name!r}')
    g.note(f'LOBBY joined {st["lobby"]["name"]!r}: clients {st["lobby"]["clients"]}')
    g.iced_index(ready_key, 'the iced game room')
    time.sleep(1)
    g.capture('staging-joiner')


def host_game(g, name, password=None):
    g.wonclick(ID_HOST, 'Host Game')
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['modal'] == 1 and ID_OK in s['ctls'], 'the Create Game dialog', 30)
    g.capture('create-dialog')
    g.wontype(name, 'the game name')
    if password:
        g.wonclickat(*scaled(g, CREATE_PASSWORD_RADIO), 'the Password radio')
        g.wonclickat(*scaled(g, CREATE_PASSWORD_INPUT), 'the password input')
        g.wontype(password, 'the game password')
    g.wonclick(ID_OK, 'Create')
    st = g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['game'] == 1 and s['lobby']['host'] == 1, 'the hosted game', 60)
    g.note(f'LOBBY hosting {st["lobby"]["name"]!r}: clients {st["lobby"]["clients"]}')
    time.sleep(1)
    g.capture('staging-host')


def join_game(g, name, timeout, password=False):
    """Waits for the LAN list to show a game (refreshing every 20 s), selects it and joins."""
    end = time.monotonic() + timeout
    last_refresh = time.monotonic()
    while True:
        g.check_alive()
        st = g.lobby()
        lists = [(k, v) for k, v in enumerate(st['lists']) if v['items'] > 0]
        if lists:
            break
        if time.monotonic() > end:
            raise RuntimeError(f'[{g.label}] no LAN game appeared in {timeout} s; lists {st["lists"]}')
        if time.monotonic() - last_refresh > 20 and st['ctls'].get(ID_REFRESH, {}).get('enabled') == 1:
            last_refresh = time.monotonic()
            g.wonclick(ID_REFRESH, 'Refresh List')
        time.sleep(1)
    index, found = lists[0]
    g.note(f'LOBBY LAN list {index} shows {found["items"]} game(s)')
    g.capture('lan-list')
    g.wonselect(index, 0, 'the first LAN game')
    g.wonclick(ID_JOIN, 'Join Game')
    if password:
        join_password(g)
    st = g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['game'] == 1, 'the joined game', 90)
    if name and st['lobby']['name'] != name:
        raise RuntimeError(f'[{g.label}] joined {st["lobby"]["name"]!r}, not {name!r}')
    g.note(f'LOBBY joined {st["lobby"]["name"]!r}: clients {st["lobby"]["clients"]}')
    time.sleep(1)
    g.capture('staging-joiner')


def wait_lobby_port_free(slot_num, timeout=75):
    """Wait for the slot's TCP ports (33334, 33335, 8888 + offset) to leave TIME_WAIT after an earlier run."""
    import slot as harness_slot
    offset = harness_slot.port_offset(slot_num)
    ports = [33334 + offset, 33335 + offset, 33336 + offset, 8888 + offset]
    end = time.monotonic() + timeout
    announced = False
    while True:
        busy = []
        for port in ports:
            s = socket.socket(socket.AF_INET, socket.SOCK_STREAM)
            try:
                s.bind(('0.0.0.0', port))
            except OSError:
                busy.append(port)
            finally:
                s.close()
        if not busy or time.monotonic() >= end:
            return
        if not announced:
            print(f'waiting for TCP port(s) {busy} to leave TIME_WAIT...', flush=True)
            announced = True
        time.sleep(2)


def run(a):
    out = pathlib.Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    wait_lobby_port_free(getattr(a, 'slot', None))
    tree = fixture_game.data_tree(a)
    pins = fixture_game.stage(a, tree)
    if getattr(a, 'lobby_only', False):
        write_fixture_saves()
    summary = dict(exercise='lan-game', exe=str(a.exe), data=str(tree), config=pins, started=time.strftime('%Y-%m-%d %H:%M:%S'),
                   result='FAIL', game_name=a.game_name)
    ends = []
    try:
        host = End(a, out, 'host')
        ends.append(host)
        time.sleep(3)   # the game log's name is the start second
        joiner = End(a, out, 'joiner')
        ends.append(joiner)
        open_lan_screen(host, visit_internet=getattr(a, 'lobby_only', False))
        capture_lobby_tabs(host)
        open_lan_screen(joiner)
        summary['switches'] = {g.label: fixture_game.switches_taken(g, a) for g in ends}   # the slot's port offset
        iced = iced_on(a)
        staging_iced = staging_iced_on(a)
        launch_key = 'ws_launch' if staging_iced else 'lan_launch'
        ready_key = 'ws_ready' if staging_iced else 'lan_ready'
        summary['iced'] = iced
        summary['won_staging'] = staging_iced
        password = GAME_PASSWORD if getattr(a, 'password_join', False) else None
        summary['password_join'] = bool(password)
        if iced:
            set_lan_name_iced(host, 'lanhost')
            set_lan_name_iced(joiner, 'lanjoiner')
            host_game_iced(host, a.game_name, launch_key=launch_key, password=password)
            if getattr(a, 'lobby_only', False):
                direct_connect_check(joiner, dialogs_iced_on(a))
            join_game_iced(joiner, a.game_name, a.discovery_timeout, ready_key=ready_key, password=bool(password))
        else:
            set_lan_name(host, 'lanhost')
            set_lan_name(joiner, 'lanjoiner')
            host_game(host, a.game_name, password=password)
            if getattr(a, 'lobby_only', False):
                direct_connect_check(joiner, dialogs_iced_on(a))
            join_game(joiner, a.game_name, a.discovery_timeout, password=bool(password))
        st = host.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['clients'] >= 2, 'the joiner in the host\'s game', 60)
        host.note(f'LOBBY the game has {st["lobby"]["clients"]} clients')
        summary['staging'] = dict(host=st['lobby'], joiner=joiner.lobby()['lobby'])
        if iced or staging_iced:
            joiner.iclick(ready_key, 'Ready')
        else:
            joiner.wonclick(ID_START, 'Ready')
        joiner.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['ready'] == 1, 'the joiner ready', 30)
        host.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['allready'] == 1, 'everyone ready', 30)
        host.capture('staging-ready')
        capture_staging_team_chat(host, joiner, staging_iced)
        if getattr(a, 'lobby_only', False):
            capture_file_dialog(host)
            capture_leave_confirm(host, staging_iced)
            if getattr(a, 'launch_holds', False):
                def launch():
                    if iced or staging_iced:
                        host.iclick(launch_key, 'Start Game')
                    else:
                        host.wonclick(ID_START, 'Start Game')
                launch_holds(host, joiner, a, launch, summary)
            summary['result'] = 'PASS'
        else:
            if iced or staging_iced:
                host.iclick(launch_key, 'Start Game')
            else:
                host.wonclick(ID_START, 'Start Game')
            for g in ends:
                # the lobby's snapshot stops with its loop: the game screen (form 30, EELobbyShowGameScreen) is pushed
                # before the lobby hides, then the game's own form once it runs
                g.wait(lambda s: GAME_SCREEN in s['stack'] or s['form'] == GAME, 'the game screen (the lobby leaving)', 180)
                g.note(f'GAME screen; forms {g.state()["stack"]}')
            tel = {}
            for g in ends:
                tel[g.label] = fixture_driver.wait_running(g, timeout=240)
            summary['start'] = tel
            if tel['host']['world_players'] != tel['joiner']['world_players']:
                raise RuntimeError(f'the ends see different player counts: {tel}')
            if tel['host']['world_players'] < 3:   # the two humans and Gaia
                raise RuntimeError(f'only {tel["host"]["world_players"]} world players')
            for g in ends:
                g.capture('game')
            start = time.monotonic()
            samples = []
            last = {g.label: g.state()['telemetry'] for g in ends}
            stalled = {g.label: time.monotonic() for g in ends}
            while time.monotonic() - start < a.play_seconds:
                time.sleep(5)
                row = dict(wall_s=round(time.monotonic() - start, 1))
                for g in ends:
                    g.check_alive()
                    st = g.state()
                    fixture_driver.dismiss(g, st)
                    t = st['telemetry']
                    row[g.label] = dict(pt=t.get('ticks'), ct=t.get('ct'), game_ms=t.get('game_ms'), over=t.get('over'),
                                        multiplayer=t.get('multiplayer'), form=st['form'])
                    if t.get('ticks') != last[g.label].get('ticks'):
                        stalled[g.label] = time.monotonic()
                    elif time.monotonic() - stalled[g.label] > 60:
                        raise RuntimeError(f'[{g.label}] physics stalled for 60 s at PT {t.get("ticks")}')
                    last[g.label] = t
                    if t.get('over'):
                        raise RuntimeError(f'[{g.label}] the game ended at PT {t.get("ticks")}')
                samples.append(row)
                host.note(f'PLAY t+{row["wall_s"]:.0f}s host PT {row["host"]["pt"]} CT {row["host"]["ct"]} joiner PT '
                          f'{row["joiner"]["pt"]} CT {row["joiner"]["ct"]}')
            (out / 'samples.json').write_text(json.dumps(samples, indent=1) + '\n')
            summary['final'] = {g.label: g.state()['telemetry'] for g in ends}
            for g in ends:
                g.capture('play')
            for g in ends:
                if summary['final'][g.label].get('ticks', 0) <= tel[g.label]['ticks']:
                    raise RuntimeError(f'[{g.label}] no physics tick during the play')
                if not summary['final'][g.label].get('multiplayer'):
                    raise RuntimeError(f'[{g.label}] the communications are not a multiplayer session')
            summary['result'] = 'PASS'
    except Exception as e:
        summary['error'] = str(e)
        print(f'FAIL {e}', flush=True)
    finally:
        for g in ends:
            g.stop()
        try:
            summary['game_logs'] = [str(p) for p in (fixture_game.STAGE / 'Logs').glob('game-*.log')]
            fixture_driver.copy_game_logs(fixture_game.STAGE, out)
        except OSError as error:
            summary['game_log_error'] = str(error)
        summary['log'] = sum((g.log_lines for g in ends), [])
        summary['milestones'] = sum((g.rows for g in ends), [])
        summary['gx_errors'] = {g.label: fixture_game.gx_errors(g) for g in ends}
        (out / 'summary.json').write_text(json.dumps(summary, indent=2) + '\n')
    line = f'RESULT {summary["result"]} lan-game'
    if 'final' in summary:
        line += ' PT ' + ' '.join(f'{k}={v.get("ticks")}' for k, v in summary['final'].items())
    if summary.get('error'):
        line += f' error: {summary["error"]}'
    print(f'EVIDENCE {out}', flush=True)
    print(line, flush=True)
    return summary


def main():
    ap = argparse.ArgumentParser(description=__doc__.split('\n')[0], formatter_class=argparse.RawDescriptionHelpFormatter,
                                 epilog=__doc__.split('\n', 2)[2])
    ap.add_argument('--exe', type=pathlib.Path, default=fixture_game.default_exe())
    ap.add_argument('--data', help='the unified open data tree to stage (default: build/open_data/tree)')
    ap.add_argument('--out', help='the evidence directory (default build/lan_game/<time>[-s<K>])')
    ap.add_argument('--slot', type=int, help='the harness slot (default EE_HARNESS_SLOT; tools/harness/slot.py)')
    ap.add_argument('--timeout', type=float, default=1200, help='wall seconds the whole run may take')
    ap.add_argument('--config', action='append', default=[], help='block.key=VALUE in the fresh config.yaml')
    ap.add_argument('--play-seconds', type=float, default=60, help='wall seconds of play after both ends run')
    ap.add_argument('--lobby-only', action='store_true',
                    help='stop with PASS after capturing the LAN/WON lobby and staging screens (for iced_compare --exercise won)')
    ap.add_argument('--password-join', action='store_true',
                    help='host the game with a password; the joiner is asked for it, gives a wrong one first (the '
                         'lobby\'s message box), then the right one (iced_compare --exercise won captures both)')
    ap.add_argument('--launch-holds', action='store_true',
                    help='with --lobby-only: then start the game with both ends\' load held (the loading screens '
                         'captured at the same frame), halt both at a fixed tick and capture the host\'s pause menu '
                         '(iced_compare --exercise won: splash-mp, pause-menu-mp); seeds both ends')
    ap.add_argument('--discovery-timeout', type=float, default=120, help='seconds for the LAN list to show the game')
    ap.add_argument('--game-name', help='the hosted game (default lantest, lantest<K> in slot K: a game of another '
                    'slot fails the name check at the join)')
    ap.add_argument('--pt-rate', type=int, help='pin the PT rate (network.pt_rate.min = max = N)')
    a = ap.parse_args()
    a.time_factor = None
    a.seed = MP_SEED if a.launch_holds else None
    a.extra_env = {'EE_TEST_FAKE_ADAPTER': FAKE_ADAPTER}
    a.no_render = False
    a.render_key_ms = 1000
    a.exe = a.exe.resolve()
    if a.launch_holds and not a.lobby_only:
        ap.error('--launch-holds needs --lobby-only')
    if not a.exe.exists():
        ap.error(f'{a.exe} does not exist: python -I tools/build_game.py --test-profile')
    a.out_kind = 'lan_game'
    fixture_game.use_slot(a)
    if a.game_name is None:
        a.game_name = 'lantest' + ('' if a.slot is None else str(a.slot))
    return 0 if run(a)['result'] == 'PASS' else 1


if __name__ == '__main__':
    sys.exit(main())
