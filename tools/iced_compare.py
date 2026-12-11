"""Side by side: the toolkit's screens against their iced versions (docs/progress/iced-migration-plan.md, "Playbook").

  python -I tools/iced_compare.py --switch ui_iced.main_menu [--switch ...] [--exercise tour] [--data TREE]
  python -I tools/iced_compare.py --a EVIDENCE_DIR --b EVIDENCE_DIR        # two runs already made

Runs the fixture driver's exercise twice through a harness slot (tools/harness/slot.py): A with the switches off
(the toolkit draws), B with them on (iced draws), extra fixture_game.py options after `--`. Then, for every
milestone capture (`<name>.bmp`) the two runs share, writes `<name>.png` into the output folder: A | B | the
difference (black where equal, brighter where they differ), and `report.md` / `report.json`: each milestone's
share of differing pixels (any channel off by more than --tolerance), its limit (--max-diff or per-milestone
override with a reason), gameplay state match (PT and selection), PASS/FAIL verdict, and the box around differing
pixels.

With --text-mask it also runs both sides with EE_TEST_BLANK_GLYPHS=1 (every glyph empty, the layout unchanged):
the pixels where a capture differs from its blank one are text, and the report splits each milestone's difference
into the part inside that text mask and the part outside it (non-text), plus the blank captures' own difference.

Exits non-zero when any milestone exceeds its allowed threshold or any gameplay milestone has mismatched state
(PT or selection) between A and B. Pure Python: no image library.
"""

import argparse
import json
import math
import os
import pathlib
import re
import shutil
import struct
import subprocess
import sys
import time
import zlib

ROOT = pathlib.Path(__file__).resolve().parent.parent
if str(ROOT / 'tools') not in sys.path:
    sys.path.insert(0, str(ROOT / 'tools'))   # iced_compare_reference (python -I leaves the script's folder out)
GAME_FORM = 11
EDITOR_FORM = 4294967295

# Expected toolkit/iced top form ID for each tour milestone.
EXPECTED_TOUR_FORM = {
    'main-menu': 12,
    'settings-video': 5,
    'settings-audio': 5,
    'settings-interface': 5,
    'settings-closed': 12,
    'single-player': 6,
    'random-map-setup': 26,
    'gameplay': 11,
}

# Expected editor tab (0=Map, 1=Elevation, 2=Terrain, 3=Units, 4=Triggers, 5=Players, 6=Instructions),
# trigger sub-screen (0=Triggers, 1=Conditions, 2=Effects, 3=Objects, 4=Areas),
# players sub-page (0=Page1, 1=Page2, 2=AI, 3=Tech, 4=Options), and ui_hidden (0/1) for each editor milestone.
EXPECTED_EDITOR_STATE = {
    'editor': dict(editor_tab=0),
    'editor-map-tab': dict(editor_tab=0),
    'editor-elevation-tab': dict(editor_tab=1),
    'editor-terrain-tab': dict(editor_tab=2),
    'editor-units-tab': dict(editor_tab=3),
    'editor-triggers-tab': dict(editor_tab=4, editor_trigger_sub=0),
    'editor-triggers-conditions': dict(editor_tab=4, editor_trigger_sub=1),
    'editor-triggers-effects': dict(editor_tab=4, editor_trigger_sub=2),
    'editor-triggers-objects': dict(editor_tab=4, editor_trigger_sub=3),
    'editor-triggers-areas': dict(editor_tab=4, editor_trigger_sub=4),
    'editor-hidden-ui': dict(editor_tab=4, editor_ui_hidden=1),
    'editor-players-tab': dict(editor_tab=5, editor_players_page=0),
    'editor-players-epoch-list': dict(editor_tab=5, editor_players_page=0),
    'editor-players-page2': dict(editor_tab=5, editor_players_page=1),
    'editor-players-ai': dict(editor_tab=5, editor_players_page=2),
    'editor-players-ai-edited': dict(editor_tab=5, editor_players_page=2),
    'editor-tech-tab': dict(editor_tab=5, editor_players_page=3),
    'editor-players-options': dict(editor_tab=5, editor_players_page=4),
    'editor-players-options-edited': dict(editor_tab=5, editor_players_page=4),
    'editor-instructions-tab': dict(editor_tab=6),
}

# The view each milestone of a forced or opened state must show on both runs (the milestone row's `view`, which the
# drivers derive from the toolkit's own state and, when iced draws, from the iced widgets that view draws:
# fixture_game.py modal_dialog_view / combo_open_view, lan_game.py lobby_view). A missing or other view is a state
# mismatch: the right view was not shown.
EXPECTED_VIEWS = {
    'confirm-dialog': 'modal_dialog:question',
    'modal-message': 'modal_dialog:message',
    'modal-yes-no-cancel': 'modal_dialog:yes_no_cancel',
    'modal-password': 'modal_dialog:password',
    'modal-cancel': 'modal_dialog:cancel',
    'random-map-combo-open': 'combo_open',
    'editor-players-epoch-list': 'combo_open',
    'chat-input-observer': 'chat_input:observer',
    'joiner-lan-password': 'lan_password_prompt',
    'joiner-dialog-error': 'message_box',
    'host-dialog-confirm': 'yes_no',
    'host-dialog-lan-name': 'lan_name',
    'host-dialog-lan-port': 'lan_port',
    'host-dialog-adapter': 'choose_adapter',
    'host-dialog-file': 'lobby_file',
    'host-dialog-direct-connect': 'direct_connect',
    'host-connect-wait': 'connect_wait',
    'joiner-connect-wait': 'connect_wait',
    # the launched LAN game (lan_game.py --launch-holds): both ends' load held at the same frame, then both halted at
    # one tick with the host's pause menu open
    'host-splash-mp': 'splash_multiplayer',
    'joiner-splash-mp': 'splash_multiplayer',
    'host-pause-menu-mp': 'pause_menu_multiplayer',
}

# Expected WON Internet sub-view and active modal dialog kind for each WON Internet milestone.
EXPECTED_WON_INTERNET_STATE = {
    'host-internet-login': dict(won_subview='login', won_dialog='none'),
    'host-internet-create-account': dict(won_subview='create_account', won_dialog='none'),
    'host-internet-tou': dict(won_dialog='tou'),
    'host-internet-credits': dict(won_dialog='credits'),
    'host-internet-lobby': dict(won_subview='internet_lobby', won_dialog='none'),
    'host-dialog-add-friend': dict(won_subview='internet_lobby', won_dialog='add_friend'),
    # the LAN gate's lobby dialogs (lan_game.py --password-join): the lobby's own state line on both runs
    'joiner-lan-password': dict(won_subview='lan'),
    'joiner-dialog-error': dict(won_subview='lan', won_dialog='message_box'),
    'host-dialog-confirm': dict(won_dialog='yes_no'),
    'host-dialog-lan-name': dict(won_subview='lan', won_dialog='lan_name'),
    'host-dialog-lan-port': dict(won_subview='lan', won_dialog='lan_port'),
    'host-dialog-adapter': dict(won_subview='lan', won_dialog='choose_adapter'),
    'host-dialog-file': dict(won_dialog='lobby_file'),
    'host-dialog-direct-connect': dict(won_subview='lan', won_dialog='direct_connect'),
    'host-connect-wait': dict(won_dialog='connect_wait'),
    'joiner-connect-wait': dict(won_dialog='connect_wait'),
}

# Groups of milestones representing distinct screens/tabs/sub-tabs that MUST NOT be pixel-identical
# to each other on either A (toolkit) or B (iced).
DISTINCT_MILESTONE_GROUPS = (
    (
        'editor',
        'editor-map-tab',
        'editor-elevation-tab',
        'editor-terrain-tab',
        'editor-units-tab',
        'editor-triggers-tab',
        'editor-players-tab',
        'editor-instructions-tab',
        'editor-hidden-ui',
    ),
    (
        'editor-players-tab',
        'editor-players-page2',
        'editor-players-ai',
        'editor-tech-tab',
        'editor-players-options',
    ),
    (
        'editor-triggers-tab',
        'editor-triggers-conditions',
        'editor-triggers-effects',
        'editor-triggers-objects',
        'editor-triggers-areas',
    ),
    ('settings-video', 'settings-audio', 'settings-interface'),
    ('post-game', 'post-game-timeline', 'post-game-military', 'post-game-economy',
     'post-game-epoch', 'post-game-society', 'post-game-misc'),
    ('scenario-intro', 'scenario-intro-hints', 'scenario-intro-history', 'scenario-intro-map'),
    ('civ-builder', 'civ-name', 'civ-save', 'civ-load'),
    (
        'host-lobby-open',
        'host-internet-login',
        'host-internet-create-account',
        'host-internet-tou',
        'host-internet-credits',
        'host-internet-lobby',
        'host-dialog-add-friend',
    ),
    ('confirm-dialog', 'modal-message', 'modal-yes-no-cancel', 'modal-password', 'modal-cancel'),
    ('random-map-setup', 'random-map-combo-open'),
    ('chat-input', 'chat-input-observer'),
    ('joiner-lan-list', 'joiner-lan-password', 'joiner-dialog-error'),
    ('host-staging-ready', 'host-staging-team-chat', 'host-dialog-confirm'),
    ('host-lobby-options', 'host-dialog-lan-name', 'host-dialog-lan-port', 'host-dialog-adapter'),
    ('host-staging-team-chat', 'host-dialog-file', 'host-dialog-confirm', 'host-connect-wait'),
    ('host-direct-connect', 'host-dialog-direct-connect'),
)

# Trigger sub-tab milestones whose right-hand detail workbench (x=328..1016, y=454..602 at 1024x768)
# must differ from the empty triggers tab and from each other on both A and B.
TRIGGER_WORKBENCH_MILESTONES = (
    'editor-triggers-conditions',
    'editor-triggers-effects',
    'editor-triggers-objects',
    'editor-triggers-areas',
)

