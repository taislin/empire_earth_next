"""Check the model-only fixture routes without a game or graphics device."""

import sys
import unittest
from pathlib import Path
from unittest.mock import MagicMock, Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parents[1]))
import fixture_game as fg
import posix_game


def state(form, *keys, command=0):
    return dict(form=form, iced_top_form=form, iced={i: dict(key=k) for i, k in enumerate(keys)}, command=command)


def game(*states, verdict='iced-clicked'):
    g = Mock()
    snapshots = iter(states)

    def wait(predicate, what, timeout):
        st = next(snapshots)
        if not predicate(st):
            raise AssertionError(f'{what} failed at {st}')
        return st

    g.wait.side_effect = wait
    g.command.return_value = 7
    g.verdict.return_value = verdict
    return g


class WindowFocus(unittest.TestCase):
    def test_never_override_explicit_focus(self):
        import ctypes
        x = Mock()
        for wid in (0, 55):
            def current(dpy, focus, revert):
                ctypes.cast(focus, ctypes.POINTER(ctypes.c_ulong))[0] = wid

            x.XGetInputFocus.side_effect = current
            fg._focus_xvfb_game(x, None, 42)
        x.XQueryTree.assert_not_called()
        x.XSetInputFocus.assert_not_called()

    def test_pointer_root_requires_pid_property(self):
        import ctypes
        x = Mock()

        def pointer_root(dpy, focus, revert):
            ctypes.cast(focus, ctypes.POINTER(ctypes.c_ulong))[0] = 1

        x.XGetInputFocus.side_effect = pointer_root
        x.XInternAtom.return_value = 0
        with self.assertRaisesRegex(RuntimeError, 'cannot identify'):
            fg._focus_xvfb_game(x, None, 42)
        x.XSetInputFocus.assert_not_called()


