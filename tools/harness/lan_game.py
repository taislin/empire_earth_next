"""TEST ONLY: a LAN game between two instances of the game on this machine, through the WON lobby's own UI.

The host and joiner open Other Multiplayer, create and discover a LAN game, join,
ready up, launch, and confirm that physics advances on both ends. The harness clicks
named iced widgets and checks the lobby model's state through the in-process fixture.

  python -I tools/harness/lan_game.py [--exe EXE] [--data TREE] [--out DIR] [--play-seconds 60] [--timeout 900] [--slot K]

With --chat-smoke, both players observe and resume, then check private messages, emotes, local help and clearing.
With --return-via-summary, the joiner exits through the pause menu and the post-game summary.
Both the summary and the resumed LAN lobby must draw before the run passes.
With --internet-smoke, one client opens both account help panels and selects a Quick Play
skill in the simulated Internet lobby. No request is submitted and no LAN game is started.

Evidence: --out (default build/lan_game/<time>[-s<K>]): host/ and joiner/ (game.log, ui/, the frames), summary.json;
the result names lan-game or internet-smoke. Exit 0 on PASS.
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

LEGACY_GAME_FORM = 30        # the retired lobby return form must stay off the stack
# TEST ONLY (test profile, ctlgame.rs adapter_list): one more adapter after this machine's, the same on both ends
FAKE_ADAPTER = 'Fixture Adapter,10.11.12.13'
# the saved games the host's file dialog lists (the stage's Data/Saved Games: data\Saved Games\*.ees)
FIXTURE_SAVES = ('Fixture Game', 'Fixture Game 2')


def parse_lobby(text):
    """The fixture's lobby lines -> dict(open, lobby={...}, won_subview, won_dialog, direct=[...])"""
    out = dict(open=False, lobby=None, won_subview=None, won_dialog=None, direct=[])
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
            elif p[:1] == ['wonchat'] and len(p) == 11:
                out['chat'] = {p[i]: int(p[i + 1]) for i in range(1, 11, 2)}
            elif p[:1] == ['wonstate'] and len(p) >= 5 and p[1] == 'subview' and p[3] == 'dialog':
                out['won_subview'] = p[2]
                out['won_dialog'] = p[4]
            elif p[:1] == ['wondirect'] and len(p) >= 3:
                out['direct'] = [] if p[1] == '0' else p[2].split('|')
        except (IndexError, ValueError):
            pass
    return out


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
                         if v.split(' ')[0] in ('lobbyopen', 'lobby', 'wonstate', 'wondirect', 'wonchat', 'iced', 'iced_top_form', 'form', 'stack')]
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

    def woninternet(self, mode, what):
        seq = self.command(f'woninternet {mode} 0')
        verdict = self.lobby_verdict(seq)
        if verdict != 'lobby-clicked':
            raise RuntimeError(f'[{self.label}] {what}: the lobby says {verdict!r} for woninternet {mode}')
        self.note(f'LOBBY {what}: woninternet {mode}')

    def iced_widget(self, key, what, timeout=60):
        """Read the active form and widget index from one fixture snapshot."""
        end = time.monotonic() + timeout
        while True:
            self.check_alive()
            st = self.state()
            found = [i for i, w in st['iced'].items() if w['key'] == key]
            if found and st.get('iced_top_form'):
                return st['iced_top_form'], found[0]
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
        form, n = self.iced_widget(key, what, timeout)
        seq = self.command(f'iclick {form} {n}')
        self.iced_verdict(seq, 'iced-clicked', what)
        self.note(f'ICED {what}: {key} clicked')
        time.sleep(0.5)   # the click's message runs at the next frame, its action at the next lobby pass
        return form

    def itype(self, key, text, what):
        """Focuses the iced input `key`, clears it and types `text`."""
        form = self.iclick(key, what)
        for ch in [None, *text]:
            seq = self.command(f'itype {form} {0 if ch is None else ord(ch)}')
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
    """Identify the active model dialog and report missing or unexpected widget sets."""
    st = parse_lobby(raw)
    keys = iced_keys(raw)
    kind = lobby_dialog(raw)
    if kind == 'password' and st.get('won_subview') == 'lan':
        view = 'lan_password_prompt'   # the LAN logic's PasswordDialog (logicshell LanPasswordDialog)
    elif kind is not None:
        view = kind
    elif keys & LOBBY_VIEW_KEYS['lan_password_prompt']:
        view = 'lan_password_prompt'
    elif st['lobby'] is not None and st['lobby']['modal'] == 1:
        view = 'modal'
    else:
        view = 'none'
    want = LOBBY_VIEW_KEYS.get(view)
    if view == 'lan_password_prompt' and kind == 'password':
        want = {'won_password_input', 'won_password_ok', 'won_password_cancel'}
    if view == 'connect_wait' and st['lobby'] is not None:
        want = CONNECT_KEYS[st['lobby']['host'] == 1]
    if want is not None and not want <= keys:
        view += ':iced=' + ','.join(sorted(keys))
    return view