# Per-region diff limits against A for the key regions each milestone is about:
# {milestone: ((region_label, (x0_frac, y0_frac, x1_frac, y1_frac), max_region_diff_pct), ...)}
#
# Measured on Windows (1024 x 768, tolerance 8; docs/progress/iced-region-calibration.json, the script's output,
# commit 4d94d5699): each limit is the right view's A/B diff + 0.5, rounded up to 0.5; each wrong view must exceed
# the limit of at least one region of its milestone (the conditions / effects detail panes are alike: the workbench
# tells them apart).
#   milestone                   | region        | right A/B | wrong views (iced capture of the peer vs A)            | limit
#   editor                      | tab body      |   4.43%  | 36.88 terrain-tab, 89.72 players-tab, 23.75 tab        | 5.0%
#   editor-map-tab              | tab body      |   4.43%  | 41.36 terrain-tab, 89.72 players-tab, 23.75 tab        | 5.0%
#   editor-terrain-tab          | tab body      |   7.79%  | 37.45 editor, 41.93 map-tab, 91.80 players-tab, 40.27  | 8.5%
#   editor-players-tab          | players panel |   2.30%  | 99.94 editor, 99.94 map-tab, 99.94 terrain-tab, 98.00  | 3.0%
#   editor-triggers-tab         | workbench     |   1.17%  | 21.59 conditions, 22.33 effects, 16.38 areas           | 2.0%
#   editor-triggers-tab         | detail pane   |   0.16%  | 38.63 conditions, 38.63 effects, 40.79 areas           | 1.0%
#   editor-triggers-conditions  | workbench     |   4.16%  | 21.91 tab, 8.60 effects, 11.67 areas                   | 5.0%
#   editor-triggers-conditions  | detail pane   |   3.14%  | 38.61 tab, 2.86 effects, 12.58 areas                   | 4.0%
#   editor-triggers-effects     | workbench     |   3.28%  | 22.68 tab, 8.29 conditions, 12.31 areas                | 4.0%
#   editor-triggers-effects     | detail pane   |   2.17%  | 38.61 tab, 2.66 conditions, 12.23 areas                | 3.0%
#   editor-triggers-areas       | workbench     |   2.65%  | 16.29 tab, 11.16 conditions, 11.77 effects             | 3.5%
#   editor-triggers-areas       | detail pane   |   3.91%  | 40.53 tab, 12.01 conditions, 11.68 effects             | 4.5%
#   civ-builder                 | bonuses list  |  15.55%  | 86.50 civ-save, 99.04 civ-choice, 99.38 main-menu      | 16.5%
REGION_LIMITS = {
    'editor': (
        ('tab body', (0.0, 598.0 / 768.0, 850.0 / 1024.0, 1.0), 5.0),
    ),
    'editor-map-tab': (
        ('tab body', (0.0, 598.0 / 768.0, 850.0 / 1024.0, 1.0), 5.0),
    ),
    'editor-terrain-tab': (
        ('tab body', (0.0, 598.0 / 768.0, 850.0 / 1024.0, 1.0), 8.5),
    ),
    'editor-players-tab': (
        ('players panel', (0.0, 0.0, 800.0 / 1024.0, 600.0 / 768.0), 3.0),
    ),
    'editor-triggers-tab': (
        ('workbench', (0.0, 456.0 / 768.0, 1.0, 1.0), 2.0),
        ('detail pane', (328.0 / 1024.0, 454.0 / 768.0, 1016.0 / 1024.0, 602.0 / 768.0), 1.0),
    ),
    'editor-triggers-conditions': (
        ('workbench', (0.0, 456.0 / 768.0, 1.0, 1.0), 5.0),
        ('detail pane', (328.0 / 1024.0, 454.0 / 768.0, 1016.0 / 1024.0, 602.0 / 768.0), 4.0),
    ),
    'editor-triggers-effects': (
        ('workbench', (0.0, 456.0 / 768.0, 1.0, 1.0), 4.0),
        ('detail pane', (328.0 / 1024.0, 454.0 / 768.0, 1016.0 / 1024.0, 602.0 / 768.0), 3.0),
    ),
    'editor-triggers-areas': (
        ('workbench', (0.0, 456.0 / 768.0, 1.0, 1.0), 3.5),
        ('detail pane', (328.0 / 1024.0, 454.0 / 768.0, 1016.0 / 1024.0, 602.0 / 768.0), 4.5),
    ),
    'civ-builder': (
        ('bonuses list', (520.0 / 1024.0, 208.0 / 768.0, 770.0 / 1024.0, 625.0 / 768.0), 16.5),
    ),
}

# Wrong-view peers: for each REGION_LIMITS milestone, the other screens or tabs of its family (same chrome) whose
# capture must fail its region limits (checked in every run, check_content_assertions 5; and calibrated by
# tools/iced_region_calibrate.py). `editor` and `editor-map-tab` are both the Map tab (the second after a blank map
# is made), so neither is the other's wrong view.
WRONG_VIEW_PEERS = {
    'editor': ('editor-terrain-tab', 'editor-players-tab', 'editor-triggers-tab'),
    'editor-map-tab': ('editor-terrain-tab', 'editor-players-tab', 'editor-triggers-tab'),
    'editor-terrain-tab': ('editor', 'editor-map-tab', 'editor-players-tab', 'editor-triggers-tab'),
    'editor-players-tab': ('editor', 'editor-map-tab', 'editor-terrain-tab', 'editor-triggers-tab'),
    'editor-triggers-tab': ('editor-triggers-conditions', 'editor-triggers-effects', 'editor-triggers-areas'),
    'editor-triggers-conditions': ('editor-triggers-tab', 'editor-triggers-effects', 'editor-triggers-areas'),
    'editor-triggers-effects': ('editor-triggers-tab', 'editor-triggers-conditions', 'editor-triggers-areas'),
    'editor-triggers-areas': ('editor-triggers-tab', 'editor-triggers-conditions', 'editor-triggers-effects'),
    'civ-builder': ('civ-save', 'civ-choice', 'main-menu'),
}

# All 30 ui_iced config switches (crates/ee_game/src/app/settings.rs).
ALL_ICED_SWITCHES = (
    'ui_iced.main_menu',
    'ui_iced.single_player',
    'ui_iced.settings',
    'ui_iced.random_map',
    'ui_iced.campaign',
    'ui_iced.load_save',
    'ui_iced.scenario_picker',
    'ui_iced.pause_menu',
    'ui_iced.chat_log',
    'ui_iced.post_game',
    'ui_iced.civ_builder',
    'ui_iced.hud',
    'ui_iced.save_game',
    'ui_iced.game_tools',
    'ui_iced.scenario_intro',
    'ui_iced.diplomacy',
    'ui_iced.scenario_editor',
    'ui_iced.custom_campaign',
    'ui_iced.campaign_scenario',
    'ui_iced.civ_choice',
    'ui_iced.chat_input',
    'ui_iced.splash',
    'ui_iced.editor_subscreens',
    'ui_iced.campaign_editor',
    'ui_iced.editor_triggers',
    'ui_iced.lan_lobby',
    'ui_iced.won_internet',
    'ui_iced.won_dialogs',
    'ui_iced.won_staging',
    'ui_iced.modal_dialog',
)

# Built-in per-milestone overrides: {milestone_name: {"max_diff": float_percent, "reason": str}}.
# Empty by default so --max-diff (2.0%) is enforced on every milestone unless explicitly overridden with a reason.
DEFAULT_OVERRIDES = {}

# Expected milestones per exercise. Any expected milestone missing from either or both runs is a hard FAIL.
EXPECTED_MILESTONES = {
    'tour': (
        'gameplay',
        'main-menu',
        'random-map-setup',
        'settings-audio',
        'settings-closed',
        'settings-interface',
        'settings-video',
        'single-player',
    ),
    'iced': (
        'campaign-editor',
        'campaign-picker',
        'campaign-scenario',
        'chat-input',
        'chat-input-observer',
        'chat-log',
        'civ-builder',
        'civ-choice',
        'civ-load',
        'civ-name',
        'civ-save',
        'confirm-dialog',
        'custom-campaign',
        'diplomacy',
        'editor',
        'editor-elevation-tab',
        'editor-hidden-ui',
        'editor-instructions-tab',
        'editor-map-tab',
        'editor-players-ai',
        'editor-players-ai-edited',
        'editor-players-options',
        'editor-players-options-edited',
        'editor-players-epoch-list',
        'editor-players-page2',
        'editor-players-tab',
        'editor-tech-tab',
        'editor-terrain-tab',
        'editor-triggers-areas',
        'editor-triggers-conditions',
        'editor-triggers-effects',
        'editor-triggers-objects',
        'editor-triggers-tab',
        'editor-units-tab',
        'game-tools',
        'hud',
        'hud-building',
        'hud-one-unit',
        'hud-selected',
        'hud-training-queue',
        'in-game-load',
        'load-game',
        'main-menu',
        'modal-cancel',
        'modal-message',
        'modal-password',
        'modal-yes-no-cancel',
        'pause-menu',
        'post-game',
        'post-game-economy',
        'post-game-epoch',
        'post-game-military',
        'post-game-misc',
        'post-game-society',
        'post-game-timeline',
        'random-map-combo-open',
        'random-map-setup',
        'save-game',
        'scenario-intro',
        'scenario-intro-hints',
        'scenario-intro-history',
        'scenario-intro-map',
        'scenario-picker',
        'settings-audio',
        'settings-in-game',
        'settings-interface',
        'settings-video',
        'single-player',
        'splash',
    ),
    'won': (
        'host-create-dialog',
        'host-dialog-add-friend',
        'host-connect-wait',
        'host-dialog-adapter',
        'host-dialog-confirm',
        'host-dialog-file',
        'host-dialog-lan-name',
        'host-dialog-lan-port',
        'host-dialog-direct-connect',
        'host-direct-connect',
        'host-internet-create-account',
        'host-internet-credits',
        'host-internet-lobby',
        'host-internet-login',
        'host-internet-tou',
        'host-lan-screen',
        'host-lobby-help',
        'host-lobby-open',
        'host-lobby-options',
        'host-pause-menu-mp',
        'host-splash-mp',
        'host-staging-host',
        'host-staging-ready',
        'host-staging-team-chat',
        'joiner-connect-wait',
        'joiner-dialog-error',
        'joiner-lan-list',
        'joiner-lan-password',
        'joiner-lan-screen',
        'joiner-lobby-open',
        'joiner-splash-mp',
        'joiner-staging-joiner',
        'joiner-staging-team-chat',
    ),
}


def read_bmp(path):
    """(width, height, rows of RGB bytes, top first) of a 24- or 32-bit BMP (the fixture's frames)."""
    d = path.read_bytes()
    off = struct.unpack('<I', d[10:14])[0]
    w, h = struct.unpack('<ii', d[18:26])
    bpp = struct.unpack('<H', d[28:30])[0]
    if bpp not in (24, 32):
        raise ValueError(f'{path}: {bpp}-bit BMP')
    bp = bpp // 8
    stride = (w * bp + 3) & ~3
    rows = []
    for y in range(abs(h)):
        src = (abs(h) - 1 - y) if h > 0 else y
        r = d[off + src * stride: off + src * stride + w * bp]
        row = bytearray(w * 3)
        row[0::3] = r[2::bp]
        row[1::3] = r[1::bp]
        row[2::3] = r[0::bp]
        rows.append(bytes(row))
    return w, abs(h), rows


def write_png(path, w, h, rows):
    def chunk(t, b):
        return struct.pack('>I', len(b)) + t + b + struct.pack('>I', zlib.crc32(t + b))
    raw = b''.join(b'\x00' + r for r in rows)
    path.write_bytes(b'\x89PNG\r\n\x1a\n' + chunk(b'IHDR', struct.pack('>IIBBBBB', w, h, 8, 2, 0, 0, 0))
                     + chunk(b'IDAT', zlib.compress(raw, 6)) + chunk(b'IEND', b''))


def compare(a, b, tolerance):
    """The side-by-side rows and the difference's statistics of two captures (B padded or cut to A's size)."""
    wa, ha, ra = a
    wb, hb, rb = b
    w, h = wa, ha
    gap = bytes([40, 40, 40]) * 8
    rows, differ, box = [], 0, None
    for y in range(h):
        row_a = ra[y]
        row_b = (rb[y] if y < hb else b'')[:w * 3].ljust(w * 3, b'\x00')
        diff = bytearray(w * 3)
        for x in range(w):
            i = x * 3
            d = max(abs(row_a[i] - row_b[i]), abs(row_a[i + 1] - row_b[i + 1]), abs(row_a[i + 2] - row_b[i + 2]))
            if d > tolerance:
                differ += 1
                v = min(255, 64 + d * 4)
                diff[i] = v
                diff[i + 1] = v // 3
                diff[i + 2] = v // 3
                box = (x, y, x, y) if box is None else (min(box[0], x), min(box[1], y), max(box[2], x), max(box[3], y))
        rows.append(row_a + gap + row_b + gap + bytes(diff))
    share = differ / (w * h)
    return rows, w * 3 + 16, h, dict(share=share, diff_pct=round(share * 100.0, 4), pixels=differ, box=box,
                                     size_a=[wa, ha], size_b=[wb, hb])


BLANK_GLYPHS_ENV = 'EE_TEST_BLANK_GLYPHS'


def _padded(rows, hb, w, h):
    return [((rows[y] if y < hb else b'')[:w * 3].ljust(w * 3, b'\x00')) for y in range(h)]


