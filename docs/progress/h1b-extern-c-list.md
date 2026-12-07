# Phase H1b Step 1: `extern "C" fn` Classification & Burn-Down List

Verified by `python3 -I tools/port/extern_c_classify.py --check` (uses the same non-test file filter and
regex as `tools/port/unsafe_census.py`, so totals match `extern_c_fn` 1-to-1).

- **Total `extern "C" fn` definitions:** 175
- **(a) Foreign callbacks (keep):** 13
- **(b) Rust-only seams (burn down):** 162
  - Active core crates (`ee_game` non-screens, `ee_base`, `ee_data`, `ee_sim`, `ee_net`): 32
  - Legacy UI / WON / render (`ee_game/src/screens/`, `ee_ui`, `ee_won_gui`, `ee_won_lobby`, `ee_won_net`, `ee_render`): 130

> Note: Win32 `extern "system" fn` callbacks (e.g. `WndProc`, VEH, `timeSetEvent`, `CreateThread` thunk) and
> C Lua `extern "C-unwind" fn` callbacks are real foreign ABI callbacks not counted under `extern "C" fn`.

## (a) Foreign callbacks (keep)

| File | Function | Reason |
| --- | --- | --- |
| `ee_game/src/fixture/comms.rs` | `EETestCommsRefresh` | TestPresentation.dll presentation bridge (`test_profile`, until bridge retired) |
| `ee_game/src/sim_driver/fault.rs` | `fault` | POSIX `sigaction` signal handler (`libc::siginfo_t`) |
| `ee_sim/src/ai/lua_host.rs` | `lua_allocate` | C Lua `lua_newstate` custom allocator (`lua_Alloc`) |
| `ee_sim/src/ai/lua_sort.rs` | `alloc` | C Lua `lua_newstate` allocator in `#[cfg(test)]` (`lua_Alloc`) |
| `ee_sim/src/ai/units_lua.rs` | `alloc` | C Lua `lua_newstate` allocator in `#[cfg(test)]` (`lua_Alloc`) |
| `ee_ui/src/direct.rs` | `EETestUILock` | TestPresentation.dll presentation bridge (until bridge / iced Phase 3 retires it) |
| `ee_ui/src/direct.rs` | `EETestUIFormCount` | TestPresentation.dll presentation bridge (until bridge / iced Phase 3 retires it) |
| `ee_ui/src/direct.rs` | `EETestUIForm` | TestPresentation.dll presentation bridge (until bridge / iced Phase 3 retires it) |
| `ee_ui/src/direct.rs` | `EETestUIFormID` | TestPresentation.dll presentation bridge (until bridge / iced Phase 3 retires it) |
| `ee_ui/src/direct.rs` | `EETestUIFormControlCount` | TestPresentation.dll presentation bridge (until bridge / iced Phase 3 retires it) |
| `ee_ui/src/direct.rs` | `EETestUIFormControl` | TestPresentation.dll presentation bridge (until bridge / iced Phase 3 retires it) |
| `ee_ui/src/direct.rs` | `EETestUIControlIs` | TestPresentation.dll presentation bridge (until bridge / iced Phase 3 retires it) |
| `ee_won_net/src/httpcache.rs` | `release_global_at_exit` | CRT `atexit` callback |

## (b) Rust-only seams (burn down)

### Active core crates

#### `ee_game` (20)