def capture_lobby_tabs(g):
    """From the LAN screen, visit Direct Connect, Options, and Help tabs, capturing each, then return to LAN."""
    g.iclick('lan_tab_direct', 'Direct Connect tab')
    g.iced_widget('lan_dc_add', 'Direct Connect tab shown')
    g.capture('direct-connect')
    capture_direct_connect_dialog(g)

    g.iclick('lan_tab_options', 'Options tab')
    g.iced_widget('lan_opt_user_add', 'Options tab shown')
    g.capture('lobby-options')
    capture_lan_name_port(g)

    g.iclick('lan_tab_help', 'Help tab')
    g.iced_widget('lan_help_home', 'Help tab shown')
    fixture_game.wait_iced_synced(g, 'Help tab drawn')
    g.capture('lobby-help')

    g.iclick('lan_tab_lan', 'the LAN tab')
    g.iced_widget('lan_host', 'the LAN tab restored', 30)


DIRECT_NAME, DIRECT_ADDRESS = 'loopback', '127.0.0.1'


def open_direct_connect_dialog(g):
    g.iclick('lan_dc_add', 'Add (Direct Connect)')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'direct_connect', 'the Direct Connect dialog', 30)


def capture_direct_connect_dialog(g):
    """On the Direct Connect tab: Add (the lobby's DirectConnectDialog), captured with its identity, cancelled."""
    open_direct_connect_dialog(g)
    time.sleep(1)
    g.capture('dialog-direct-connect', view=lobby_view)
    close_lobby_dialog(g, 'direct_connect', 'won_dc_cancel')


def direct_connect_check(g):
    """Add the loopback address through the model prompt, verify the Direct Connect tab and return to LAN."""
    g.iclick('lan_tab_direct', 'Direct Connect tab')
    open_direct_connect_dialog(g)
    g.itype('won_dc_name', DIRECT_NAME, 'the Direct Connect name')
    g.itype('won_dc_address', DIRECT_ADDRESS, 'the Direct Connect address')
    g.iclick('won_dc_add', 'Add (the Direct Connect dialog)')
    st = g.wait_lobby(lambda s: s.get('won_dialog') == 'none' and DIRECT_NAME in s.get('direct', []),
                      'the loopback game in the Direct Connect list', 60)
    g.note(f'LOBBY Direct Connect list: {st.get("direct")}')
    g.direct_connect = st.get('direct')
    g.iclick('lan_tab_lan', 'the LAN tab')
    g.iced_widget('lan_host', 'the LAN tab restored', 30)


def close_lobby_dialog(g, kind, cancel_key):
    g.iclick(cancel_key, f'Cancel ({kind})')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'none' and s['lobby'] is not None and s['lobby']['modal'] == 0,
                 f'the {kind} dialog closed', 30)