def differing(a, b, tolerance):
    """The mask (bytearray, 1 per pixel, A's size) of the pixels where B differs from A by more than tolerance."""
    wa, ha, ra = a
    _, hb, rb = b
    w, h = wa, ha
    pb = _padded(rb, hb, w, h)
    mask = bytearray(w * h)
    for y in range(h):
        row_a, row_b = ra[y], pb[y]
        base = y * w
        for x in range(w):
            i = x * 3
            if max(abs(row_a[i] - row_b[i]), abs(row_a[i + 1] - row_b[i + 1]),
                   abs(row_a[i + 2] - row_b[i + 2])) > tolerance:
                mask[base + x] = 1
    return mask


def dilate(mask, w, h, pad):
    """mask grown by pad pixels in every direction (a square neighbourhood). Rows as integers, one byte a pixel."""
    if pad <= 0:
        return bytearray(mask)
    full = (1 << (8 * w)) - 1
    rows = []
    for y in range(h):
        v = int.from_bytes(mask[y * w:(y + 1) * w], 'big')
        g = v
        for k in range(1, pad + 1):
            g |= (v << (8 * k)) | (v >> (8 * k))
        rows.append(g & full)
    out = bytearray()
    for y in range(h):
        g = 0
        for yy in range(max(0, y - pad), min(h, y + pad + 1)):
            g |= rows[yy]
        out += g.to_bytes(w, 'big')
    return out


def text_mask_stats(a, b, a_blank, b_blank, tolerance, pad=1):
    """The A/B difference split by a real text mask.

    a_blank / b_blank are the same screens captured with EE_TEST_BLANK_GLYPHS (every glyph empty, the layout
    unchanged). The text pixels of each side are where its capture differs from its blank capture; the mask is their
    union grown by pad pixels. Returns the shares (percent of the screen) of: the A/B difference inside and outside
    the mask, the mask itself, and the blank captures' own difference (the screens with all text gone: chrome).
    """
    w, h = a[0], a[1]
    n = float(w * h) or 1.0
    ink_a = differing(a, a_blank, tolerance)
    ink_b = differing(b, b_blank, tolerance)
    union = bytearray(x | y for x, y in zip(ink_a, ink_b))
    mask = dilate(union, w, h, pad)
    diff = differing(a, b, tolerance)
    chrome = differing(a_blank, b_blank, tolerance)
    total = sum(diff)
    inside = sum(1 for d, m in zip(diff, mask) if d and m)
    outside = total - inside
    return dict(
        pad=pad,
        total_pixels=total,
        text_pixels=inside,
        non_text_pixels=outside,
        chrome_pixels=sum(chrome),
        total_pct=round(total * 100.0 / n, 4),
        text_pct=round(inside * 100.0 / n, 4),
        non_text_pct=round(outside * 100.0 / n, 4),
        chrome_pct=round(sum(chrome) * 100.0 / n, 4),
        mask_pct=round(sum(mask) * 100.0 / n, 4),
        ink_a_pct=round(sum(ink_a) * 100.0 / n, 4),
        ink_b_pct=round(sum(ink_b) * 100.0 / n, 4),
    ), mask


def masked_rows(a, b, mask, tolerance):
    """A | B | the difference outside the text mask (text pixels dimmed blue), for looking at the non-text residue."""
    wa, ha, ra = a
    w, h = wa, ha
    pb = _padded(b[2], b[1], w, h)
    gap = bytes([40, 40, 40]) * 8
    rows = []
    for y in range(h):
        row_a, row_b = ra[y], pb[y]
        out = bytearray(w * 3)
        for x in range(w):
            i = x * 3
            d = max(abs(row_a[i] - row_b[i]), abs(row_a[i + 1] - row_b[i + 1]), abs(row_a[i + 2] - row_b[i + 2]))
            if mask[y * w + x]:
                out[i + 2] = 60 if d > tolerance else 24
            elif d > tolerance:
                v = min(255, 64 + d * 4)
                out[i], out[i + 1], out[i + 2] = v, v // 3, v // 3
        rows.append(row_a + gap + row_b + gap + bytes(out))
    return rows, w * 3 + 16, h


def _parse_ids(count_str, ids_str):
    if ids_str == '-':
        return []
    return [int(v) for v in ids_str.split(',')][:int(count_str)]


def parse_ui_state(text):
    """Extract form, stack, PT (ticks), selection, editor tab/trigger_sub/players_page/ui_hidden, and iced probed state."""
    info = dict(
        form=None,
        stack=None,
        iced_top_form=None,
        pt=None,
        selection=None,
        editor_tab=None,
        editor_trigger_sub=None,
        editor_players_page=None,
        editor_ui_hidden=None,
        iced_editor_tab=None,
        iced_trigger_sub=None,
        iced_players_page=None,
        iced_ui_hidden=None,
        won_subview=None,
        won_dialog=None,
    )
    for line in text.splitlines():
        p = line.split()
        try:
            if p[:1] == ['form'] and len(p) >= 2:
                info['form'] = int(p[1])
            elif p[:1] == ['stack'] and len(p) >= 2:
                info['stack'] = [int(v) for v in p[1:]]
            elif p[:1] == ['iced_top_form'] and len(p) >= 2:
                info['iced_top_form'] = int(p[1])
            elif p[:2] == ['game', 'ms'] and len(p) >= 5 and p[3] == 'ticks':
                info['pt'] = int(p[4])
            elif p[:1] == ['selection'] and len(p) == 3:
                info['selection'] = _parse_ids(p[1], p[2])
            elif p[:1] == ['editor'] and len(p) >= 5 and p[1] == 'tab' and p[3] == 'trigger_sub':
                info['editor_tab'] = int(p[2])
                info['editor_trigger_sub'] = int(p[4])
                if len(p) >= 9 and p[5] == 'players_page' and p[7] == 'ui_hidden':
                    info['editor_players_page'] = int(p[6])
                    info['editor_ui_hidden'] = int(p[8])
            elif p[:1] == ['iced_editor_tab'] and len(p) >= 4 and p[2] == 'iced_trigger_sub':
                info['iced_editor_tab'] = int(p[1])
                info['iced_trigger_sub'] = int(p[3])
                if len(p) >= 8 and p[4] == 'iced_players_page' and p[6] == 'iced_ui_hidden':
                    info['iced_players_page'] = int(p[5])
                    info['iced_ui_hidden'] = int(p[7])
            elif p[:1] == ['wonstate'] and len(p) >= 5 and p[1] == 'subview' and p[3] == 'dialog':
                info['won_subview'] = p[2]
                info['won_dialog'] = p[4]
        except (IndexError, ValueError):
            pass
    return info


def load_summary_exercise(ev_dir):
    """Read top-level 'exercise' string from summary.json if present -> str or None."""
    p = pathlib.Path(ev_dir) / 'summary.json'
    if not p.is_file():
        return None
    try:
        data = json.loads(p.read_text(encoding='utf-8'))
    except (OSError, ValueError):
        return None
    if isinstance(data, dict) and isinstance(data.get('exercise'), str) and data['exercise'].strip():
        return data['exercise'].strip()
    return None


def infer_exercise(ev_a, ev_b):
    """Infer the exercise name for existing evidence folders (ev_a, ev_b) so EXPECTED_MILESTONES always applies.

    Checks summary.json 'exercise' first, then checks whether the captured milestone names uniquely belong to a single
    exercise in EXPECTED_MILESTONES. Returns the exercise name, or None if it cannot be unambiguously inferred.
    Raises ValueError on conflicting or unknown exercise metadata.
    """
    ex_a = load_summary_exercise(ev_a)
    ex_b = load_summary_exercise(ev_b)
    if ex_a is not None and ex_b is not None and ex_a != ex_b:
        raise ValueError(f'exercise mismatch between A ({ex_a!r}) and B ({ex_b!r}) in summary.json')
    ex = ex_a or ex_b
    if ex is not None:
        if ex not in EXPECTED_MILESTONES:
            raise ValueError(f'unknown exercise {ex!r} in summary.json; expected one of: {", ".join(sorted(EXPECTED_MILESTONES))}')
        return ex
    captured = set(find_bmps(pathlib.Path(ev_a))) | set(find_bmps(pathlib.Path(ev_b)))
    if not captured:
        return None
    matches = [name for name, expected in EXPECTED_MILESTONES.items() if captured <= set(expected)]
    if len(matches) == 1:
        return matches[0]
    return None


def load_summary_milestones(ev_dir):
    """Load per-milestone metadata from summary.json (or milestones.json fallback) -> {name: row}."""
    for fname in ('summary.json', 'milestones.json'):
        p = ev_dir / fname
        if not p.is_file():
            continue
        try:
            data = json.loads(p.read_text(encoding='utf-8'))
        except (OSError, ValueError):
            continue
        rows = data.get('milestones', []) if isinstance(data, dict) else data
        if isinstance(rows, list):
            return {r['milestone']: r for r in rows if isinstance(r, dict) and 'milestone' in r}
    return {}


def find_bmps(ev_dir):
    """Collect milestone BMPs in ev_dir (and host/joiner subdirs for lan_game/won runs) -> {stem: Path}."""
    found = {}
    for p in sorted(ev_dir.glob('*.bmp')):
        found[p.stem] = p
    for sub in ('host', 'joiner'):
        sub_dir = ev_dir / sub
        if sub_dir.is_dir():
            for p in sorted(sub_dir.glob('*.bmp')):
                found.setdefault(p.stem, p)
    return found


def milestone_state(ev_dir, name, summary_map, bmp_path=None):
    """Combine summary.json metadata and <name>.txt dump for a single milestone."""
    state = dict(
        form=None,
        stack=None,
        iced_top_form=None,
        pt=None,
        selection=None,
        editor_tab=None,
        editor_trigger_sub=None,
        editor_players_page=None,
        editor_ui_hidden=None,
        iced_editor_tab=None,
        iced_trigger_sub=None,
        iced_players_page=None,
        iced_ui_hidden=None,
        view=None,
        won_subview=None,
        won_dialog=None,
    )
    txt = bmp_path.with_suffix('.txt') if bmp_path is not None else (ev_dir / f'{name}.txt')
    if txt.is_file():
        state.update(parse_ui_state(txt.read_text(encoding='latin-1', errors='replace')))
    row = summary_map.get(name)
    if isinstance(row, dict):
        if row.get('form') is not None:
            state['form'] = int(row['form'])
        if row.get('stack') is not None:
            state['stack'] = [int(v) for v in row['stack']]
        if row.get('iced_top_form') is not None:
            state['iced_top_form'] = int(row['iced_top_form'])
        if row.get('pt') is not None:
            state['pt'] = int(row['pt'])
        if row.get('selection') is not None:
            state['selection'] = [int(v) for v in row['selection']]
        if row.get('editor_tab') is not None:
            state['editor_tab'] = int(row['editor_tab'])
        if row.get('editor_trigger_sub') is not None:
            state['editor_trigger_sub'] = int(row['editor_trigger_sub'])
        if row.get('editor_players_page') is not None:
            state['editor_players_page'] = int(row['editor_players_page'])
        if row.get('editor_ui_hidden') is not None:
            state['editor_ui_hidden'] = int(row['editor_ui_hidden'])
        if row.get('iced_editor_tab') is not None:
            state['iced_editor_tab'] = int(row['iced_editor_tab'])
        if row.get('iced_trigger_sub') is not None:
            state['iced_trigger_sub'] = int(row['iced_trigger_sub'])
        if row.get('iced_players_page') is not None:
            state['iced_players_page'] = int(row['iced_players_page'])
        if row.get('iced_ui_hidden') is not None:
            state['iced_ui_hidden'] = int(row['iced_ui_hidden'])
        if row.get('view') is not None:
            state['view'] = str(row['view'])
        if row.get('won_subview') is not None:
            state['won_subview'] = str(row['won_subview'])
        if row.get('won_dialog') is not None:
            state['won_dialog'] = str(row['won_dialog'])
    return state