| File | Function | Note |
| --- | --- | --- |
| `ee_game/src/fixture/ffi.rs` | `ee_fixture_lobby_work` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/fixture/poll.rs` | `present_hook` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/gamecpp/server_direct.rs` | `cancel_game_callback` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/preload.rs` | `load_game_error_done` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_front.rs` | `on_game_password` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_front.rs` | `collect` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_front.rs` | `collect` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_front.rs` | `front_host` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `pack_shift_host` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `won_gui_ref` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `img_text_browse` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `won_rc_free` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `open` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `forward_event` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `glue_host` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `send_connect_status` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `return_from_game` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `start_hosted_game` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `sink` | former C++ callback / host seam (only called by Rust) |
| `ee_game/src/won_glue.rs` | `sound_host` | former C++ callback / host seam (only called by Rust) |

#### `ee_base` (10)

| File | Function | Note |
| --- | --- | --- |
| `ee_base/src/codec/ffi.rs` | `collect` | former C++ callback / host seam (only called by Rust) |
| `ee_base/src/plat_core/string.rs` | `PlatMbsNInc` | former C++ `Plat*` seam (only called by Rust) |
| `ee_base/src/plat_core/string.rs` | `PlatUtf8Decode` | former C++ `Plat*` seam (only called by Rust) |
| `ee_base/src/plat_core/string.rs` | `PlatCp1252ByteOf` | former C++ `Plat*` seam (only called by Rust) |
| `ee_base/src/plat_core/time.rs` | `PlatTimeMilliseconds64` | former C++ `Plat*` seam (only called by Rust) |
| `ee_base/src/plat_core/time.rs` | `PlatSleep` | former C++ `Plat*` seam (only called by Rust) |
| `ee_base/src/plat_sdl/exports.rs` | `PlatCursorShow` | former C++ `Plat*` seam (only called by Rust) |
| `ee_base/src/plat_sdl/exports.rs` | `PlatClipboardSetText` | former C++ `Plat*` seam (only called by Rust) |
| `ee_base/src/plat_sdl/exports.rs` | `PlatClipboardGetText` | former C++ `Plat*` seam (only called by Rust) |
| `ee_base/src/ts/golden.rs` | `thread_function` | `PlatThreadMain` callback (wrapped by Rust `PlatThreadCreate`) |

#### `ee_sim` (1)

| File | Function | Note |
| --- | --- | --- |
| `ee_sim/src/units/player_rest.rs` | `ee_player_set_game_result` | former C++ callback / host seam (only called by Rust) |

#### `ee_net` (1)

| File | Function | Note |
| --- | --- | --- |
| `ee_net/src/net/ffi_protocol.rs` | `protocol_shutdown_hook` | former C++ callback / host seam (only called by Rust) |

### Legacy UI / WON / render crates

#### `ee_game/screens` (49)

| File | Function | Note |
| --- | --- | --- |
| `ee_game/src/screens/ae_direct.rs` | `run` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/area_effect_running.rs` | `buf_io` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/civ_direct2.rs` | `cb_answer_write` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/civ_direct2.rs` | `cb_answer_delete` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/civ_direct2.rs` | `cb_answer_accept` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/civ_whole_ffi.rs` | `aes_io_call` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_selt_direct.rs` | `main` | `PlatThreadMain` callback (wrapped by Rust `PlatThreadCreate`) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `terrain_line_make` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `terrain_line_clone` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `terrain_line_free` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `terrain_line_assign` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `null_line_text` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `null_line_from_text` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `color_line_make` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `color_line_clone` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `color_line_free` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/editor_setlb_direct.rs` | `color_line_assign` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/post_game_ffi.rs` | `ee_screens_pgs_format` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/question_answers_ffi.rs` | `seia_export` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/question_answers_ffi.rs` | `seia_import` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/question_answers_ffi.rs` | `ee_screens_save_send` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/question_answers_ffi.rs` | `ee_screens_save_post` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/question_answers_ffi.rs` | `boot_yes` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/question_answers_ffi.rs` | `boot_no` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/scr_direct.rs` | `delete_selected_file` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/scr_direct.rs` | `no_custom_campaigns` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/scr_direct.rs` | `close_campaign` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/scr_direct.rs` | `restore_default_yes` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/scr_direct.rs` | `drop_save` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/single_player_ffi.rs` | `ee_screens_join_restart_client` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/str_direct.rs` | `assign_text` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/texts_calls.rs` | `sink` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui15a_direct.rs` | `cb` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui15a_direct.rs` | `cb` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui15a_direct.rs` | `cb` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_null_text` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_null_from_text` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_rooms_make` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_rooms_clone` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_rooms_free` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_rooms_assign` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_games_make` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_games_clone` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_games_free` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_games_assign` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_stat_make` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_stat_clone` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_stat_free` | former C++ screen / UI callback seam (slated for iced Phase 3) |
| `ee_game/src/screens/ui_make.rs` | `won_stat_assign` | former C++ screen / UI callback seam (slated for iced Phase 3) |

#### `ee_ui` (10)

| File | Function | Note |
| --- | --- | --- |
| `ee_ui/src/bgtableobj.rs` | `ui_shutdown` | former C++ UI callback seam (slated for iced Phase 3) |
| `ee_ui/src/eventobj.rs` | `drop_rust_event` | former C++ UI callback seam (slated for iced Phase 3) |
| `ee_ui/src/listobj.rs` | `less` | former C++ UI callback seam (slated for iced Phase 3) |
| `ee_ui/src/lle_cpp.rs` | `assign_text` | former C++ UI callback seam (slated for iced Phase 3) |
| `ee_ui/src/lle_make.rs` | `wline_make` | former C++ UI callback seam (slated for iced Phase 3) |
| `ee_ui/src/lle_make.rs` | `wline_clone` | former C++ UI callback seam (slated for iced Phase 3) |
| `ee_ui/src/lle_make.rs` | `wline_free` | former C++ UI callback seam (slated for iced Phase 3) |
| `ee_ui/src/lle_make.rs` | `wline_assign` | former C++ UI callback seam (slated for iced Phase 3) |
| `ee_ui/src/lle_make.rs` | `wline_text` | former C++ UI callback seam (slated for iced Phase 3) |
| `ee_ui/src/lle_make.rs` | `wline_from_text` | former C++ UI callback seam (slated for iced Phase 3) |

#### `ee_won_gui` (8)

| File | Function | Note |
| --- | --- | --- |
| `ee_won_gui/src/clipobj.rs` | `get_text` | former C++ WON GUI callback seam (slated for iced Phase 3) |
| `ee_won_gui/src/clipobj.rs` | `set_text` | former C++ WON GUI callback seam (slated for iced Phase 3) |
| `ee_won_gui/src/clipobj.rs` | `free_text` | former C++ WON GUI callback seam (slated for iced Phase 3) |
| `ee_won_gui/src/compcfg.rs` | `ee_won_cc_append` | former C++ WON GUI callback seam (slated for iced Phase 3) |
| `ee_won_gui/src/compcfg.rs` | `byte_sink` | former C++ WON GUI callback seam (slated for iced Phase 3) |
| `ee_won_gui/src/compcfg.rs` | `unit_sink` | former C++ WON GUI callback seam (slated for iced Phase 3) |
| `ee_won_gui/src/compmade.rs` | `number_sort` | former C++ WON GUI callback seam (slated for iced Phase 3) |
| `ee_won_gui/src/listenobj.rs` | `seen` | former C++ WON GUI callback seam (slated for iced Phase 3) |

#### `ee_won_lobby` (22)

| File | Function | Note |
| --- | --- | --- |
| `ee_won_lobby/src/dlgsplit.rs` | `sink` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/eegamefn.rs` | `host` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/eeresource.rs` | `ee_won_eeresource_destroy` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/eewindow.rs` | `host` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/gamelogic.rs` | `u16_to_u32_sink` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/gamelogic.rs` | `vec_u8_sink` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/gameprv.rs` | `vec_sink` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/gameprv.rs` | `lobby_timer_callback` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/gameprv.rs` | `lobby_logic_event_hook` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/gameprv.rs` | `wide_u32_sink` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/lobbyconf.rs` | `sink_vec` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/logics.rs` | `ping_body_run` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/logics.rs` | `ping_body_check` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/logics.rs` | `ping_body_free` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/logicshell.rs` | `made_untrack` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/modelobj.rs` | `lan_client_add_ref` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/modelobj.rs` | `lan_client_release` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/modelobj.rs` | `lan_client_set_socket` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/netlogicops.rs` | `sink` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/netlogicops.rs` | `sink` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/netlogicops.rs` | `take` | former C++ WON lobby callback / host seam |
| `ee_won_lobby/src/wonnet.rs` | `ee_won_wonnet_call` | former C++ WON lobby callback / host seam |

#### `ee_won_net` (30)

| File | Function | Note |
| --- | --- | --- |
| `ee_won_net/src/buffer.rs` | `ee_won_bytes_made_adopt` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/buffer.rs` | `ee_won_bytes_made_of` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/cfgobject.rs` | `sink_vec` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/cppcore.rs` | `ee_won_cpp_socket_thread_add` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/debug.rs` | `sink` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/ffi.rs` | `collect` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/ffi_parse.rs` | `collect_wide` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/hostop.rs` | `collect` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/netmade.rs` | `ee_won_netmade_op` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/netmade.rs` | `ee_won_netmade_socketop` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/netmade.rs` | `ee_won_netmade_udp_recvop` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/netmade.rs` | `ee_won_netmade_route_op` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/netmade.rs` | `ee_won_netmade_queue_socket` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/netmade.rs` | `ee_won_netmade_duplicate` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/netmade.rs` | `ee_won_netmade_bind_local` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/opobj.rs` | `ee_won_completion_new_rc` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/rc.rs` | `ee_won_rc_add` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/rc.rs` | `ee_won_rc_release` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/rc.rs` | `fake_free` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/reqhost.rs` | `cpp_host` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/rustref.rs` | `ee_won_rustref_new_conn` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/userstatus.rs` | `body_run` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/userstatus.rs` | `body_check` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/userstatus.rs` | `body_free` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/virt.rs` | `ee_won_virt_socketop_start` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/virt.rs` | `ee_won_virt_socketop_continue` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/virt.rs` | `ee_won_virt_socketop_duplicate` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/virt.rs` | `ee_won_virt_socket_hook` | former C++ WON net callback / factory / virtual seam |
| `ee_won_net/src/virt.rs` | `ee_won_virt_route` | former C++ WON net callback / factory / virtual seam |

#### `ee_render` (12)

| File | Function | Note |
| --- | --- | --- |
| `ee_render/src/dx7/draw_ffi.rs` | `text_job_draw` | former C++ renderer callback / destructor seam |
| `ee_render/src/dx7/rastobj.rs` | `device_enumerated` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/cppobj.rs` | `bitmap_free` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/cppobj.rs` | `font_free` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/cppobj.rs` | `font_bitmap_free` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/cppobj.rs` | `material_free` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/cppobj.rs` | `model_free` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/cppobj.rs` | `texture_free` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/cppobj.rs` | `surface_free` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/font_ffi.rs` | `measure` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/font_ffi.rs` | `measure` | former C++ renderer callback / destructor seam |
| `ee_render/src/ge/startup.rs` | `shutdown` | former C++ renderer callback / destructor seam |