def capture_lan_name_port(g):
    """Open, capture and cancel the name, port and adapter dialogs on the Options tab."""
    g.iclick('lan_opt_user_add', 'Add (LAN name)')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'lan_name', 'the LAN name dialog', 30)
    time.sleep(1)
    g.capture('dialog-lan-name', view=lobby_view)
    close_lobby_dialog(g, 'lan_name', 'won_lan_name_cancel')
    g.iclick('lan_opt_change_port', 'Change (LAN port)')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'lan_port', 'the LAN port dialog', 30)
    time.sleep(1)
    g.capture('dialog-lan-port', view=lobby_view)
    close_lobby_dialog(g, 'lan_port', 'won_lan_port_cancel')
    # Choose Network Adapter...: the lobby's adapter dialog (the test profile's fake adapter after this machine's)
    g.iclick('lan_opt_adapter', 'Choose Network Adapter')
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
    # A model question over the file picker owns the clicks until it is answered. Cancel must
    # uncover the same picker and leave the staged saves intact.
    g.iclick('won_file_row_0', 'select the first saved game')
    g.iclick('won_file_delete', 'ask to delete the saved game')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'yes_no', 'the delete question', 30)
    g.iclick('won_confirm_cancel', 'keep the saved game')
    g.wait_lobby(lambda s: s.get('won_dialog') == 'lobby_file', 'the file picker restored', 30)
    g.iced_widget('won_file_row_1', 'both saved games still listed')
    folder = fixture_game.STAGE / 'Data' / 'Saved Games'
    if not all((folder / f'{name}.ees').is_file() for name in FIXTURE_SAVES):
        raise RuntimeError('cancelling delete removed a staged saved game')
    close_lobby_dialog(g, 'lobby_file', 'won_file_cancel')


def write_fixture_saves():
    """The saved games the file dialog lists (empty files: only their names are read until one is loaded)."""
    folder = fixture_game.STAGE / 'Data' / 'Saved Games'
    folder.mkdir(parents=True, exist_ok=True)
    for name in FIXTURE_SAVES:
        (folder / f'{name}.ees').write_bytes(b'')


def check_staging_tabs(g, game_name, host):
    """Options and the Game tab must keep the joined match, role and both participants."""
    def same_game(st):
        lobby = st['lobby']
        return (lobby is not None and lobby['game'] == 1 and lobby['host'] == int(host)
                and lobby['clients'] >= 2 and lobby['name'] == game_name)

    g.iclick('ws_options', 'Options from the game room')
    g.iced_widget('lan_opt_user_add', 'Options shown over the joined game')
    g.wait_lobby(same_game, 'both players remain in the game while browsing Options', 30)
    g.iclick('lan_tab_game', 'return to the active Game tab')
    g.iced_widget('ws_launch' if host else 'ws_ready', 'the same game room restored')
    g.wait_lobby(same_game, 'both players remain in the game after returning', 30)


def check_staging_observers(host, joiner):
    """Each player can leave and rejoin the playing seats without leaving the room."""
    def seats_match(g, observing=None):
        keys = {w['key'] for w in g.state()['iced'].values()}
        return all((f'ws_slot_team_{seat}' in keys) == (seat != observing) for seat in (0, 1))

    for client, seat in ((joiner, 1), (host, 0)):
        for g in (host, joiner):
            g.wait_lobby(lambda _: seats_match(g), 'both playing seats', 15)
        client.iclick(f'ws_slot_observe_{seat}', 'watch the game')
        for g in (host, joiner):
            g.wait_lobby(lambda _: seats_match(g, seat), f'observing seat {seat}', 15)
        client.iclick(f'ws_slot_observe_{seat}', 'resume playing')
        for g in (host, joiner):
            g.wait_lobby(lambda _: seats_match(g), 'both playing seats restored', 15)
        client.note(f'OBSERVE PASS both ends updated for seat {seat}')


def capture_staging_team_chat(host, joiner):
    for g in (host, joiner):
        g.iclick('ws_tab_team_chat', 'Team Chat tab')
    time.sleep(1)
    host.capture('staging-team-chat')
    joiner.capture('staging-team-chat')