def is_gameplay_milestone(state_a, state_b):
    """True when the milestone is on the game form (11) or an in-game dialog stacked over form 11."""
    for st in (state_a, state_b):
        if st.get('form') == GAME_FORM:
            return True
        stack = st.get('stack')
        if stack and GAME_FORM in stack:
            return True
    return False


def check_gameplay_state(state_a, state_b):
    """Verify PT and selection match between A and B -> (matched: bool, reason: str or None)."""
    pt_a, pt_b = state_a.get('pt'), state_b.get('pt')
    sel_a, sel_b = state_a.get('selection'), state_b.get('selection')
    issues = []
    if pt_a is None or pt_b is None:
        issues.append(f'missing PT (A={pt_a}, B={pt_b})')
    elif pt_a != pt_b:
        issues.append(f'PT mismatch (A={pt_a}, B={pt_b})')
    if sel_a is None or sel_b is None:
        issues.append(f'missing selection (A={sel_a}, B={sel_b})')
    elif sorted(sel_a) != sorted(sel_b):
        issues.append(f'selection mismatch (A={sorted(sel_a)}, B={sorted(sel_b)})')
    if issues:
        return False, '; '.join(issues)
    return True, None


def check_milestone_state(name, state_a, state_b, gameplay, exercise=None):
    """Verify UI state for every milestone: form/stack match, editor tab/sub-tab expectations, and gameplay PT/sel."""
    issues = []
    require_form = exercise in ('tour', 'iced') or state_a.get('form') is not None or state_b.get('form') is not None
    form_a, form_b = state_a.get('form'), state_b.get('form')
    if require_form:
        if form_a is None or form_b is None:
            issues.append(f'missing form (A={form_a}, B={form_b})')
        elif form_a != form_b:
            issues.append(f'form mismatch (A={form_a}, B={form_b})')

    stack_a, stack_b = state_a.get('stack'), state_b.get('stack')
    if stack_a is not None or stack_b is not None:
        if stack_a != stack_b:
            issues.append(f'stack mismatch (A={stack_a}, B={stack_b})')

    exp_form = EXPECTED_TOUR_FORM.get(name)
    if exp_form is not None and require_form:
        if form_a != exp_form or form_b != exp_form:
            issues.append(f'expected form {exp_form} for {name} (A={form_a}, B={form_b})')
        iced_top_b = state_b.get('iced_top_form')
        if iced_top_b is not None and iced_top_b != exp_form:
            issues.append(f'iced_top_form mismatch: expected {exp_form} for {name} (B_iced={iced_top_b})')

    exp_ed = EXPECTED_EDITOR_STATE.get(name)
    if exp_ed is not None:
        if form_a != EDITOR_FORM or form_b != EDITOR_FORM:
            issues.append(f'expected editor form {EDITOR_FORM} (A={form_a}, B={form_b})')
        exp_tab = exp_ed['editor_tab']
        tab_a, tab_b = state_a.get('editor_tab'), state_b.get('editor_tab')
        if tab_a != exp_tab or tab_b != exp_tab:
            issues.append(f'editor tab mismatch: expected {exp_tab} (A={tab_a}, B={tab_b})')
        iced_tab_b = state_b.get('iced_editor_tab')
        if iced_tab_b != exp_tab:
            issues.append(f'iced probe editor tab mismatch: expected {exp_tab} (B_iced={iced_tab_b})')
        if 'editor_trigger_sub' in exp_ed:
            exp_sub = exp_ed['editor_trigger_sub']
            sub_a, sub_b = state_a.get('editor_trigger_sub'), state_b.get('editor_trigger_sub')
            if sub_a != exp_sub or sub_b != exp_sub:
                issues.append(f'trigger sub-tab mismatch: expected {exp_sub} (A={sub_a}, B={sub_b})')
            iced_sub_b = state_b.get('iced_trigger_sub')
            if iced_sub_b != exp_sub:
                issues.append(f'iced probe trigger sub-tab mismatch: expected {exp_sub} (B_iced={iced_sub_b})')
        if 'editor_players_page' in exp_ed:
            exp_pp = exp_ed['editor_players_page']
            pp_a, pp_b = state_a.get('editor_players_page'), state_b.get('editor_players_page')
            if pp_a != exp_pp or pp_b != exp_pp:
                issues.append(f'players sub-page mismatch: expected {exp_pp} (A={pp_a}, B={pp_b})')
            iced_pp_b = state_b.get('iced_players_page')
            if iced_pp_b != exp_pp:
                issues.append(f'iced probe players sub-page mismatch: expected {exp_pp} (B_iced={iced_pp_b})')
        if 'editor_ui_hidden' in exp_ed:
            exp_h = exp_ed['editor_ui_hidden']
            h_a, h_b = state_a.get('editor_ui_hidden'), state_b.get('editor_ui_hidden')
            if h_a != exp_h or h_b != exp_h:
                issues.append(f'editor ui_hidden mismatch: expected {exp_h} (A={h_a}, B={h_b})')
            iced_h_b = state_b.get('iced_ui_hidden')
            if iced_h_b != exp_h:
                issues.append(f'iced probe ui_hidden mismatch: expected {exp_h} (B_iced={iced_h_b})')

    exp_view = EXPECTED_VIEWS.get(name)
    if exp_view is not None:
        view_a, view_b = state_a.get('view'), state_b.get('view')
        if view_a != exp_view or view_b != exp_view:
            issues.append(f'view mismatch: expected {exp_view} (A={view_a}, B={view_b})')

    exp_won = EXPECTED_WON_INTERNET_STATE.get(name)
    if exp_won is not None:
        if 'won_subview' in exp_won:
            exp_sv = exp_won['won_subview']
            sv_a, sv_b = state_a.get('won_subview'), state_b.get('won_subview')
            if sv_a != exp_sv or sv_b != exp_sv:
                issues.append(f'won subview mismatch: expected {exp_sv} (A={sv_a}, B={sv_b})')
        if 'won_dialog' in exp_won:
            exp_dlg = exp_won['won_dialog']
            dlg_a, dlg_b = state_a.get('won_dialog'), state_b.get('won_dialog')
            if dlg_a != exp_dlg or dlg_b != exp_dlg:
                issues.append(f'won dialog mismatch: expected {exp_dlg} (A={dlg_a}, B={dlg_b})')

    if gameplay:
        gp_ok, gp_reason = check_gameplay_state(state_a, state_b)
        if not gp_ok:
            issues.append(gp_reason)

    if issues:
        return False, '; '.join(issues)
    return True, None


def _crop_differs(img1, img2, box_frac, tolerance=8):
    """True when two (w, h, rows) images differ by > tolerance on at least one pixel inside fractional box."""
    w1, h1, r1 = img1
    w2, h2, r2 = img2
    if (w1, h1) != (w2, h2):
        return True
    x0 = max(0, int(box_frac[0] * w1))
    y0 = max(0, int(box_frac[1] * h1))
    x1 = min(w1, int(box_frac[2] * w1))
    y1 = min(h1, int(box_frac[3] * h1))
    for y in range(y0, y1):
        row1, row2 = r1[y], r2[y]
        for x in range(x0, x1):
            i = x * 3
            if (abs(row1[i] - row2[i]) > tolerance
                    or abs(row1[i + 1] - row2[i + 1]) > tolerance
                    or abs(row1[i + 2] - row2[i + 2]) > tolerance):
                return True
    return False


def _region_diff_pct(img_a, img_b, box_frac, tolerance=8):
    """Percentage of pixels inside fractional box (x0, y0, x1, y1) where img_a and img_b differ by > tolerance."""
    wa, ha, ra = img_a
    wb, hb, rb = img_b
    w, h = wa, ha
    pb = _padded(rb, hb, w, h)
    x0 = max(0, int(box_frac[0] * w))
    y0 = max(0, int(box_frac[1] * h))
    x1 = min(w, int(box_frac[2] * w))
    y1 = min(h, int(box_frac[3] * h))
    diff = total = 0
    for y in range(y0, y1):
        row_a, row_b = ra[y], pb[y]
        for x in range(x0, x1):
            total += 1
            i = x * 3
            if (abs(row_a[i] - row_b[i]) > tolerance
                    or abs(row_a[i + 1] - row_b[i + 1]) > tolerance
                    or abs(row_a[i + 2] - row_b[i + 2]) > tolerance):
                diff += 1
    return round(diff * 100.0 / total, 4) if total else 0.0


def _civ_builder_list_dark_share(img):
    """Dark pixel share in the Civ Builder Available Bonuses list region (matches fixture_game.py)."""
    w, h, rows = img
    x0, x1 = int(0.505 * w), int(0.735 * w)
    y0, y1 = int(0.250 * h), int(0.760 * h)
    dark = total = 0
    for y in range(y0, y1, 2):
        row = rows[y]
        for x in range(x0, x1, 2):
            total += 1
            i = x * 3
            if row[i] + row[i + 1] + row[i + 2] < 420:
                dark += 1
    return (dark / total) if total else 0.0


def check_content_assertions(images_a, images_b, tolerance):
    """Per-milestone content checks -> {milestone: [failure_reasons]}."""
    failures = {}

    def fail(name, reason):
        failures.setdefault(name, []).append(reason)

    # 1. Distinct screen/tab/sub-tab milestones must not be pixel-identical to each other on A or B.
    for group in DISTINCT_MILESTONE_GROUPS:
        present = [m for m in group if m in images_a and m in images_b]
        for i, m1 in enumerate(present):
            for m2 in present[i + 1:]:
                same_a = images_a[m1] == images_a[m2]
                same_b = images_b[m1] == images_b[m2]
                if same_a or same_b:
                    sides = 'A and B' if (same_a and same_b) else ('A' if same_a else 'B')
                    fail(m2, f'hollow milestone: pixel-identical to {m1} on {sides}')

    # 2. Trigger sub-tab workbenches (x=328..1016, y=454..602 at 1024x768) must differ from triggers tab and each other.
    wb_box = (328.0 / 1024.0, 454.0 / 768.0, 1016.0 / 1024.0, 602.0 / 768.0)
    present_wb = [m for m in TRIGGER_WORKBENCH_MILESTONES if m in images_a and m in images_b]
    if 'editor-triggers-tab' in images_a and 'editor-triggers-tab' in images_b:
        for m in present_wb:
            diff_a = _crop_differs(images_a['editor-triggers-tab'], images_a[m], wb_box, tolerance)
            diff_b = _crop_differs(images_b['editor-triggers-tab'], images_b[m], wb_box, tolerance)
            if not diff_a or not diff_b:
                sides = 'A and B' if (not diff_a and not diff_b) else ('A' if not diff_a else 'B')
                fail(m, f'hollow trigger workbench: unchanged from editor-triggers-tab on {sides}')
    for i, m1 in enumerate(present_wb):
        for m2 in present_wb[i + 1:]:
            diff_a = _crop_differs(images_a[m1], images_a[m2], wb_box, tolerance)
            diff_b = _crop_differs(images_b[m1], images_b[m2], wb_box, tolerance)
            if not diff_a or not diff_b:
                sides = 'A and B' if (not diff_a and not diff_b) else ('A' if not diff_a else 'B')
                fail(m2, f'hollow trigger workbench: identical to {m1} on {sides}')

    # 3. Civ Builder Available Bonuses list must not be blank (on full-size captures).
    if 'civ-builder' in images_a and 'civ-builder' in images_b:
        wa, ha, _ = images_a['civ-builder']
        wb, hb, _ = images_b['civ-builder']
        if wa >= 100 and ha >= 100 and wb >= 100 and hb >= 100:
            share_a = _civ_builder_list_dark_share(images_a['civ-builder'])
            share_b = _civ_builder_list_dark_share(images_b['civ-builder'])
            if share_a < 0.01 or share_b < 0.01:
                fail('civ-builder',
                     f'civ-builder list appears blank (dark share A={share_a * 100:.2f}%, B={share_b * 100:.2f}% < 1.0%)')

    # 4. Per-region diff limits against A for the key regions each milestone is about.
    for name, regions in REGION_LIMITS.items():
        if name not in images_a or name not in images_b:
            continue
        for label, box_frac, max_pct in regions:
            pct = _region_diff_pct(images_a[name], images_b[name], box_frac, tolerance)
            if pct > max_pct:
                fail(name, f'region {label!r} diff {pct:.2f}% exceeds limit {max_pct:.2f}%')
        # 5. ... and the limits must tell this milestone from its peers in this very run: the iced capture of each
        # peer (another screen or tab of the same family) against this milestone's toolkit one must exceed the limit
        # of at least one of its regions (a region can be alike on two views: the conditions and effects detail
        # panes, which the workbench tells apart)
        for peer in WRONG_VIEW_PEERS.get(name, ()):
            if peer not in images_b or images_b[peer][:2] != images_a[name][:2]:
                continue
            wrong = [(label, _region_diff_pct(images_a[name], images_b[peer], box_frac, tolerance), max_pct)
                     for label, box_frac, max_pct in regions]
            if not any(pct > max_pct for _, pct, max_pct in wrong):
                shown = ', '.join(f'{label!r} {pct:.2f}% <= {max_pct:.2f}%' for label, pct, max_pct in wrong)
                fail(name, f'no region limit catches the wrong view {peer!r} ({shown})')

    return failures