class FixtureRoutes(unittest.TestCase):
    def test_scenario_cancel_waits_out_delayed_pause_and_checks_server_progress(self):
        def hud(ct, paused, server_pt):
            return dict(state(fg.GAME), telemetry=dict(ct=ct, paused=paused, server_pt=server_pt))

        picker = dict(state(fg.SCENARIO_LOAD), stack=[fg.SCENARIO_LOAD])
        g = game(picker, hud(81, 0, 240), hud(91, 0, 300))
        before = dict(world_players=3, ticks=52, map=1)
        after = dict(before, ticks=290, paused=0)
        with patch.object(fg, 'press'), patch.object(fg.fixture_driver, 'wait_running', side_effect=[before, after]):
            result = fg.pause_scenario(g)
        resumed = g.wait.call_args.args[0]
        self.assertFalse(resumed(hud(84, 0, 262)))  # transient unpause before the picker pause arrives
        self.assertFalse(resumed(hud(89, 1, 265)))  # client is consuming already granted ticks
        self.assertFalse(resumed(hud(90, 0, 240)))  # server has not advanced
        self.assertEqual(result['resumed_server_pt'], 300)

    def test_campaign_wait_dialog_closes_itself_and_only_a_visible_ok_is_clicked(self):
        g = Mock()
        stale = state(fg.MESSAGE_BOX, 'ok')
        stale['iced_top_form'] = fg.CAMPAIGN_EDITOR
        g.state.side_effect = [state(fg.MESSAGE_BOX), stale, state(fg.MESSAGE_BOX, 'ok'),
                               state(fg.CAMPAIGN_EDITOR)]
        g.raw.return_value = 'list 14 sel 0 lines 2 UI Test A|UI Test B'
        with patch.object(fg.time, 'sleep'), patch.object(fg, 'press') as press, \
                patch.object(fg, 'milestone', side_effect=RuntimeError('reached campaign editor')):
            with self.assertRaisesRegex(RuntimeError, 'reached campaign editor'):
                fg.campaign_editor(g, [], fg.EDITORS)
        self.assertEqual([(c.args[2], c.args[3]) for c in press.call_args_list],
                         [(fg.EDITORS, 'campaign_editor'), (fg.MESSAGE_BOX, 'ok')])

    def test_blank_map_waits_for_terrain_and_rejects_permanent_clear(self):
        g = Mock()
        g.out = MagicMock()
        clear = (1024, 768, lambda x, y: b'blue')
        terrain = (1024, 768, lambda x, y: (x, y))
        with patch.object(fg, 'wait_iced_synced'), patch.object(fg.time, 'sleep'), \
                patch.object(fg.fixture_driver, 'capture_frame') as capture, \
                patch.object(fg, 'bmp_pixels', side_effect=[clear, terrain, clear]):
            fg.wait_blank_map_drawn(g)
            self.assertEqual(capture.call_count, 2)
            with self.assertRaisesRegex(RuntimeError, 'terrain never appeared'):
                fg.wait_blank_map_drawn(g, timeout=0)


    def test_player_checks_require_the_visible_target_and_its_value(self):
        from ai_game import parse_state
        st = parse_state("form 9\niced_top_form 9\ncheck 10 1\n"
                         "iced 8 esub_players_ai_check 182 74 20 20 checked 0\n"
                         "iced 9 esub_players_ai_check 232 74 20 20 checked 1\n"
                         "iced 10 esub_players_ai_check 282 74 20 20\n")
        def at(x):
            return fg.player_check_at(st, 9, 'esub_players_ai_check', x, 84)
        self.assertIs(at(192), False)
        self.assertIs(at(242), True)
        self.assertIsNone(at(202))
        self.assertIsNone(at(292))
        st['iced_top_form'] = 12
        self.assertIsNone(at(242))

    def test_hidden_editor_restores_world_cursor_after_players_hover(self):
        form = fg.EDITOR_FORMS[0]
        g = game(state(form, command=7), state(form, command=7))
        g.state.return_value = dict(state(form, 'et_chk_hide_ui'), window=(1280, 960))
        g.pointer_at = (900, 420)
        with patch.object(fg, 'iced_listing', return_value={4: dict(key='et_chk_hide_ui')}), \
                patch.object(fg, 'editor_step', return_value=['hidden=1']), patch.object(fg.time, 'sleep'):
            fg.editor_toggle_hide_ui(g, {}, form, 'editor-hidden-ui on')
        self.assertEqual([c.args[0] for c in g.command.call_args_list], [f'iclick {form} 4', f'pointer {form} 640 480 0'])

    def test_capture_pointer_uses_the_probed_tab_or_leaves_the_tools(self):
        g = game(verdict='pointer-moved')
        with patch.object(fg, 'widget', return_value=(4, {4: dict(rect=(133, 260, 57, 88))})):
            fg.capture_pointer(g, fg.SCENARIO_INTRO, 'map')
        fg.capture_pointer(g, fg.EDITORS)
        self.assertEqual([c.args[0] for c in g.command.call_args_list],
                         [f'pointer {fg.SCENARIO_INTRO} 161 304 0', f'pointer {fg.EDITORS} 0 0 0'])

    def test_scenario_intro_pages_leave_start_game_before_every_capture(self):
        g = Mock()
        g.verdict.return_value = 'pointer-moved'
        g.pointer_at = (851, 728)  # editor checkbox and Scenario Intro Start Game
        g.raw.return_value = 'window 1024 768'
        positions = []

        def move(command):
            g.pointer_at = tuple(map(int, command.split()[2:4]))
            return 7

        g.command.side_effect = move
        with patch.object(fg, 'press'), patch.object(fg.time, 'sleep'), \
                patch.object(fg, 'widget', return_value=(3, {3: dict(rect=(421, 636, 108, 108))})):
            fg.scenario_intro_pages(g, {}, lambda name, form, **kw: positions.append(g.pointer_at))
        self.assertEqual(positions, [(512, 384)] * 4)
        self.assertEqual(g.pointer_at, (851, 728))

    def test_main_menu_uses_key_after_stale_listing(self):
        stale = state(fg.MAIN, 'game_tools')
        stale['iced_top_form'] = fg.EDITORS
        g = game(stale, state(fg.EDITORS, command=7))
        g.state.return_value = state(fg.MAIN, 'single_player', 'game_tools')
        coverage = {}
        with patch.object(fg.time, 'sleep'):
            fg.press(g, coverage, fg.MAIN, 'game_tools', (fg.EDITORS,), 'editors')
        g.command.assert_called_once_with(f'iclick {fg.MAIN} 1')
        self.assertEqual(coverage[str(fg.MAIN)]['clicked'], ['game_tools'])

    def test_unattributed_probe_is_not_used_after_navigation(self):
        stale = state(fg.MAIN, 'game_tools')
        del stale['iced_top_form']
        g = game(stale)
        g.state.return_value = state(fg.MAIN, 'single_player', 'game_tools')
        with patch.object(fg.time, 'sleep'):
            idx, _ = fg.widget(g, fg.MAIN, 'game_tools', 'editors')
        self.assertEqual(idx, 1)

    def test_missing_widget_never_falls_back_to_control_or_pixel(self):
        for form, key in ((fg.MAIN, 'single_player'), (fg.MESSAGE_BOX, 'no'), (fg.IN_GAME_LOAD, 'cancel'),
                          (fg.LOBBY, 'map_size'), (fg.EDITORS, 'scenario_editor')):
            for keys in ((), ('unexpected',)):
                with self.subTest(form=form, keys=keys):
                    g = game(state(form, *keys))
                    with patch.object(fg.time, 'monotonic', side_effect=[0, 61]):
                        with self.assertRaisesRegex(RuntimeError, key):
                            fg.press(g, {}, form, key, (fg.GAME,), 'missing')
                    g.command.assert_not_called()

    def test_rejected_click_does_not_count_for_coverage(self):
        g = game(state(fg.SETTINGS, 'audio_tab'), verdict='rejected')
        coverage = {}
        with self.assertRaisesRegex(RuntimeError, 'rejected'):
            fg.press(g, coverage, fg.SETTINGS, 'audio_tab', (fg.SETTINGS,), 'audio')
        self.assertFalse(coverage)

    def test_dialog_requires_all_keys(self):
        raw = 'modal_dialog mode question\n'
        self.assertNotEqual(fg.modal_dialog_view(raw), 'modal_dialog:question')
        self.assertNotEqual(fg.modal_dialog_view(raw + 'iced 1 no\n'), 'modal_dialog:question')
        self.assertEqual(fg.modal_dialog_view(raw + 'iced 1 no\niced 2 ok\n'), 'modal_dialog:question')

    def test_observer_summary_requires_chat_input_and_no_recipient_probes(self):
        raw = 'chat_input observer 1 radios 0\n'
        self.assertEqual(fg.chat_input_view(raw), 'none')
        self.assertEqual(fg.chat_input_view(raw + 'iced 0 chat_input'), 'chat_input:observer')
        self.assertNotEqual(fg.chat_input_view(raw + 'iced 0 chat_input\niced 1 ally'), 'chat_input:observer')

    def test_map_and_editor_popups_require_live_probes(self):
        self.assertEqual(fg.editor_combo_view('comboopen 2'), 'none')
        self.assertEqual(fg.editor_combo_view('iced 1 esub_players_end_epoch'), 'combo_closed')
        self.assertEqual(fg.editor_combo_view('iced 1 esub_players_end_epoch\niced 4 combo_popup'), 'combo_open')
        self.assertEqual(fg.combo_open_view('comboopen 2'), 'none')
        self.assertEqual(fg.combo_open_view('iced 2 map_size'), 'combo_closed')
        self.assertEqual(fg.combo_open_view('iced 2 map_size\niced 4 combo_popup'), 'combo_open')

    def test_posix_captures_use_probed_buttons_and_only_click_the_world_by_position(self):
        main = state(fg.MAIN, 'single_player', 'game_settings', command=7)
        main['iced'][1]['rect'] = (100, 150, 200, 100)
        settings = state(fg.SETTINGS, 'ok', command=7)
        single = state(fg.SINGLE, 'random_map', command=7)
        lobby = state(fg.LOBBY, 'start_game', command=7)
        hud = state(fg.GAME, command=7)
        hud['telemetry'] = {'ticks': 1, 'map': True}
        g = game(main, main, settings, settings, main, main, single, single, lobby, lobby, hud, hud)
        g.state.return_value = {'telemetry': {'ticks': 0}}
        g.raw.return_value = 'window 800 600'
        with patch.object(fg.time, 'sleep'), patch.object(posix_game, 'pointer', return_value={}) as pointer:
            result = posix_game.ui_captures(g, None, {'captures': {}})
        self.assertEqual(result['result'], 'PASS')
        self.assertEqual([c.args[0] for c in g.command.call_args_list],
                         ['iclick 12 1', 'iclick 5 0', 'iclick 12 0', 'iclick 6 0', 'iclick 26 0'])
        pointer.assert_any_call(g, fg.MAIN, 0.25, 1 / 3)
        clicks = [c.args for c in pointer.call_args_list if c.args[-1] == 'lclick']
        self.assertEqual(clicks, [(g, fg.GAME, 0.44, 0.47, 'lclick')])

    def test_editor_world_pointer_restored_after_players_and_hide_ui(self):
        form = fg.EDITOR_FORMS[0]
        for tab, key, pointer, expected in (
                (4, 'se_tab_triggers', None, '640 480'),
                (1, 'se_tab_elevation', None, '640 480'),
                (3, 'se_tab_units', (851, 728), '851 728')):
            with self.subTest(tab=tab), patch.object(fg.time, 'sleep'):
                g = game(state(form, key), dict(state(form, command=7), editor_tab=tab), state(form, command=7))
                g.state.return_value = dict(window=(1280, 960))
                g.pointer_at = (900, 420)
                fg.editor_tab(g, {}, form, tab, (key,), key, pointer=pointer)
                self.assertEqual([c.args[0] for c in g.command.call_args_list],
                                 [f'iclick {form} 0', f'pointer {form} {expected} 0'])

    def test_editor_tab_records_the_visible_subscreen_button(self):
        form = fg.EDITOR_FORMS[0]
        g = game(state(form, 'esub_tab_map'), dict(state(form, command=7), editor_tab=0))
        g.pointer_at = None
        coverage = {}
        with patch.object(fg.time, 'sleep'):
            fg.editor_tab(g, coverage, form, 0, ('se_tab_map', 'esub_tab_map'), 'Map')
        g.command.assert_called_once_with(f'iclick {form} 0')
        self.assertEqual(coverage['editor']['clicked'], ['esub_tab_map'])

    def test_missing_editor_actions_never_fall_back_to_scripted_events(self):
        form = fg.EDITOR_FORMS[0]
        with patch.object(fg, 'iced_listing', return_value={}), patch.object(fg, 'editor_step') as step:
            for action, args in ((fg.editor_tab, (2, ('se_tab_terrain',))),
                                 (fg.editor_trigger_sub, (3, 'et_tab_objects')),
                                 (fg.editor_trigger_new_entry, ()),
                                 (fg.editor_players_page, (1, 'esub_players_diplomacy')),
                                 (fg.editor_toggle_hide_ui, ())):
                g = game()
                with self.subTest(action=action.__name__), self.assertRaisesRegex(RuntimeError, 'no iced widget'):
                    action(g, {}, form, *args, 'missing')
                g.command.assert_not_called()
            step.assert_not_called()

    def test_editor_click_missing_a_widget_does_not_hit_the_world(self):
        form = fg.EDITOR_FORMS[0]
        g = game(state(form, command=7))
        with self.assertRaisesRegex(RuntimeError, 'no editor widget'):
            fg.pclick(g, form, 22, 35, 'empty')
        g.command.assert_called_once_with(f'pointer {form} 22 35 0')

    def test_hud_uses_iced_buttons(self):
        g = game(state(fg.GAME, 'hud_options'), state(fg.PAUSE, command=7))
        fg.press(g, {}, fg.GAME, 'hud_options', (fg.PAUSE,), 'pause')
        g.command.assert_called_once_with(f'iclick {fg.GAME} 0')

    def test_terrain_tab_receives_click_under_elevation_help_label(self):
        form = fg.EDITOR_FORMS[0]
        st = state(form, command=7)
        st['iced'] = {11: dict(key='se_tab_terrain', rect=(88, 735, 32, 32)),
                      24: dict(key='editor_help_label', rect=(60, 737, 58, 15))}
        g = game(st, st)
        fg.pclick(g, form, 103, 750, 'terrain', settle=0)
        self.assertEqual([c.args[0] for c in g.command.call_args_list],
                         [f'pointer {form} 103 750 0', f'iclick {form} 11'])


if __name__ == '__main__':
    unittest.main()