def check_staging_chat(host, joiner):
    """Both clients connected through LAN. Count the received lines on each end independently."""
    def send(g, text, team=False):
        key = 'ws_team_chat' if team else 'ws_chat'
        g.itype(key + '_input', text, 'staging chat command')
        g.iclick(key + '_send', 'send staging chat input')

    def expect(g, incoming=0, outgoing=0, notices=0, emotes=0):
        expected = dict(total=incoming + outgoing + notices + emotes, incoming=incoming,
                        outgoing=outgoing, notices=notices, emotes=emotes)
        g.wait_lobby(lambda s: s.get('chat') == expected, f'chat counts {expected}', 30)

    for g in (host, joiner):
        expect(g)
    send(host, '/w lanjoiner hello')
    expect(host, outgoing=1)
    expect(joiner, incoming=1)
    # A private command in Team Chat must never become a team line.
    send(joiner, '/r hi', team=True)
    for g in (host, joiner):
        expect(g, incoming=1, outgoing=1)
    send(host, '/me waves')
    for g in (host, joiner):
        expect(g, incoming=1, outgoing=1, emotes=1)
    send(joiner, '/help')
    joiner.wait_lobby(lambda s: s.get('chat', {}).get('notices', 0) >= 6, 'local chat help lines', 30)
    send(joiner, '/clr')
    expect(joiner)
    expect(host, incoming=1, outgoing=1, emotes=1)
    send(host, '/clear')
    expect(host)
    host.note('STAGING CHAT PASS whisper, reply, emote, local help and clear')


def capture_leave_confirm(g):
    g.iclick('ws_leave', 'Leave')
    g.wait_lobby(lambda s: lobby_dialog(g.raw()) == 'yes_no', 'the dissolve question', 60)
    g.iced_widget('won_confirm_cancel', 'the iced question')
    time.sleep(1)
    g.capture('dialog-confirm', view=lobby_view)
    g.iclick('won_confirm_cancel', 'No (stay)')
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
    """The held loading screen needs the main bar and a complete row for each named peer."""
    st = fixture_driver.parse_state(raw)
    sp = splash_line(raw)
    if st.get('form') != SPLASH or sp is None:
        return f'form {st.get("form")}'
    if (sp['load'] == (100, 100) and sp['players'] == 2
            and sp['rows'] == [('lanhost', 100, 100), ('lanjoiner', 100, 100)]
            and 'load_progress' in iced_keys(raw)):
        return 'splash_multiplayer'
    return f'splash load {sp["load"]} rows {sp["rows"]} iced {sorted(iced_keys(raw))}'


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
        g.wait(lambda s, g=g: splash_view(g.raw()) == 'splash_multiplayer', 'both players loaded', 60)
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
    fixture_game.press(host, {}, fixture_game.GAME, 'hud_options', (PAUSE,), 'the pause menu')
    # the halted multiplayer game presents few frames: an iced menu takes some seconds to reach one. With the iced
    # pause menu on, wait for its widgets (its frame drawn: up to 60 s on a loaded machine); then the same wait in
    # both runs
    host.iced_widget('return_to_game', 'the iced pause menu drawn', timeout=60)
    time.sleep(5)
    fixture_driver.pointer(host, PAUSE, *fixture_driver.PARK)   # off the menu, at one place in both runs
    # Wait for frames drawn after the pointer moved in the halted game.
    wait_iced_drawn(host, 'PauseMenu', 'the iced pause menu drawn after the pointer moved')
    host.capture('pause-menu-mp', view=pause_view)
    fixture_game.press(host, {}, PAUSE, 'return_to_game', (GAME,), 'the pause menu closed')