def validate_override_entry(name, entry):
    if not isinstance(entry, dict):
        raise ValueError(f'override for {name!r} must be an object with max_diff and reason')
    if 'max_diff' not in entry or 'reason' not in entry:
        raise ValueError(f'override for {name!r} must specify both max_diff and reason')
    val = float(entry['max_diff'])
    if not math.isfinite(val) or val < 0.0:
        raise ValueError(f'override for {name!r} has invalid max_diff: {entry["max_diff"]!r}')
    reason = str(entry['reason']).strip()
    if not reason:
        raise ValueError(f'override for {name!r} must include a non-empty reason')
    return dict(max_diff=val, reason=reason)


def parse_cli_override(spec):
    """Parse MILESTONE=MAX_DIFF:REASON into (name, {max_diff, reason})."""
    if '=' not in spec:
        raise ValueError(f'invalid --override {spec!r}: expected MILESTONE=MAX_DIFF:REASON')
    name, rest = spec.split('=', 1)
    name = name.strip()
    if not name or ':' not in rest:
        raise ValueError(f'invalid --override {spec!r}: expected MILESTONE=MAX_DIFF:REASON')
    val_str, reason = rest.split(':', 1)
    return name, validate_override_entry(name, dict(max_diff=float(val_str), reason=reason))


def load_overrides(overrides_path=None, cli_overrides=()):
    """Build the merged per-milestone override table: DEFAULT_OVERRIDES <- JSON file <- CLI --override flags."""
    table = {k: validate_override_entry(k, v) for k, v in DEFAULT_OVERRIDES.items()}
    if overrides_path is not None:
        raw = json.loads(pathlib.Path(overrides_path).read_text(encoding='utf-8'))
        if not isinstance(raw, dict):
            raise ValueError(f'{overrides_path}: expected a JSON object mapping milestone -> {{max_diff, reason}}')
        for k, v in raw.items():
            table[k] = validate_override_entry(k, v)
    for spec in cli_overrides:
        k, v = parse_cli_override(spec)
        table[k] = v
    return table


DEFAULT_SIZE = (1024, 768)


def parse_size(spec):
    """Parse WxH (e.g. '1024x768') into (width, height) positive integers."""
    m = re.fullmatch(r'\s*(\d+)[xX](\d+)\s*', str(spec))
    if not m:
        raise ValueError(f'invalid --size {spec!r}: expected WxH (e.g. 1024x768)')
    w, h = int(m.group(1)), int(m.group(2))
    if w <= 0 or h <= 0:
        raise ValueError(f'invalid --size {spec!r}: width and height must be positive')
    return (w, h)


def run(exercise, switches, on, data, extra, owner, size=DEFAULT_SIZE, blank=False):
    if exercise == 'won':
        driver_cmd = [sys.executable, '-I', 'tools/harness/lan_game.py', '--lobby-only', '--password-join',
                      '--launch-holds', '--timeout', '1200']
    else:
        driver_cmd = [sys.executable, '-I', 'tools/harness/fixture_game.py', '--exercise', exercise, '--timeout', '900']
        if exercise == 'tour' and '--seed' not in extra:
            driver_cmd += ['--seed', '2']
    if data:
        driver_cmd += ['--data', data]
    w, h = size
    if not any('display.window_width' in x or 'display.window_height' in x for x in extra):
        driver_cmd += ['--config', f'display.window_width={w}', '--config', f'display.window_height={h}']
    if not any('display.resolution.' in x for x in extra):
        driver_cmd += ['--config', f'display.resolution.width={w}', '--config', f'display.resolution.height={h}']
    for s in switches:
        driver_cmd += ['--config', f'{s}={"true" if on else "false"}']
    driver_cmd += extra
    if os.environ.get('EE_HARNESS_SLOT'):
        cmd = driver_cmd
    else:
        cmd = [sys.executable, '-I', 'tools/harness/slot.py', 'run', '--owner', owner, '--'] + driver_cmd
    if sys.platform.startswith('linux') and not os.environ.get('DISPLAY') and shutil.which('xvfb-run'):
        cmd = ['xvfb-run', '-a', '-s', '-screen 0 1280x960x24'] + cmd
    label = ('B (iced)' if on else 'A (toolkit)') + (' blank glyphs' if blank else '')
    env = dict(os.environ)
    if blank:
        env[BLANK_GLYPHS_ENV] = '1'
    else:
        env.pop(BLANK_GLYPHS_ENV, None)
    print('run', label, ' '.join(cmd), flush=True)
    res = subprocess.run(cmd, cwd=ROOT, capture_output=True, text=True, errors='replace', env=env)
    out = res.stdout + ('\n' + res.stderr if res.stderr else '')
    result = re.findall(r'^RESULT .*', out, re.M)
    evidence = re.findall(r'^EVIDENCE (.*)$', out, re.M)
    print('  ', result[-1] if result else 'no RESULT line', flush=True)
    if res.returncode != 0 or not evidence or (result and not result[-1].startswith('RESULT PASS')):
        sys.exit(f'run {label} failed (rc={res.returncode}); tail:\n{out[-3000:]}')
    print('   evidence', evidence[-1].strip(), flush=True)
    return pathlib.Path(evidence[-1].strip())


def compare_runs(ev_a, ev_b, out, switches=(), tolerance=8, max_diff=2.0, overrides=None, exercise=None,
                 expected_size=DEFAULT_SIZE, ev_a_blank=None, ev_b_blank=None, mask_pad=1,
                 expected_milestones=None):
    """Compare all BMP milestones in ev_a and ev_b, writing PNGs, report.json, and report.md -> report dict."""
    overrides = dict(overrides or {})
    ev_a, ev_b, out = pathlib.Path(ev_a), pathlib.Path(ev_b), pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    bmps_a = find_bmps(ev_a)
    bmps_b = find_bmps(ev_b)
    if expected_milestones is None:
        if exercise not in EXPECTED_MILESTONES:
            raise ValueError(
                f'unknown or missing exercise {exercise!r}; pass --exercise ({", ".join(sorted(EXPECTED_MILESTONES))})'
            )
        expected = tuple(EXPECTED_MILESTONES[exercise])
    else:
        expected = tuple(expected_milestones)
    all_names = sorted(set(bmps_a) | set(bmps_b) | set(expected))
    if not all_names:
        raise RuntimeError(f'no capture in {ev_a} or {ev_b}')

    with_mask = ev_a_blank is not None and ev_b_blank is not None
    blank_a = find_bmps(pathlib.Path(ev_a_blank)) if with_mask else {}
    blank_b = find_bmps(pathlib.Path(ev_b_blank)) if with_mask else {}
    sum_a = load_summary_milestones(ev_a)
    sum_b = load_summary_milestones(ev_b)

    size_label = f'{expected_size[0]}x{expected_size[1]}' if expected_size is not None else 'any'
    report = dict(
        exercise=exercise,
        a=str(ev_a),
        b=str(ev_b),
        switches=list(switches),
        tolerance=tolerance,
        max_diff=max_diff,
        expected_size=list(expected_size) if expected_size is not None else None,
        expected_milestones=list(expected),
        overrides=overrides,
        a_blank=str(ev_a_blank) if with_mask else None,
        b_blank=str(ev_b_blank) if with_mask else None,
        passed=True,
        failures=[],
        milestones={},
    )
    lines = [
        f'# iced compare{f" ({exercise})" if exercise else ""}',
        '',
        f'- A (toolkit): `{ev_a}`',
        f'- B (iced, {", ".join(switches) or "?"}): `{ev_b}`',
        f'- tolerance {tolerance}; max diff {max_diff:.2f}%; expected size {size_label}; images: A | B | difference',
        '',
        '| milestone | differing | limit | status | reason / notes | box (x0, y0, x1, y1) | image |',
        '|---|---|---|---|---|---|---|',
    ]

    state_mismatches = 0
    size_mismatches = 0
    missing_milestones = 0
    content_mismatches = 0
    images_a = {}
    images_b = {}
    for name in all_names:
        if name in bmps_a and name in bmps_b:
            images_a[name] = read_bmp(bmps_a[name])
            images_b[name] = read_bmp(bmps_b[name])
    content_failures = check_content_assertions(images_a, images_b, tolerance)

    for name in all_names:
        ov = overrides.get(name)
        limit_pct = ov['max_diff'] if ov else max_diff
        override_reason = ov['reason'] if ov else None

        in_a = name in bmps_a
        in_b = name in bmps_b
        if not in_a or not in_b:
            missing_milestones += 1
            if not in_a and not in_b:
                missing_side = 'both'
                reason = 'missing in both runs'
            else:
                missing_side = 'A' if not in_a else 'B'
                reason = f'missing in run {missing_side}'
            report['passed'] = False
            report['failures'].append(f'{name}: {reason}')
            report['milestones'][name] = dict(
                share=None,
                diff_pct=None,
                pixels=None,
                box=None,
                size_a=None,
                size_b=None,
                size_match=None,
                size_mismatch_reason=None,
                missing=missing_side,
                missing_reason=reason,
                limit_pct=limit_pct,
                override_reason=override_reason,
                gameplay=False,
                state_a=None,
                state_b=None,
                state_match=None,
                state_mismatch_reason=None,
                content_match=None,
                content_mismatch_reason=None,
                status='FAIL',
            )
            lines.append(f'| {name} | - | {limit_pct:.2f}% | FAIL | {reason} | - | - |')
            print(f'{name:24}      - / {limit_pct:5.2f}%  FAIL  [{reason}]', flush=True)
            continue

        img_a = images_a[name]
        img_b = images_b[name]
        rows, w, h, stats = compare(img_a, img_b, tolerance)
        write_png(out / f'{name}.png', w, h, rows)
        tm = None
        if with_mask and name in blank_a and name in blank_b:
            tm, mask = text_mask_stats(img_a, img_b, read_bmp(blank_a[name]), read_bmp(blank_b[name]), tolerance,
                                       pad=mask_pad)
            mrows, mw, mh = masked_rows(img_a, img_b, mask, tolerance)
            write_png(out / f'{name}.nontext.png', mw, mh, mrows)
            crows, cw, ch, _ = compare(read_bmp(blank_a[name]), read_bmp(blank_b[name]), tolerance)
            write_png(out / f'{name}.blank.png', cw, ch, crows)

        state_a = milestone_state(ev_a, name, sum_a, bmp_path=bmps_a[name])
        state_b = milestone_state(ev_b, name, sum_b, bmp_path=bmps_b[name])
        gameplay = is_gameplay_milestone(state_a, state_b)
        state_match, state_mismatch_reason = check_milestone_state(name, state_a, state_b, gameplay, exercise=exercise)
        c_issues = content_failures.get(name, [])
        content_match = not c_issues
        content_mismatch_reason = '; '.join(c_issues) if c_issues else None

        size_match = True
        size_mismatch_reason = None
        if expected_size is not None:
            ew, eh = expected_size
            wa, ha = stats['size_a']
            wb, hb = stats['size_b']
            if (wa, ha) != (ew, eh) or (wb, hb) != (ew, eh):
                size_match = False
                size_mismatch_reason = f'size mismatch: A={wa}x{ha} B={wb}x{hb} expected={ew}x{eh}'

        diff_pct = stats['share'] * 100.0
        milestone_failures = []
        if not size_match:
            size_mismatches += 1
            milestone_failures.append(size_mismatch_reason)
        if diff_pct > limit_pct:
            milestone_failures.append(f'diff {diff_pct:.2f}% > limit {limit_pct:.2f}%')
        if not state_match:
            state_mismatches += 1
            milestone_failures.append(state_mismatch_reason)
        if not content_match:
            content_mismatches += 1
            milestone_failures.append(content_mismatch_reason)

        status = 'FAIL' if milestone_failures else 'PASS'
        if milestone_failures:
            report['passed'] = False
            report['failures'].append(f'{name}: {"; ".join(milestone_failures)}')

        stats.update(
            size_match=size_match,
            size_mismatch_reason=size_mismatch_reason,
            missing=None,
            missing_reason=None,
            limit_pct=limit_pct,
            override_reason=override_reason,
            gameplay=gameplay,
            state_a=state_a,
            state_b=state_b,
            state_match=state_match,
            state_mismatch_reason=state_mismatch_reason,
            content_match=content_match,
            content_mismatch_reason=content_mismatch_reason,
            status=status,
        )
        if tm is not None:
            stats['text_mask'] = tm
        report['milestones'][name] = stats

        notes = []
        if not size_match:
            notes.append(size_mismatch_reason)
        if override_reason:
            notes.append(f'override: {override_reason}')
        if not state_match:
            notes.append(state_mismatch_reason)
        elif gameplay:
            notes.append(f'PT {state_a["pt"]}, sel {len(state_a["selection"])}')
        elif name in EXPECTED_EDITOR_STATE:
            tab = state_a.get('editor_tab')
            sub = state_a.get('editor_trigger_sub')
            notes.append(f'tab {tab}, sub {sub}' if 'editor_trigger_sub' in EXPECTED_EDITOR_STATE[name] else f'tab {tab}')
        if not content_match:
            notes.append(content_mismatch_reason)
        notes_text = '; '.join(notes) if notes else '-'
        box = ', '.join(map(str, stats['box'])) if stats['box'] else '-'
        lines.append(
            f'| {name} | {diff_pct:.2f}% | {limit_pct:.2f}% | {status} | {notes_text} | {box} | [{name}.png]({name}.png) |'
        )
        print(f'{name:24} {diff_pct:6.2f}% / {limit_pct:5.2f}%  {status:4}  box {box}'
              + (f'  [{notes_text}]' if notes_text != '-' else ''), flush=True)

    passed_count = sum(1 for m in report['milestones'].values() if m['status'] == 'PASS')
    failed_count = len(report['milestones']) - passed_count
    report['summary'] = dict(
        total=len(report['milestones']),
        passed=passed_count,
        failed=failed_count,
        state_mismatches=state_mismatches,
        size_mismatches=size_mismatches,
        missing_milestones=missing_milestones,
        content_mismatches=content_mismatches,
    )

    if with_mask:
        rows_tm = [(n, m['text_mask']) for n, m in report['milestones'].items() if m.get('text_mask')]
        lines += [
            '',
            '## Text mask (informational; does not alter PASS/FAIL)',
            '',
            f'Text pixels: where a capture differs from the same screen drawn with `{BLANK_GLYPHS_ENV}=1` (every glyph',
            f'empty, the layout unchanged), A and B united, grown by {mask_pad} px. `non-text` is the A/B difference',
            'outside that mask; `blank A/B` compares the two blank captures (the screens with all text gone).',
            'Images: `<name>.nontext.png` (difference outside the mask; text dimmed blue), `<name>.blank.png`.',
            '',
            '| milestone | total | in text mask | non-text | blank A/B | mask | ink A | ink B |',
            '|---|---|---|---|---|---|---|---|',
        ]
        for n, t in rows_tm:
            lines.append(
                f'| {n} | {t["total_pct"]:.2f}% | {t["text_pct"]:.2f}% | {t["non_text_pct"]:.2f}% | '
                f'{t["chrome_pct"]:.2f}% | {t["mask_pct"]:.2f}% | {t["ink_a_pct"]:.2f}% | {t["ink_b_pct"]:.2f}% |'
            )
        missing = [n for n, m in report['milestones'].items() if not m.get('text_mask')]
        if missing:
            lines += ['', f'No blank capture for: {", ".join(missing)}']

    if overrides:
        lines += ['', '## Overrides', '', '| milestone | max_diff | reason |', '|---|---|---|']
        for k, v in sorted(overrides.items()):
            lines.append(f'| {k} | {v["max_diff"]:.2f}% | {v["reason"]} |')

    if report['failures']:
        lines += ['', '## Failures', ''] + [f'- {f}' for f in report['failures']]

    lines += [
        '',
        f'**Summary: {passed_count}/{len(report["milestones"])} passed, {failed_count} failed, '
        f'{state_mismatches} state mismatches, {size_mismatches} size mismatches, '
        f'{missing_milestones} missing (tolerance={tolerance}, max_diff={max_diff:.2f}%, size={size_label})**',
        '',
        f'**Gate: {"PASS" if report["passed"] else "FAIL"}**',
    ]

    with open(out / 'report.json', 'w', encoding='utf-8', newline='\n') as fh:
        fh.write(json.dumps(report, indent=2) + '\n')
    with open(out / 'report.md', 'w', encoding='utf-8', newline='\n') as fh:
        fh.write('\n'.join(lines) + '\n')
    return report


IN_GAME_FULL_UI = ('post-game',)   # in-game milestones whose screen covers the world: compared whole


def _in_game_full_ui(name):
    return any(name == p or name.startswith(p + '-') for p in IN_GAME_FULL_UI)


def _milestone_txt(bmp_path):
    txt = bmp_path.with_suffix('.txt')
    return txt.read_text(encoding='latin-1', errors='replace') if txt.is_file() else ''


def _parity_stats(img_a, ink_a, img_b, ink_b, regions, holes, limits):
    """The A/B difference split by the text mask (A's and B's text pixels, grown by the pad) inside the regions."""
    import iced_compare_reference as ref
    w, h = img_a[0], img_a[1]
    region = ref.region_mask(w, h, regions, holes or ())
    text_mask = dilate(ref.union(ink_a, ink_b), w, h, limits['mask_pad'])
    diff = differing(img_a, img_b, limits['tolerance'])
    return ref.split_stats(diff, text_mask, region, float(w * h))


def _as_dirs(value):
    return [pathlib.Path(d) for d in (value if isinstance(value, (list, tuple)) else [value])]


def freeze(exercise, ev_a, ev_b, ev_a_blank, ev_b_blank, source='', root=None, manifest_path=None, expected=None,
           size=DEFAULT_SIZE, add=None):
    """Freezes one exercise's references from a --text-mask run (A, B and their blank-glyph runs): every expected
    milestone's captures, their text pixels, A's state and the values measured, into the manifest.

    `ev_b` and `ev_b_blank` may each be several runs of the same build (a harness capture can flake: a tab captured
    before it drew, a layer a frame late): per milestone, the B capture frozen is the candidate closest to A (within the
    total limit before a text-only exception, then the least non-text, then the least total), and its blank-glyph capture the candidate closest to it (fewest differing pixels:
    only its text). Each milestone records the runs it came from. Refuses a milestone that does not pass today's gate
    with the chosen capture (a reference must be an approved state) and an exercise already frozen (frozen A is never
    replaced); nothing is written then."""
    import iced_compare_reference as ref
    root = pathlib.Path(root or ref.REFERENCE_DIR)
    manifest_path = pathlib.Path(manifest_path or root / 'manifest.json')
    manifest = ref.load_manifest(manifest_path) if manifest_path.is_file() else dict(
        format=ref.FORMAT, limits=dict(ref.LIMITS), exercises={})
    frozen = manifest['exercises'].get(exercise, {}).get('milestones', {})
    if add:
        # a new milestone of an exercise frozen already: only it is frozen, beside the others (none replaced)
        again = sorted(set(add) & set(frozen))
        if again:
            raise ValueError(f'{exercise}: {", ".join(again)} frozen already: frozen A is never replaced')
    elif exercise in manifest['exercises']:
        raise ValueError(f'{exercise} is frozen already: frozen A is never replaced')
    limits, tol = manifest['limits'], manifest['limits']['tolerance']
    dir_a, dir_ab = pathlib.Path(ev_a), pathlib.Path(ev_a_blank)
    dirs_b, dirs_bb = _as_dirs(ev_b), _as_dirs(ev_b_blank)
    bmps_a, bmps_ab = find_bmps(dir_a), find_bmps(dir_ab)
    bmps_b, bmps_bb = [find_bmps(d) for d in dirs_b], [find_bmps(d) for d in dirs_bb]
    sum_a, sums_b = load_summary_milestones(dir_a), [load_summary_milestones(d) for d in dirs_b]
    expected = tuple(expected or EXPECTED_MILESTONES[exercise])
    if add:
        unknown = sorted(set(add) - set(expected))
        if unknown:
            raise ValueError(f'{exercise}: {", ".join(unknown)} not an expected milestone')
        expected = tuple(n for n in expected if n in add)
    missing = [f'{n} ({side})' for n in expected for side, ok in (
        ('A', n in bmps_a), ('A blank', n in bmps_ab), ('B', any(n in f for f in bmps_b)),
        ('B blank', any(n in f for f in bmps_bb))) if not ok]
    if missing:
        raise ValueError('cannot freeze: captures missing: ' + ', '.join(missing))
    images_a, images_b, problems, entries, blobs = {}, {}, [], {}, {}
    for name in expected:
        a, ab = read_bmp(bmps_a[name]), read_bmp(bmps_ab[name])
        if (a[0], a[1]) != tuple(size):
            problems.append(f'{name}: size A {a[0]}x{a[1]}')
            continue
        ink_a = differing(a, ab, tol)
        state_a = milestone_state(dir_a, name, sum_a, bmp_path=bmps_a[name])
        blanks = [(j, read_bmp(f[name])) for j, f in enumerate(bmps_bb) if name in f]
        best = None
        for i, found in enumerate(bmps_b):
            if name not in found:
                continue
            b = read_bmp(found[name])
            if (b[0], b[1]) != tuple(size):
                continue
            j, bb = min(((j, bb) for j, bb in blanks if (bb[0], bb[1]) == tuple(size)),
                        key=lambda c: sum(differing(b, c[1], tol)), default=(None, None))
            if bb is None:
                continue
            ink_b = differing(b, bb, tol)
            state_b = milestone_state(dirs_b[i], name, sums_b[i], bmp_path=found[name])
            gameplay = is_gameplay_milestone(state_a, state_b)
            ok, why = check_milestone_state(name, state_a, state_b, gameplay, exercise=exercise)
            regions, holes = ref.ui_regions(gameplay, _in_game_full_ui(name), _milestone_txt(found[name]))
            st = _parity_stats(a, ink_a, b, ink_b, regions, holes, limits)
            rank = (not ok, st['total_pct'] > limits['max_diff_pct'], st['non_text_pct'], st['total_pct'])
            if best is None or rank < best[0]:
                best = (rank, i, j, b, ink_b, st, ok, why, gameplay, regions, holes)
        if best is None:
            problems.append(f'{name}: no B capture of the size {size[0]}x{size[1]} with a blank-glyph one')
            continue
        _, i, j, b, ink_b, st, ok, why, gameplay, regions, holes = best
        if not ok:
            problems.append(f'{name}: {why}')
        exception = st['total_pct'] > limits['max_diff_pct']
        if exception and st['non_text_pct'] > limits['text_exception_non_text_pct']:
            problems.append(f'{name}: total {st["total_pct"]}% with non-text {st["non_text_pct"]}%')
        if regions is not None:
            keep = ref.region_mask(a[0], a[1], regions, holes)
            a, b = ref.masked(a, keep), ref.masked(b, keep)
            ink_a = bytearray(x & k for x, k in zip(ink_a, keep))
            ink_b = bytearray(x & k for x, k in zip(ink_b, keep))
        images_a[name], images_b[name] = a, b
        blobs[name] = (('a', ref.png_bytes(a[0], a[1], a[2])), ('a_ink', ref.mask_png(a[0], a[1], ink_a)),
                       ('b_delta', ref.png_bytes(b[0], b[1], ref.delta_rows(a, b))),
                       ('b_ink', ref.mask_png(b[0], b[1], ink_b)))
        entries[name] = dict(state_a=state_a, measured=st, text_exception=exception, ui_regions=regions,
                             ui_holes=holes, gameplay=gameplay,
                             runs=dict(a=dir_a.name, a_blank=dir_ab.name, b=dirs_b[i].name, b_blank=dirs_bb[j].name))
        print(f'froze {exercise}/{name}: total {st["total_pct"]:.2f}% text {st["text_pct"]:.2f}% '
              f'non-text {st["non_text_pct"]:.2f}%' + (' (text-only exception)' if exception else '')
              + (' (UI regions)' if regions else '') + f' [B {dirs_b[i].name}]', flush=True)
    for name, reasons in check_content_assertions(images_a, images_b, tol).items():
        problems.append(f'{name}: ' + '; '.join(reasons))
    if problems:
        raise ValueError('cannot freeze:\n  ' + '\n  '.join(problems))
    (root / exercise).mkdir(parents=True, exist_ok=True)
    full = []   # the milestones whose A is stored whole: the bases of the others'
    # an added milestone's A may also be stored as its difference from a frozen A stored whole (the frozen ones stay)
    frozen_whole = {n: ref.load_a(e, root) for n, e in frozen.items() if not e.get('a_base')} if add else {}
    for name, kinds in blobs.items():
        files = {}
        a = images_a[name]
        bases = {**frozen_whole, **{n: images_a[n] for n in full}}
        base = ref.best_base(a, bases.items())
        if base is not None:
            delta = ref.png_bytes(a[0], a[1], ref.delta_rows(bases[base], a))
            if len(delta) < len(dict(kinds)['a']):
                kinds = (('a', delta),) + tuple(k for k in kinds if k[0] != 'a')
                entries[name]['a_base'] = base
        if 'a_base' not in entries[name]:
            full.append(name)
        for kind, data in kinds:
            rel = f'{exercise}/{name}.{kind.replace("_", "-")}.png'
            (root / rel).write_bytes(data)
            files[kind] = dict(path=rel, sha256=ref.sha256(data), bytes=len(data))
        entries[name]['files'] = files
    if add:
        manifest['exercises'][exercise]['milestones'].update(entries)
        manifest['exercises'][exercise].setdefault('added', {}).update({n: source for n in entries})
    else:
        manifest['exercises'][exercise] = dict(source=source, milestones=entries)
    ref.write_manifest(manifest, manifest_path)
    return manifest