def return_via_summary(g):
    """Require the rendered summary, then click Exit and check the lobby resumes."""
    fg = fixture_game
    fg.press(g, None, GAME, 'hud_options', (PAUSE,), 'pause menu to leave the LAN match')
    fg.press(g, None, PAUSE, 'exit_game', (fg.MESSAGE_BOX,), 'confirm exit')
    st = fg.press(g, None, fg.MESSAGE_BOX, 'ok', (fg.POST_GAME,), 'LAN post-game summary', 120)
    if GAME in st['stack'] or LEGACY_GAME_FORM in st['stack']:
        raise RuntimeError(f'[{g.label}] unexpected game form under the summary: {st["stack"]}')
    wait_iced_drawn(g, 'PostGame', 'the post-game summary drawn')
    g.iced_widget('exit', 'the summary Exit button')
    if g.capture('lan-summary') is None:
        raise RuntimeError(f'[{g.label}] missing post-game summary frame')
    seq = fg.click_widget(g, None, fg.POST_GAME, 'exit', 'return to LAN lobby')
    g.wait(lambda s: s['command'] >= seq and fg.POST_GAME not in s['stack'] and GAME not in s['stack'],
           'summary and game form closed', 120)
    g.wait_lobby(lambda s: s['open'] and s['lobby'] is not None and s['lobby']['shown'] == 1 and
                 s['won_subview'] == 'lan' and s['lobby']['game'] == 0, 'LAN lobby resumed', 120)
    wait_iced_drawn(g, 'LanLobby', 'the resumed LAN lobby drawn')
    g.iced_widget('lan_tab_lan', 'the LAN tab after the game')
    if g.capture('lan-return') is None:
        raise RuntimeError(f'[{g.label}] missing resumed lobby frame')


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


def open_lobby(g):
    """Open the lobby from the main menu."""
    g.wait(lambda s: s['form'] == MAIN, 'the main menu', 180)
    g.note('MAIN MENU reached')
    seq = fixture_game.click_widget(g, None, MAIN, 'multiplayer', 'the MultiPlayer click')
    g.wait(lambda s: s['command'] >= seq, 'the MultiPlayer click', 30)
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['shown'] == 1, 'the lobby shown', 120)
    g.note('LOBBY shown')
    time.sleep(2)
    g.capture('lobby-open')


def open_lan_screen(g, visit_internet=False):
    """Main menu -> MultiPlayer -> the lobby -> Other Multiplayer (the LAN screen)."""
    open_lobby(g)
    if visit_internet:
        capture_internet_screens(g)
    g.iclick('won_tab_lan', 'Other Multiplayer', 90)
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['lan'] == 1, 'the LAN screen', 60)
    g.iced_widget('lan_host', 'LAN browser')
    fixture_game.wait_iced_synced(g, 'LAN browser drawn')
    g.capture('lan-screen')


def set_lan_name(g, name):
    """The LAN name in the iced browser's name field (the lobby's name is saved as it changes)."""
    g.itype('lan_player_name', name, 'the LAN name')
    g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['lan'] == 1, 'the LAN screen', 30)
    g.note(f'LOBBY LAN name set to {name!r}')


GAME_PASSWORD, WRONG_PASSWORD = 'pw1', 'bad'


def host_game(g, name, password=None):
    g.iclick('lan_host', 'Host Game')
    # the capture waits for frames that drew the dialog (a capture taken at once can show the LAN screen without it):
    # its name box probed (a frame laid it out), then frames drawn after that one (the dialog is the LAN screen's)
    g.iced_widget('lan_create_name', 'the Create Game dialog')
    wait_iced_drawn(g, 'LanLobby', 'the Create Game dialog drawn')
    g.capture('create-dialog')
    g.itype('lan_create_name', name, 'the game name')
    if password:
        g.itype('lan_create_password', password, 'the game password')
    g.iclick('lan_create_confirm', 'Create Game')
    st = g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['game'] == 1 and s['lobby']['host'] == 1, 'the hosted game', 60)
    g.note(f'LOBBY hosting {st["lobby"]["name"]!r}: clients {st["lobby"]["clients"]}')
    g.iced_widget('ws_launch', 'the iced game room')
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
    g.iced_widget('lan_join_password', f'the password prompt ({what})', timeout=30)


def join_password(g):
    """The protected game's join through the iced LAN screen: its password prompt captured, a wrong password (the
    lobby's message box, drawn by iced, captured and closed: the join ends), then the right one."""
    iced_join_prompt(g, 'the join')
    time.sleep(1)
    g.capture('lan-password', view=lobby_view)
    g.itype('lan_join_password', WRONG_PASSWORD, 'a wrong password')
    g.iclick('lan_join_confirm', 'OK (wrong password)')
    g.wait_lobby(lambda s: lobby_dialog(g.raw()) == 'message_box', 'the wrong password message', 90)
    g.iced_widget('won_error_back', 'the iced message box')
    time.sleep(1)
    g.capture('dialog-error', view=lobby_view)
    g.iclick('won_error_back', 'OK (the message)')
    g.wait_lobby(lambda s: lobby_dialog(g.raw()) is None and s['lobby'] is not None and s['lobby']['game'] == 0,
                 'the join ended', 60)
    iced_join_prompt(g, 'the join again')
    g.itype('lan_join_password', GAME_PASSWORD, 'the password')
    g.iclick('lan_join_confirm', 'OK (the password)')