def rebaseline_b(exercise, names, ev_b, ev_b_blank, root=None, manifest_path=None):
    """Re-freezes frozen B of the milestones `names` from a live iced run (and its blank-glyph run): an approved change
    of iced's look, or a sim change that moved the post-game numbers (the owner's decision 5). Frozen A, the limits
    and the UI regions stay; the new B must pass parity against frozen A. The commit that carries the new files needs
    an `Owner-approved:` line (the ratchet) and the old and new PNGs in its merge notes."""
    import iced_compare_reference as ref
    root = pathlib.Path(root or ref.REFERENCE_DIR)
    manifest_path = pathlib.Path(manifest_path or root / 'manifest.json')
    manifest = ref.load_manifest(manifest_path)
    limits, tol = manifest['limits'], manifest['limits']['tolerance']
    frozen = manifest['exercises'][exercise]['milestones']
    bmps_b, bmps_bb = find_bmps(pathlib.Path(ev_b)), find_bmps(pathlib.Path(ev_b_blank))
    problems, out = [], {}
    for name in names:
        if name not in frozen or name not in bmps_b or name not in bmps_bb:
            problems.append(f'{name}: not frozen, or not in both live runs')
            continue
        entry = frozen[name]
        a, ink_a, _, _ = ref.load_reference(entry, root, frozen)
        b, bb = read_bmp(bmps_b[name]), read_bmp(bmps_bb[name])
        ink_b = differing(b, bb, tol)
        regions, holes = entry.get('ui_regions'), entry.get('ui_holes')
        if regions is not None:
            keep = ref.region_mask(b[0], b[1], regions, holes)
            b = ref.masked(b, keep)
            ink_b = bytearray(x & k for x, k in zip(ink_b, keep))
        st = _parity_stats(a, ink_a, b, ink_b, regions, holes, limits)
        if st['total_pct'] > limits['max_diff_pct'] and (
                not entry.get('text_exception') or st['non_text_pct'] > limits['text_exception_non_text_pct']):
            problems.append(f'{name}: total {st["total_pct"]}%, non-text {st["non_text_pct"]}% against frozen A')
        out[name] = (st, (('b_delta', ref.png_bytes(b[0], b[1], ref.delta_rows(a, b))),
                          ('b_ink', ref.mask_png(b[0], b[1], ink_b))))
    if problems:
        raise ValueError('cannot re-freeze B:\n  ' + '\n  '.join(problems))
    for name, (st, kinds) in out.items():
        for kind, data in kinds:
            f = frozen[name]['files'][kind]
            (root / f['path']).write_bytes(data)
            f.update(sha256=ref.sha256(data), bytes=len(data))
        frozen[name]['measured'] = st
        frozen[name].setdefault('runs', {}).update(b=pathlib.Path(ev_b).name, b_blank=pathlib.Path(ev_b_blank).name)
        print(f're-froze B of {exercise}/{name}: total {st["total_pct"]:.2f}% non-text {st["non_text_pct"]:.2f}%')
    ref.write_manifest(manifest, manifest_path)


def reference_gate(exercise, ev_b, ev_b_blank, out, root=None, manifest_path=None, expected=None):
    """The gate after the toolkit: live B (and its blank-glyph run) against the frozen references -> report dict.
    Writes <name>.png (frozen A | live B | difference) and report.json / report.md into `out`."""
    import iced_compare_reference as ref
    root = pathlib.Path(root or ref.REFERENCE_DIR)
    manifest = ref.load_manifest(manifest_path or root / 'manifest.json')
    limits = manifest['limits']
    out = pathlib.Path(out)
    out.mkdir(parents=True, exist_ok=True)
    frozen = manifest['exercises'].get(exercise, {}).get('milestones', {})
    expected = tuple(expected or EXPECTED_MILESTONES[exercise])
    bmps_b, bmps_bb = find_bmps(pathlib.Path(ev_b)), find_bmps(pathlib.Path(ev_b_blank))
    sum_b = load_summary_milestones(pathlib.Path(ev_b))
    report = dict(exercise=exercise, b=str(ev_b), b_blank=str(ev_b_blank), limits=limits, passed=True, failures=[],
                  milestones={})
    images_a, images_b = {}, {}
    for name in sorted(set(expected) | set(frozen)):
        entry = frozen.get(name)
        issues = []
        if entry is None:
            issues.append('no frozen reference')
        if name not in expected:
            issues.append('frozen milestone no longer expected')
        if name not in bmps_b or name not in bmps_bb:
            issues.append('missing in the live run' if name not in bmps_b else 'missing in the live blank run')
        if issues:
            report['milestones'][name] = dict(issues=issues)
            continue
        a, ink_a, b_frozen, ink_bf = ref.load_reference(entry, root, frozen)
        b, bb = read_bmp(bmps_b[name]), read_bmp(bmps_bb[name])
        if (b[0], b[1]) != (a[0], a[1]):
            issues.append(f'size {b[0]}x{b[1]}, the reference {a[0]}x{a[1]}')
            b = (a[0], a[1], _padded(b[2], b[1], a[0], a[1]))
            bb = (a[0], a[1], _padded(bb[2], bb[1], a[0], a[1]))
        images_a[name], images_b[name] = a, b
        ink_b = differing(b, bb, limits['tolerance'])
        regions, holes = entry.get('ui_regions'), entry.get('ui_holes')
        parity = _parity_stats(a, ink_a, b, ink_b, regions, holes, limits)
        drift = _parity_stats(b_frozen, ink_bf, b, ink_b, regions, holes, limits)
        ceiling = round(entry['measured']['non_text_pct'] + limits['non_text_noise_pct'], 4)
        if parity['total_pct'] > limits['max_diff_pct']:
            if not entry.get('text_exception'):
                issues.append(f'total {parity["total_pct"]:.2f}% > {limits["max_diff_pct"]:.2f}%')
            elif parity['non_text_pct'] > limits['text_exception_non_text_pct']:
                issues.append(f'text-only exception: non-text {parity["non_text_pct"]:.2f}% > '
                              f'{limits["text_exception_non_text_pct"]:.2f}%')
        if parity['non_text_pct'] > ceiling:
            issues.append(f'non-text {parity["non_text_pct"]:.2f}% > frozen {entry["measured"]["non_text_pct"]:.2f}% '
                          f'+ {limits["non_text_noise_pct"]:.2f}')
        if drift['non_text_pct'] > limits['drift_non_text_pct']:
            issues.append(f'drift from frozen B: non-text {drift["non_text_pct"]:.2f}% > '
                          f'{limits["drift_non_text_pct"]:.2f}%')
        if drift['text_pct'] > limits['drift_text_pct']:
            issues.append(f'drift from frozen B: text {drift["text_pct"]:.2f}% > {limits["drift_text_pct"]:.2f}%')
        state_b = milestone_state(pathlib.Path(ev_b), name, sum_b, bmp_path=bmps_b[name])
        ok, why = check_milestone_state(name, entry['state_a'], state_b, bool(entry.get('gameplay')),
                                        exercise=exercise)
        if not ok:
            issues.append(why)
        rows, w, h, _ = compare(a, b, limits['tolerance'])
        write_png(out / f'{name}.png', w, h, rows)
        report['milestones'][name] = dict(parity=parity, drift=drift, non_text_ceiling=ceiling,
                                          text_exception=bool(entry.get('text_exception')),
                                          ui_regions=regions is not None, state_b=state_b, issues=issues)
    for name, reasons in check_content_assertions(images_a, images_b, limits['tolerance']).items():
        if name in report['milestones']:
            report['milestones'][name]['issues'].extend(reasons)
    lines = [f'# iced reference gate ({exercise})', '', f'- live B: `{ev_b}` (blank glyphs `{ev_b_blank}`)',
             f'- references: `{ref.MANIFEST_REL}` '
             f'(frozen from {manifest["exercises"].get(exercise, {}).get("source", "?")})',
             f'- limits: {json.dumps(limits, sort_keys=True)}', '',
             '| milestone | total | text | non-text (ceiling) | drift text | drift non-text | world | status | notes |',
             '|---|---|---|---|---|---|---|---|---|']
    for name, m in sorted(report['milestones'].items()):
        m['status'] = 'FAIL' if m['issues'] else 'PASS'
        notes = '; '.join(m['issues']) or '-'
        if m['issues']:
            report['passed'] = False
            report['failures'].append(f'{name}: {notes}')
        if 'parity' not in m:
            lines.append(f'| {name} | - | - | - | - | - | - | FAIL | {notes} |')
            print(f'{name:28} FAIL  [{notes}]', flush=True)
            continue
        p, d = m['parity'], m['drift']
        world = f'{p["world_pct"]:.2f}%' if m['ui_regions'] else '-'
        lines.append(f'| {name} | {p["total_pct"]:.2f}% | {p["text_pct"]:.2f}% | {p["non_text_pct"]:.2f}% '
                     f'({m["non_text_ceiling"]:.2f}) | {d["text_pct"]:.2f}% | {d["non_text_pct"]:.2f}% | {world} | '
                     f'{m["status"]} | {notes} |')
        print(f'{name:28} {p["total_pct"]:6.2f}% non-text {p["non_text_pct"]:5.2f}% drift {d["text_pct"]:5.2f}/'
              f'{d["non_text_pct"]:5.2f}%  {m["status"]}' + (f'  [{notes}]' if m['issues'] else ''), flush=True)
    passed = sum(1 for m in report['milestones'].values() if m['status'] == 'PASS')
    report['summary'] = dict(total=len(report['milestones']), passed=passed,
                             failed=len(report['milestones']) - passed)
    lines += ['', f'**Summary: {passed}/{len(report["milestones"])} passed**', '',
              f'**Gate: {"PASS" if report["passed"] else "FAIL"}**']
    if report['failures']:
        lines += ['', '## Failures', ''] + [f'- {f}' for f in report['failures']]
    with open(out / 'report.json', 'w', encoding='utf-8', newline='\n') as fh:
        fh.write(json.dumps(report, indent=2) + '\n')
    with open(out / 'report.md', 'w', encoding='utf-8', newline='\n') as fh:
        fh.write('\n'.join(lines) + '\n')
    return report


def reference_main(ap, a):
    """--reference (the gate) and --freeze."""
    if a.reference and a.freeze:
        ap.error('--reference and --freeze are separate steps')
    if a.exercise not in EXPECTED_MILESTONES:
        ap.error(f'--exercise is required ({", ".join(sorted(EXPECTED_MILESTONES))})')
    defaults = dict(tolerance=8, max_diff=2.0, size='1024x768', mask_pad=1)
    given = [k for k, v in defaults.items() if getattr(a, k) != v] + (['overrides'] if a.overrides else []) +         (['override'] if a.override else [])
    if given:
        ap.error('the frozen references carry their own limits: ' + ', '.join(f'--{k.replace("_", "-")}' for k in given)
                 + ' cannot be given')
    switches = list(ALL_ICED_SWITCHES)
    out = a.out or ROOT / 'build' / 'iced_compare' / (time.strftime('%Y%m%d-%H%M%S') + f'-{a.exercise}')
    if a.reference:
        if a.a or a.a_blank:
            ap.error('--reference has no run A: the frozen references stand for it')
        ev_b = a.b or run(a.exercise, switches, True, a.data, a.extra, a.owner)
        ev_bb = a.b_blank or run(a.exercise, switches, True, a.data, a.extra, a.owner, blank=True)
        report = reference_gate(a.exercise, ev_b, ev_bb, out)
        print(f'COMPARE {out} {"PASS" if report["passed"] else "FAIL"}')
        return 0 if report['passed'] else 1
    if a.rebaseline_b:
        ev_b = a.b or run(a.exercise, switches, True, a.data, a.extra, a.owner)
        ev_bb = a.b_blank or run(a.exercise, switches, True, a.data, a.extra, a.owner, blank=True)
        try:
            rebaseline_b(a.exercise, a.rebaseline_b, ev_b, ev_bb)
        except ValueError as e:
            sys.exit(str(e))
        return 0
    ev_a = a.a or run(a.exercise, switches, False, a.data, a.extra, a.owner)
    ev_b = a.b or run(a.exercise, switches, True, a.data, a.extra, a.owner)
    ev_ab = a.a_blank or run(a.exercise, switches, False, a.data, a.extra, a.owner, blank=True)
    ev_bb = a.b_blank or run(a.exercise, switches, True, a.data, a.extra, a.owner, blank=True)
    try:
        freeze(a.exercise, ev_a, [ev_b, *a.b_also], ev_ab, [ev_bb, *a.b_blank_also], source=a.source,
               add=a.add_milestone or None)
    except ValueError as e:
        sys.exit(str(e))
    print(f'FROZEN {a.exercise}')
    return 0


def main(argv=None):
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument('--switch', action='append', default=[], help='a ui_iced config key (block.key), e.g. ui_iced.main_menu')
    ap.add_argument('--all-switches', action='store_true',
                    help='enable/disable all 29 ui_iced switches (instead of listing each --switch)')
    ap.add_argument('--exercise', default=None,
                    help='fixture_game exercise (tour, iced, ...) or won (lan_game); defaults to tour when running')
    ap.add_argument('--data', help='the data tree (fixture_game.py --data)')
    ap.add_argument('--a', type=pathlib.Path, help='evidence folder of a toolkit run (skips running A)')
    ap.add_argument('--b', type=pathlib.Path, help='evidence folder of an iced run (skips running B)')
    ap.add_argument('--out', type=pathlib.Path, help='default build/iced_compare/<time>')
    ap.add_argument('--tolerance', type=int, default=8, help='a channel difference counted as equal (default 8)')
    ap.add_argument('--max-diff', type=float, default=2.0,
                    help='maximum allowed percentage of differing pixels per milestone (default 2.0)')
    ap.add_argument('--size', default='1024x768', metavar='WxH',
                    help='required capture size WxH for both runs (default 1024x768)')
    ap.add_argument('--text-mask', action='store_true',
                    help=f'also run both sides with {BLANK_GLYPHS_ENV}=1 and report the difference outside the text '
                         'pixels (does not alter PASS/FAIL)')
    ap.add_argument('--a-blank', type=pathlib.Path, help='evidence folder of a blank-glyph toolkit run (--text-mask)')
    ap.add_argument('--b-blank', type=pathlib.Path, help='evidence folder of a blank-glyph iced run (--text-mask)')
    ap.add_argument('--mask-pad', type=int, default=1, help='pixels the text mask grows by (default 1)')
    ap.add_argument('--overrides', type=pathlib.Path,
                    help='JSON file mapping milestone -> {"max_diff": float, "reason": str}')
    ap.add_argument('--override', action='append', default=[], metavar='MILESTONE=MAX_DIFF:REASON',
                    help='per-milestone threshold override with required reason (repeatable)')
    ap.add_argument('--owner', default='iced-compare', help='the harness slot owner')
    ap.add_argument('--reference', action='store_true',
                    help='the gate after the toolkit: live iced (B and its blank-glyph run) against the frozen '
                         'references (tests/iced_references); the limits are in the manifest, none can be given')
    ap.add_argument('--freeze', action='store_true',
                    help='freeze the references of the exercise from a --text-mask run (--a, --b, --a-blank, --b-blank, '
                         'or run here); refuses an exercise already frozen')
    ap.add_argument('--source', default='', help='--freeze: what the references were frozen from (a commit)')
    ap.add_argument('--rebaseline-b', action='append', default=[], metavar='MILESTONE',
                    help='with --freeze: re-freeze only frozen B of these milestones from a live iced run (--b and '
                         '--b-blank, or run here); needs an Owner-approved: line in its commit')
    ap.add_argument('--add-milestone', action='append', default=[], metavar='MILESTONE',
                    help='with --freeze: freeze only this new milestone of an exercise frozen already (repeatable)')
    ap.add_argument('--b-also', action='append', default=[], type=pathlib.Path,
                    help='--freeze: another iced run of the same build to pick B captures from (repeatable)')
    ap.add_argument('--b-blank-also', action='append', default=[], type=pathlib.Path,
                    help='--freeze: another blank-glyph iced run of the same build (repeatable)')
    ap.add_argument('extra', nargs='*', help='after --: more fixture_game.py / lan_game.py options')
    a = ap.parse_args(argv)
    if a.reference or a.freeze:
        return reference_main(ap, a)
    switches = list(ALL_ICED_SWITCHES) if a.all_switches else list(a.switch)
    if a.all_switches and a.switch:
        for s in a.switch:
            if s not in switches:
                switches.append(s)
    if (a.a is None or a.b is None) and not switches:
        ap.error('--switch or --all-switches is needed to run A or B')
    if (a.text_mask or a.a_blank or a.b_blank) and (a.a_blank is None or a.b_blank is None) and not switches:
        ap.error('--switch or --all-switches is needed to run the blank-glyph captures')
    if not math.isfinite(a.max_diff) or a.max_diff < 0.0:
        ap.error('--max-diff must be a non-negative finite number')
    try:
        expected_size = parse_size(a.size)
    except ValueError as e:
        ap.error(str(e))
    try:
        overrides = load_overrides(a.overrides, a.override)
    except (OSError, ValueError) as e:
        ap.error(str(e))
    need_run = (a.a is None or a.b is None
                or ((a.text_mask or a.a_blank or a.b_blank) and (a.a_blank is None or a.b_blank is None)))
    if a.exercise is not None:
        if a.exercise not in EXPECTED_MILESTONES:
            ap.error(f'unknown --exercise {a.exercise!r}; expected one of: {", ".join(sorted(EXPECTED_MILESTONES))}')
        exercise = a.exercise
    elif need_run:
        exercise = 'tour'
    else:
        try:
            exercise = infer_exercise(a.a, a.b)
        except ValueError as e:
            ap.error(str(e))
        if exercise is None:
            ap.error(
                '--exercise is required when comparing --a/--b unless the exercise can be unambiguously inferred '
                f'from summary.json or captured milestones ({", ".join(sorted(EXPECTED_MILESTONES))})'
            )
    out = a.out or ROOT / 'build' / 'iced_compare' / time.strftime('%Y%m%d-%H%M%S')
    ev_a = a.a or run(exercise, switches, False, a.data, a.extra, a.owner, size=expected_size)
    ev_b = a.b or run(exercise, switches, True, a.data, a.extra, a.owner, size=expected_size)
    ev_a_blank = ev_b_blank = None
    if a.text_mask or a.a_blank or a.b_blank:
        ev_a_blank = a.a_blank or run(exercise, switches, False, a.data, a.extra, a.owner, size=expected_size,
                                      blank=True)
        ev_b_blank = a.b_blank or run(exercise, switches, True, a.data, a.extra, a.owner, size=expected_size,
                                      blank=True)
    _tools_dir = str(pathlib.Path(__file__).resolve().parent)
    if _tools_dir not in sys.path:
        sys.path.insert(0, _tools_dir)
    import iced_view_coverage
    cov_errors = iced_view_coverage.check_coverage(expected_milestones=EXPECTED_MILESTONES)
    if cov_errors:
        sys.exit('iced view coverage check failed:\n  ' + '\n  '.join(cov_errors))
    try:
        report = compare_runs(ev_a, ev_b, out, switches=switches, tolerance=a.tolerance,
                              max_diff=a.max_diff, overrides=overrides, exercise=exercise,
                              expected_size=expected_size, ev_a_blank=ev_a_blank, ev_b_blank=ev_b_blank,
                              mask_pad=a.mask_pad)
    except RuntimeError as e:
        sys.exit(str(e))
    print(f'COMPARE {out} {"PASS" if report["passed"] else "FAIL"}')
    return 0 if report['passed'] else 1


if __name__ == '__main__':
    sys.exit(main())