def check_browser_filters(g, name):
    """Sort, hide the selected game, then bring it back with a matching name filter."""
    select_joinable_game(g, 'browser sorting')
    g.iclick('won_game_info', 'request game details')
    g.iced_widget('won_game_details', 'game detail response from the host', timeout=30)
    g.capture('lan-game-details')
    g.iclick('won_game_info', 'hide game details')
    g.wait_lobby(lambda _: not any(w['key'] == 'won_game_details' for w in g.state()['iced'].values()),
                 'the expanded game row closed', 10)
    g.iclick('won_sort_name', 'sort by game name')
    if iced_lan(g.raw()) != (1, 1):
        raise RuntimeError('Sorting lost the selected game')
    missing = 'nomatch' if 'nomatch' not in name.lower() else name + 'x'
    g.itype('won_filter_name', missing, 'filter out this game')
    g.wait_lobby(lambda _: iced_lan(g.raw()) == (0, 0) and
                 not any(w['key'] == 'lan_game_row_0' for w in g.state()['iced'].values()),
                 'the filtered game hidden and deselected', 10)
    g.capture('lan-filter-hidden')
    g.itype('won_filter_name', name[:4], 'match part of the hosted game name')
    g.iced_widget('lan_game_row_0', 'game matching the name filter')
    if iced_lan(g.raw()) != (0, 0):
        raise RuntimeError('Showing the filtered game restored a stale selection')
    g.capture('lan-filter-visible')
    g.itype('won_filter_name', '', 'clear the game name filter')


def join_game(g, name, timeout, password=False, browser_filters=False):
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
    if browser_filters:
        check_browser_filters(g, name)
    if password:
        join_password(g)
    else:
        select_joinable_game(g, 'the join')
        g.iclick('lan_join', 'Join Game')
    st = g.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['game'] == 1, 'the joined game', 90)
    if name and st['lobby']['name'] != name:
        raise RuntimeError(f'[{g.label}] joined {st["lobby"]["name"]!r}, not {name!r}')
    g.note(f'LOBBY joined {st["lobby"]["name"]!r}: clients {st["lobby"]["clients"]}')
    g.iced_widget('ws_ready', 'the iced game room')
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


def internet_smoke(g):
    """Exercise the Internet views locally. Never submit account help or start matchmaking."""
    open_lobby(g)
    g.woninternet(1, 'simulate login initialization')
    # The failed-init page shares the help keys but has different widget indices.
    g.iced_widget('won_login_username', 'initialized login panel')
    previous = None
    for field in ('username', 'password'):
        g.iclick('won_login_lost_' + field, 'lost ' + field)
        g.iced_widget('won_account_help_input', 'account help input')
        g.iced_widget('won_account_help_submit', 'account help button')
        fixture_game.wait_iced_synced(g, 'account help drawn')
        pixels = g.capture('internet-lost-' + field)
        if pixels is None or pixels == previous:
            raise RuntimeError(f'missing or unchanged account help frame for {field}')
        previous = pixels
        g.iclick('won_login_overview', 'restore announcements')
        g.wait(lambda s: not any(w['key'] == 'won_account_help_input' for w in s['iced'].values()),
               'account help closed', 30)
        g.iced_widget('won_login_username', 'login restored')
    g.iclick('won_login_help', 'local login help')
    g.iced_widget('won_login_help_body', 'login help page')
    fixture_game.wait_iced_synced(g, 'login help drawn')
    help_frame = g.capture('internet-login-help')
    if help_frame is None or help_frame == previous:
        raise RuntimeError('missing or unchanged local help page')
    g.iclick('won_login_create', 'Create Account panel')
    g.iced_widget('won_create_submit', 'account form drawn')
    g.iclick('won_login_overview', 'restore announcements')
    g.wait(lambda s: not any(w['key'] == 'won_create_submit' for w in s['iced'].values()),
           'creation panel closed', 30)
    g.woninternet(5, 'simulate Internet Lobby')
    g.iclick('won_tab_quick_play', 'Quick Play tab')
    g.iced_widget('won_quick_play_now', 'Play Now button')
    fixture_game.wait_iced_synced(g, 'default Quick Play skill drawn')
    novice = g.capture('internet-quick-play-novice')
    g.iclick('won_quick_expert', 'Expert skill')
    fixture_game.wait_iced_synced(g, 'Quick Play drawn')
    expert = g.capture('internet-quick-play-expert')
    if novice is None or expert is None or expert == novice:
        raise RuntimeError('Quick Play did not draw distinct skill selections')
    previous = expert
    for tab in ('news', 'help'):
        g.iclick('won_tab_' + tab, f'Internet {tab} tab')
        g.iced_widget('won_browser_find_input', f'{tab} search')
        g.iclick('won_browser_refresh', f'{tab} refresh')
        fixture_game.wait_iced_synced(g, f'{tab} document drawn')
        pixels = g.capture('internet-' + tab)
        if pixels is None or pixels == previous:
            raise RuntimeError(f'missing or unchanged document for {tab}')
        previous = pixels
    g.iclick('won_tab_internet', 'return to Lobby')
    g.iced_widget('won_chat_input', 'lobby chat restored')


def exercise(a):
    out = pathlib.Path(a.out).resolve()
    out.mkdir(parents=True, exist_ok=True)
    smoke = getattr(a, 'internet_smoke', False)
    if not smoke:
        wait_lobby_port_free(getattr(a, 'slot', None))
    tree = fixture_game.data_tree(a)
    pins = fixture_game.stage(a, tree)
    if getattr(a, 'lobby_only', False):
        write_fixture_saves()
    summary = dict(exercise='internet-smoke' if smoke else 'lan-game', exe=str(a.exe), data=str(tree),
                   config=pins, started=time.strftime('%Y-%m-%d %H:%M:%S'),
                   result='FAIL', game_name=a.game_name)
    ends = []
    try:
        host = End(a, out, 'host')
        ends.append(host)
        if smoke:
            internet_smoke(host)
            summary['result'] = 'PASS'
            return summary
        time.sleep(3)   # the game log's name is the start second
        joiner = End(a, out, 'joiner')
        ends.append(joiner)
        open_lan_screen(host, visit_internet=getattr(a, 'lobby_only', False))
        capture_lobby_tabs(host)
        open_lan_screen(joiner)
        summary['switches'] = {g.label: fixture_game.switches_taken(g, a) for g in ends}   # the slot's port offset
        summary['iced'] = True
        summary['won_staging'] = True
        password = GAME_PASSWORD if getattr(a, 'password_join', False) else None
        summary['password_join'] = bool(password)
        set_lan_name(host, 'lanhost')
        set_lan_name(joiner, 'lanjoiner')
        host_game(host, a.game_name, password=password)
        if getattr(a, 'lobby_only', False):
            direct_connect_check(joiner)
        summary['browser_filters'] = getattr(a, 'browser_filters', False)
        join_game(joiner, a.game_name, a.discovery_timeout, password=bool(password),
                  browser_filters=summary['browser_filters'])
        st = host.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['clients'] >= 2, 'the joiner in the host\'s game', 60)
        host.note(f'LOBBY the game has {st["lobby"]["clients"]} clients')
        summary['staging'] = dict(host=st['lobby'], joiner=joiner.lobby()['lobby'])
        for g in (host, joiner):
            check_staging_tabs(g, st['lobby']['name'], g is host)
        summary['staging_tabs'] = True
        if getattr(a, 'chat_smoke', False):
            check_staging_observers(host, joiner)
            summary['observe_smoke'] = True
        joiner.iclick('ws_ready', 'Ready')
        joiner.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['ready'] == 1, 'the joiner ready', 30)
        host.wait_lobby(lambda s: s['lobby'] is not None and s['lobby']['allready'] == 1, 'everyone ready', 30)
        host.capture('staging-ready')
        capture_staging_team_chat(host, joiner)
        if getattr(a, 'chat_smoke', False):
            check_staging_chat(host, joiner)
            summary['chat_smoke'] = True
        if getattr(a, 'lobby_only', False):
            capture_file_dialog(host)
            capture_leave_confirm(host)
            if getattr(a, 'launch_holds', False):
                launch_holds(host, joiner, a, lambda: host.iclick('ws_launch', 'Start Game'), summary)
            summary['result'] = 'PASS'
        else:
            host.iclick('ws_launch', 'Start Game')
            for g in ends:
                # The lobby loop stops updating its snapshot when the game takes over.
                st = g.wait(lambda s: s['form'] in (SPLASH, GAME), 'loading or running the LAN game', 180)
                if LEGACY_GAME_FORM in st['stack']:
                    raise RuntimeError(f'[{g.label}] obsolete lobby return form during launch: {st["stack"]}')
                g.note(f'GAME launch; forms {st["stack"]}')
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
            if getattr(a, 'return_via_summary', False):
                return_via_summary(joiner)
                summary['return_via_summary'] = True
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
    return summary


def run(a):
    summary = exercise(a)
    line = f'RESULT {summary["result"]} {summary["exercise"]}'
    if 'final' in summary:
        line += ' PT ' + ' '.join(f'{k}={v.get("ticks")}' for k, v in summary['final'].items())
    if summary.get('error'):
        line += f' error: {summary["error"]}'
    print(f'EVIDENCE {pathlib.Path(a.out).resolve()}', flush=True)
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
    ap.add_argument('--chat-smoke', action='store_true',
                    help='verify LAN observer toggles, staging commands and private delivery through the iced controls')
    ap.add_argument('--internet-smoke', action='store_true',
                    help='one offline client opens both account help panels and Quick Play without submitting')
    ap.add_argument('--lobby-only', action='store_true',
                    help='stop with PASS after capturing the LAN/WON lobby and staging screens (for iced_compare --exercise won)')
    ap.add_argument('--browser-filters', action='store_true',
                    help='query the host details, sort a selected game, hide it with a filter, then restore the row and join')
    ap.add_argument('--password-join', action='store_true',
                    help='host the game with a password; the joiner is asked for it, gives a wrong one first (the '
                         'lobby\'s message box), then the right one (iced_compare --exercise won captures both)')
    ap.add_argument('--launch-holds', action='store_true',
                    help='with --lobby-only: then start the game with both ends\' load held (the loading screens '
                         'captured at the same frame), halt both at a fixed tick and capture the host\'s pause menu '
                         '(iced_compare --exercise won: splash-mp, pause-menu-mp); seeds both ends')
    ap.add_argument('--return-via-summary', action='store_true',
                    help='after play the joiner exits via the summary and verifies that the LAN lobby resumes')
    ap.add_argument('--discovery-timeout', type=float, default=120, help='seconds for the LAN list to show the game')
    ap.add_argument('--game-name', help='the hosted game (default lantest, lantest<K> in slot K: a game of another '
                    'slot fails the name check at the join)')
    ap.add_argument('--pt-rate', type=int, help='pin the PT rate (network.pt_rate.min = max = N)')
    a = ap.parse_args()
    if a.internet_smoke and (a.chat_smoke or a.browser_filters or a.password_join or a.launch_holds or a.lobby_only):
        ap.error('--internet-smoke runs separately from the LAN exercises')
    a.time_factor = None
    a.seed = MP_SEED if a.launch_holds else None
    a.extra_env = {'EE_TEST_FAKE_ADAPTER': FAKE_ADAPTER}
    a.no_render = False
    a.render_key_ms = 1000
    a.exe = a.exe.resolve()
    if a.return_via_summary and (a.lobby_only or a.internet_smoke):
        ap.error('--return-via-summary requires a played LAN match')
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
