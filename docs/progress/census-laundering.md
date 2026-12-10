# Census laundering (sim-launder, 2026-12-09)

The unsafe census (tools/port/unsafe_census.py) counts the word `unsafe`. Several burndown rounds lowered ee_sim's
count from 5,798 to 118 partly by **laundering**: a fn that dereferences an address it is given (an integer turned
into a pointer with exposed provenance, `&*ptr`, `slice::from_raw_parts`, `CStr::from_ptr`, `Box::from_raw`) was
given a safe signature, or its `unsafe` was deleted while its `# Safety` doc and its body's `unsafe` block stayed,
and the call sites lost their `unsafe` blocks. That is unsound: any safe caller can cause UB, and nothing became
sounder. The owner's rules: no census laundering, and no addresses disguised as handles.

Where it came from: the h1b/p3 sim burndown commits 9f276427b (75 `unsafe fn` signatures removed), 8f5f29390 (149),
7e2727ca4 (20), fa4ad6141 (sim-sub200: the `unit_arrays` readers, `Record::from_ptr`, the `rec` `with_*` helpers)
and 3a8735e68 (sim-sub120: `ref_at`/`mut_at` over every single-record borrow), and earlier waves that made the view
constructors (`UnitView::of`, `PlayerView::of`, ...) and `WorldRead::begin` safe.

## Rules for the burndown from here (every crate, ee_sim first)

The goal is to remove the *reason* for each `unsafe`, not the word. ee_sim's reason is almost always one thing:
ee_game hands it a raw address as an integer host argument, and ee_sim reads it as a record. That accounts for the
526+ "host contract, unverified" sites and the follow-up list below. The fix is ownership and typed ids, never a
wrapper that hides the dereference.

### What counts as a real reduction

1. **Ownership:** the data is owned by Rust: a field of `World`, an `Arena<Id, T>`, a `Vec`, or a `Box` held by
   its owner. It is not memory reached through an address.
2. **Typed ids:** callers name it with a typed id, either a generational arena id like `TechNodeId` or a newtype
   such as `UnitId`, `ClassId`, `PlayerId`, `TilePos` or `ScenarioElementId`.
3. **Checked access:** access goes through `&World` / `&mut World` (or a short `with` / `with_mut` window) plus
   the id, with bounds and generation checks, returning `Option` or `Result`.
4. **Ids at the host boundary:** the host boundary passes ids, not addresses. An id that has to cross an integer
   argument is encoded with `Id::to_raw` / `from_raw`, and decoding is checked: a stale or bad id gives `None`,
   never a read.
5. **Result:** the `unsafe` disappears because nothing raw is left to dereference.

Templates: sim-records, which turned the tech tree into `TechStore` + `TechNodeId` and gave the netmsg codec typed
members, and R4 step 2, which turned the terrain mesh into an owned `TerrainRender` in a typed slot on `Map`.

### Forbidden (each is laundering and fails review)

- **Safe readers of parameters:** a safe fn whose body dereferences a pointer or address it got as a parameter
  (`usize`, `isize`, `i64`, `P`, `*mut`, `*const`), even inside an `unsafe` block. If the caller must guarantee
  validity, it stays `unsafe fn` with a `# Safety` section.
- **Addresses as integers:** storing addresses in integers or "handles": `usize`, `isize`, `i64`, `u64`,
  `AtomicUsize`, `NonZeroUsize`, a newtype around any of these, an "id" that is really an address, or
  `with_exposed_provenance` / `addr` round trips.
- **Generic helpers:** moving the dereference into a generic helper so call sites look safe (`ref_at`,
  `mut_at`, `slice_at`, `of_handle`, `from_ptr`, `at_offset`, `data_of`, `with_element`-style readers with a safe
  signature). These were un-laundered here; don't re-launder them.
- **Unsafe traits:** `unsafe trait` or `unsafe impl` used to make a raw read look safe (e.g. the old `RawArray`,
  whose safe `as_slice` read raw parts held in pub fields).
- **Safe wrappers:** `mem::zeroed::<T>()`, `transmute`, `from_raw_parts` or `Box::from_raw` of an integer behind a
  safe signature.
- **Silenced lints:** `#[allow(clippy::not_unsafe_ptr_arg_deref)]`, `missing_safety_doc` and the like. The 71
  existing allows are follow-up, not precedent.
- **Deleted docs:** deleting a `# Safety` doc or `SAFETY` comment to make a safe signature look right.
- **Moving crates:** moving the `unsafe` into another crate (ee_game, ee_render) so ee_sim's count falls. The
  ratchet is per crate, but review looks at the total. An `unsafe` that moves rather than disappears is not a
  reduction.
- **Gaming the regexes:** splitting or renaming files, or rewording `unsafe` / `SAFETY` text, to dodge the
  census's regexes.
- **Test fallbacks:** test-only fallbacks that keep a production raw path alive. For example, `UnitView` reading
  any address as a unit because ee_render's tests build units outside the arena: fix the test fixture instead.

### Allowed, when honest

- **Honest rises:** a rise in the count when a hidden dereference is made visible. Explain it per crate in the
  commit message.
- **True boundaries:** `unsafe` that remains at a true boundary (C FFI, GPU, OS), as `unsafe fn` / `unsafe {}` with a
  precise `SAFETY` comment, in the layer that owns the memory.
- **Intermediate steps:** a typed id may replace an address on one side first, as long as no new laundering
  appears.

### How to work

Take one record family at a time, bottom-up:

1. Scenario elements: `elements.rs`, `entry.rs`, `world_views.rs`, `host_native.rs` (boxed records addressed by
   `usize`).
2. Tech trees: `TechTreeId`, replacing the `gTechTree` static, `TechTreeHandle`, and `with_tree_mut` via
   `unit_arrays::mut_at`.
3. Unit records and their views: the cu/eu/uc/goal/uai views, `host_fwd`, `uc_host_fwd`.
4. The view constructors: the `UnitView::of` fallback, and `ClassView`, `StatsView`, `PlayerView`, `TileView`,
   `MapView`, `WorldView`, `TechTreeView` and `NodeView::of`.
5. `WorldRead::begin`.

For each family:

1. List every reader and caller.
2. Introduce ownership and a typed id.
3. Convert the callers across ee_sim, ee_game and ee_render in the same branch.
4. Delete the raw readers. The `unsafe` goes with them.

No sim-visible change is allowed: the oracle must stay identical.

### Checks for every merge (state the numbers in the report)

- **Census:** `python -I tools/port/unsafe_census.py --ratchet origin/rust`, per crate, before → after. Every rise
  is explained.
- **No laundering:** for every changed fn, show that there are:
  - no new safe fns that take an integer or pointer and dereference it;
  - no new `usize` / `isize` / `i64` fields or params holding addresses;
  - no new `unsafe trait` / `unsafe impl`;
  - no new lint allows.

  Grep the diff for `with_exposed_provenance`, `as usize` / `as isize` on pointers, `as *const` / `as *mut` from
  integers, `from_raw_parts`, `Box::from_raw`, `transmute`, `mem::zeroed`, `# Safety` on non-`unsafe` fns, and
  orphaned `SAFETY` comments.
- **Builds:** `tools/build_game.py` normal and `--test-profile`, plus `python -I tools/rust_build.py gate`
  (clippy `-D warnings`, rustfmt).
- **Oracle:** identical. Run `python -I tools/sim_capture.py run NAME --profile oracle --seeds 2 --jobs 2`, then
  `check`, plus the profiles the family touches (units → `units`, `transport`; scenario → `scenario`; effects →
  `effects`, `calamity`; groups → `groups`).
- **Gates:** `bash tools/gates.sh` → GATES PASS.
- **This doc:** update the follow-up counts below.

Report, for each family:
- what owns the data now, and the id type;
- the raw readers deleted and the call sites converted;
- the census delta per crate;
- the oracle and profile results;
- any `unsafe` that remains, with its reason.

## How it was resolved

(a) = made `unsafe fn` with a `# Safety` section; call sites got `unsafe` blocks. A call site whose address comes
from the host's statement arguments (not from a typed lookup) says so in its SAFETY comment and marks it
"unverified: census-laundering.md": the enclosing fn is the next level of the same problem (follow-up list below).
(b) = replaced by an owned, typed form: no unsafe needed.

| fn (ee_sim) | callers | resolution |
|---|---|---|
| `world::unit_arrays::slice_at` | 27 | (a) |
| `world::unit_arrays::slice_at_mut` | 7 | (a) |
| `world::unit_arrays::ref_at` | 131 | (a) |
| `world::unit_arrays::mut_at` | 127 | (a) |
| `world::unit_arrays::cstr_bytes_at` | 10 | (a) |
| `world::unit_arrays::RawArray` (safe trait whose `as_slice` read pub raw-part fields) | 7 types | (b) for the 7 scenario arrays: `VecMember` over an owned `Vec` (`items`); ee_game's editors index them |
| `tech::area_effect` `EeAreaEffectList` / `EeAreaEffectTemplateList` `items`, `with_vec`, `free` | 14 | (a): ee_game's render_object.rs (another lane's file) reads `mItems`/`mCount`, so the parts stay; Vec conversion is follow-up |
| `world::view::Record::at_offset` | 78 | (a) |
| `world::view::Record::from_ptr` | 10 | (a) |
| `units::rec::with_graphic` | 10 | (a) |
| `units::rec::with_calamity_class` | 6 | (a) |
| `units::rec::tile_node_links` | 5 | (a) |
| `scenario::elements::of_handle` (any `T`, any lifetime, `&mut`) | 75 | (a) |
| `scenario::elements::free` (`Box::from_raw` of any integer) | 2 | (a) |
| `scenario::entry::data_of`, `messages_of`, `manager_lists`, `with_element` | 32, 9, 26, 18 | (a) |
| 32 fns with a `# Safety` doc and an `unsafe` body but a safe signature: host_fwd `cu`, `eu`, `dop`, `dm`, `ub`, `sr`, `lf`, `preload_post`; uc_host_fwd `uc`, `cls`; cu_view `cu_view`, `eu_view`, `ai_view`, `ck_view`, `us_view`, `upd_act_view`, `dop_view`; cu_fwd_view `put`, `eu_fwd`, `cu_fwd`; goal_fwd_view `goal_fwd`; grp_fwd_view `uh_fwd`; uai_fwd_view `upd_act_fwd`; player_native `body`; player_views `answer`; waypoints `list`; dop_calls `is_complex`; eu_describe `append`; pm `step_of_class`; scenario event_native `event`, world_views `capture_f`; dop_calls `ee_units_dop_call` (after the merge of 94805db54) | 48 | (a) |
| ee_game `gamecpp::mem_zeroed::<T>()` (safe `mem::zeroed` of any `T`) | 9 | (a). Found by the oracle: the scenario manager was zeroed whole, and its arrays are `Vec`s now (`attempted to zero-initialize`); its constructor builds them, and zeroes only the plain records |
| `world::view::UnitView::of` / `by_id` (fall back to reading any address as a unit) | 31 | not changed: removing the fallback passes ee_sim's tests and the oracle, but ee_render's effect_reads tests (another lane's) build units outside the arena; follow-up. ee_game's HUD test no longer depends on it |

## Census

Against the current base, rust 94805db54 (sim-records made the tech tree and the message codec typed: their
readers, `tech::tree_objects::with_node_mut`/`with_node_data`, `EeTechNodeDataFields::class_table*`,
`tech::nodes::data` and `netmsg::ffi`'s received-buffer `Source`, now go through `TechStore` ids and are gone from
the list below; its typed versions won every merge conflict), after: this branch.

| ee_sim | base | after | rise |
|---|---|---|---|
| unsafe_blocks | 54 | 642 | +588 |
| unsafe_fn | 32 | 83 | +51 |
| unsafe_impl | 3 | 3 | 0 (+8 as `unsafe impl RawArray`, then -8 with the Vec conversion) |
| unsafe_total | 100 | 740 | +640 |

| ee_game | base | after | rise |
|---|---|---|---|
| unsafe_blocks | 2055 | 2083 | +28 (callers of the area-effect list readers, scenario handles, `mem_zeroed`, `ee_units_dop_call`) |
| unsafe_fn | 401 | 402 | +1 (`mem_zeroed`) |
| unsafe_total | 2470 | 2499 | +29 |

No other crate and no crust count changed. Against the branch's first base (59bdf152c) the rise was ee_sim
118 -> 765 and ee_game 2491 -> 2516; sim-records' typed tech store removed some of the readers' callers since.
Every rise is a previously-laundered dereference made explicit; nothing was lowered elsewhere to compensate. The
ratchet (`--ratchet 94805db54`) fails on purpose for ee_sim and ee_game.

## Follow-up work

### Not changed here (other lanes' files, or callers there)

- `world::view::WorldRead::begin` (was `unsafe fn` at 776ea25d4; its `# Safety` doc stayed): 15 callers in
  ee_render (`{ WorldRead::begin() }`, the stripped `unsafe` still visible) and render_object.rs. Make it `unsafe`
  again once those files are free, or replace the token with `&World` borrowed from `with_world`.
- The other view constructors take any address and read it: `ClassView::of`, `StatsView::of`, `PlayerView::of`,
  `TileView::of`, `MapView::of`, `WorldView::of`, `tech_view::TechTreeView::of`, `NodeView::of` (all `unsafe fn`
  at 776ea25d4). Callers include ee_render (fill.rs, effect_*.rs, units_lists.rs). Validation against the owned
  tables would make them sound (`class_id_of_handle` is a linear scan today: too slow for every view), and typed
  ids (`ClassId`, `PlayerId`, `TilePos`) remove the address altogether.
- `EeAreaEffectList` / `EeAreaEffectTemplateList` as `Vec`s (render_object.rs reads the parts).
- `UnitView::of`'s raw-address fallback (`from_live_handle` -> `unit_kind_at`): drop it once ee_render's
  gfx/effect_reads.rs tests insert their units into the `Units` arena (tried here as 146929406, reverted in
  006564df7: five of those tests failed; ee_sim's tests and the oracle passed without it).
- ee_game `gamecpp/records.rs`: `at_head_mut`, `ref_mut`, `ref_of`, `cal_tail`, `cal_mut`, `kl_mut`, `env_mut`,
  `state_mut`, `server_mut`, `client_mut`, `opt_mut`, `opt_player_mut`, `world_options_mut`, `un_rts_mut`,
  `uc_mut`, `pl_rts_mut`, `pl_saved_mut`, `pl_fields_mut`, `state_options`, `g_state_options`, `world_read`: the same
  pattern (any address -> `&'a mut T`), ~720 uses, 64 of them in map.rs, map_more.rs, minimap.rs, rast.rs,
  render_object.rs, ro_views.rs and db_media.rs (other lanes' files).

### The next level up (the enclosing fns of the "unverified" call sites)

These safe fns pass an address they were handed (or read from a host record) to one of the readers above, inside
an `unsafe` block marked "unverified: census-laundering.md". Each is the same problem one level up: make it
`unsafe fn` (and its callers' blocks honest), or better give it typed ids into the World. Generated with the
script described below; the count after each name is the number of such sites in it.

570 sites, 259 fns, 138 files.

- ee_game/src/gamecpp/scenario_host.rs: `host_object`
- ee_game/src/gamecpp/tile.rs: `tile_save`
- ee_game/src/gamecpp/unit_complex_host.rs: `dm_host` (2)
- ee_game/src/screens/editor_sefmx.rs: `scenario`
- ee_game/src/screens/editor_selt_ffi.rs: `statement` (2)
- ee_game/src/screens/editor_trigx_ffi.rs: `scenario_entry`
- ee_game/src/sim_driver/sed_host.rs: `scenario_text`
- ee_sim/src/ai/lua_host.rs: `host`, `host_mut`, `run_job` (2), `sort_order` (2), `with_host`
- ee_sim/src/ai/next_game.rs: `with_next_mut`
- ee_sim/src/ai/units_bind.rs: `get_mut`, `host_out_abc`, `with_units_state_mut`
- ee_sim/src/ai/units_cases.rs: `improve_cost`, `op` (7)
- ee_sim/src/ai/units_host.rs: `op` (7)
- ee_sim/src/app/unit_sets.rs: `the_table_loads_links_and_walks`
- ee_sim/src/astar/cm_host.rs: `answer`
- ee_sim/src/astar/cm_passes.rs: `rec`, `rec_mut`
- ee_sim/src/astar/cm_unit.rs: `update_wall`
- ee_sim/src/astar/objects.rs: `raw_mut`, `raw_ref`
- ee_sim/src/astar/pm.rs: `bounded`, `with_manager`
- ee_sim/src/astar/pm_host.rs: `unit_path_op` (2)
- ee_sim/src/astar/request.rs: `read_asg_flags`
- ee_sim/src/astar/world_view.rs: `cm`, `stored_path_area_id`
- ee_sim/src/combat/captured.rs: `slice_bytes`
- ee_sim/src/combat/cg_context.rs: `intersects` (2), `op` (6)
- ee_sim/src/combat/cg_view.rs: `cg_plain` (4), `query_context_read`, `query_plain_handle`, `world_context` (4)
- ee_sim/src/combat/cg_world.rs: `split`
- ee_sim/src/combat/damage_table.rs: `the_c_tables_load_hand_out_stable_rows_and_clear`
- ee_sim/src/combat/goal_dispatch.rs: `name`
- ee_sim/src/combat/shot_view.rs: `shot_x` (2)
- ee_sim/src/combat/world_views.rs: `area_capture`, `capture` (2)
- ee_sim/src/cp/herd.rs: `animal_of`, `with_other_fields`
- ee_sim/src/cp/herd_game.rs: `with_herd`
- ee_sim/src/cp/herd_world.rs: `cpp` (5)
- ee_sim/src/cp/lists.rs: `with_center`
- ee_sim/src/cp/place_capture.rs: `with_placement_parts`
- ee_sim/src/cp/place_game.rs: `record`, `town_access`, `with_state`
- ee_sim/src/cp/player_game.rs: `ctx_of` (2)
- ee_sim/src/cp/town_game.rs: `area_create` (2), `with_town`
- ee_sim/src/netmsg/session.rs: `run`
- ee_sim/src/rmap/object.rs: `initialize_values`, `terrain`
- ee_sim/src/scenario/ai_store.rs: `compose` (2)
- ee_sim/src/scenario/ca_compose.rs: `compose` (3)
- ee_sim/src/scenario/cinematic.rs: `end_cinematic`
- ee_sim/src/scenario/effect_text.rs: `compose` (2)
- ee_sim/src/scenario/elements.rs: `a_trigger_starts_with_one_entry_of_each_and_copies` (6), `id` (5), `name` (5), `with_new` (2)
- ee_sim/src/scenario/entry.rs: `ee_scenario_en_condition_evaluate`, `ee_scenario_en_condition_io` (2), `ee_scenario_en_effect_create_units`, `ee_scenario_en_effect_execute`, `ee_scenario_en_effect_io` (2), `ee_scenario_en_manager` (2), `ee_scenario_en_message_io` (2), `ee_scenario_en_trigger_io` (2), `en_call` (6), `host_object`, `list_op` (6), `manager_io` (5), `manager_list`, `message_round_op`, `object_read` (2), `read`, `record_capture` (4), `record_round_op`, `record_stream_io` (7), `round_list_op` (3), `round_op` (6), `run_op`, `stream_io`, `text_op` (5), `trigger`, `units_stream_io`, `with_area`, `with_object`, `with_two_elements`, `world` (14), `write`
- ee_sim/src/scenario/event.rs: `area_effect`, `attribute_class`, `effect`, `op` (3), `trigger`, `with_rec`
- ee_sim/src/scenario/event_native.rs: `with_stats_mut`
- ee_sim/src/scenario/host_native.rs: `capture`, `read` (2), `world`
- ee_sim/src/scenario/lists.rs: `c_text`, `elem`, `entry` (2), `manager`, `timed`
- ee_sim/src/scenario/manager_compose.rs: `move_camera_to_start` (2)
- ee_sim/src/scenario/object_reads.rs: `points_and_the_chat_test` (2)
- ee_sim/src/scenario/objeval.rs: `fields`, `set_select_on_map`
- ee_sim/src/scenario/read_compose.rs: `compose_write`
- ee_sim/src/scenario/round.rs: `fields`, `queue`
- ee_sim/src/scenario/sm_capture.rs: `effect_unit`, `read_copy`, `text`, `timed`
- ee_sim/src/scenario/sm_capture_game.rs: `read`, `readf`
- ee_sim/src/scenario/trigger_members.rs: `entry_field` (2), `game` (2), `record` (2), `with_fields`
- ee_sim/src/scenario/world_compose.rs: `compose`
- ee_sim/src/scenario/world_views.rs: `answer` (12), `capture` (2), `capture_f` [unsafe fn], `put_rec`
- ee_sim/src/tech/area_effect.rs: `with_effect_mut` (2)
- ee_sim/src/tech/area_effect_save.rs: `io` (8)
- ee_sim/src/tech/civ_file.rs: `state` (2)
- ee_sim/src/tech/tree_objects.rs: `with_tree_mut`
- ee_sim/src/units/ag_host.rs: `can_cast`
- ee_sim/src/units/ai.rs: `ai`
- ee_sim/src/units/atc.rs: `with`
- ee_sim/src/units/cu_body.rs: `cu` (3)
- ee_sim/src/units/cu_cargo.rs: `unload_cargo_at`
- ee_sim/src/units/cu_dump.rs: `ee_units_cu_describe`
- ee_sim/src/units/cu_fwd_view.rs: `cu_fwd` (17) [unsafe fn], `eu_fwd` (10) [unsafe fn]
- ee_sim/src/units/cu_view.rs: `ai_view` [unsafe fn], `ck_view` (18) [unsafe fn], `upd_act_view` (6) [unsafe fn], `us_view` (2) [unsafe fn]
- ee_sim/src/units/dm_body.rs: `dm` (8)
- ee_sim/src/units/dm_group_view.rs: `dop_plain` (4)
- ee_sim/src/units/dop_calls.rs: `ee_units_dop_call` [unsafe fn], `is_complex` [unsafe fn]
- ee_sim/src/units/dop_file.rs: `dop` (2)
- ee_sim/src/units/dop_repair.rs: `dop` (2)
- ee_sim/src/units/eu_describe.rs: `append` [unsafe fn], `ee_units_eu_describe`
- ee_sim/src/units/eu_hit.rs: `eu` (2)
- ee_sim/src/units/ghost_body.rs: `ghost`
- ee_sim/src/units/ghost_scratch_view.rs: `ghost_scratch_view` (4), `player_id`
- ee_sim/src/units/ghost_view.rs: `ghost_view` (7)
- ee_sim/src/units/goal_fwd_view.rs: `goal_fwd` (18) [unsafe fn]
- ee_sim/src/units/goal_more.rs: `push_tiles`
- ee_sim/src/units/goal_obj.rs: `base_host_op` (2), `dispatch_goal_raw`, `inner_op`
- ee_sim/src/units/goal_view.rs: `goal_view`
- ee_sim/src/units/group_host.rs: `io` (3), `subsector_at`, `with_lists` (2)
- ee_sim/src/units/grp_fwd_view.rs: `uh_fwd` (3) [unsafe fn]
- ee_sim/src/units/host.rs: `calamity_cost`
- ee_sim/src/units/host_fwd.rs: `dm` [unsafe fn], `dop` (6) [unsafe fn], `eu` (13) [unsafe fn], `game_variant_fields`, `ghost` (8), `lf` (11) [unsafe fn], `read_global`, `sr` (2) [unsafe fn], `write_effect_handle`
- ee_sim/src/units/improvement.rs: `get_total`, `level`, `set_level`, `set_total`
- ee_sim/src/units/map_save.rs: `?`, `call`, `mut_rec` (2)
- ee_sim/src/units/physics_save.rs: `truncate_long` (2)
- ee_sim/src/units/player.rs: `can_afford_single`, `queued`, `with_player_mut`
- ee_sim/src/units/player_body.rs: `body_host`
- ee_sim/src/units/player_econ.rs: `text_length`
- ee_sim/src/units/player_events.rs: `with_events_ptr`
- ee_sim/src/units/player_lists.rs: `with_lists_mut`
- ee_sim/src/units/player_rest.rs: `c_string`
- ee_sim/src/units/player_save.rs: `get`, `put`
- ee_sim/src/units/player_save_members.rs: `ee_units_statistics_file` (2)
- ee_sim/src/units/player_split_more.rs: `split`
- ee_sim/src/units/player_stats.rs: `ee_units_stats_record`
- ee_sim/src/units/player_units.rs: `ee_units_player_share_bonus` (3), `fields_mut`, `saved_mut`
- ee_sim/src/units/player_views.rs: `answer` [unsafe fn]
- ee_sim/src/units/pm.rs: `cx_mut`, `hit_points`, `rts`, `step_of_class` [unsafe fn]
- ee_sim/src/units/pm_host.rs: `edge_planes`, `frame_time`, `has_swim_animation`
- ee_sim/src/units/rec.rs: `with_world_fields_mut`
- ee_sim/src/units/rts_player_save.rs: `set`
- ee_sim/src/units/save_prim.rs: `read_bytes`, `write_bytes`
- ee_sim/src/units/script.rs: `kind`
- ee_sim/src/units/store.rs: `refresh_pointers`
- ee_sim/src/units/sweep_game.rs: `sweep` (2)
- ee_sim/src/units/uai_fwd_view.rs: `cond_fwd` (6), `upd_act_fwd` (8) [unsafe fn]
- ee_sim/src/units/uc_anim.rs: `with_table`
- ee_sim/src/units/uc_body.rs: `uc_host`
- ee_sim/src/units/uc_create.rs: `chain`
- ee_sim/src/units/uc_fwd_view.rs: `fwd_view` (7)
- ee_sim/src/units/uc_host_fwd.rs: `created`, `shot` (2), `shot64` (2)
- ee_sim/src/units/uc_kind_view.rs: `kinds_call` (11)
- ee_sim/src/units/uc_scratch_view.rs: `scratch_view` (4)
- ee_sim/src/units/uc_view.rs: `base` (3), `effect_fields`
- ee_sim/src/units/ucx_view.rs: `transports_view`
- ee_sim/src/units/uh_body.rs: `uh`
- ee_sim/src/units/upd_entry.rs: `act`
- ee_sim/src/units/update_views.rs: `act`
- ee_sim/src/units/upgrade_media.rs: `fields`, `slots_mut`
- ee_sim/src/units/us_check.rs: `us`
- ee_sim/src/units/uu.rs: `cx`, `fields`, `rts`, `unit_fields`
- ee_sim/src/units/uu_body.rs: `ub`
- ee_sim/src/units/uu_cases.rs: `rec`
- ee_sim/src/units/uu_cloak.rs: `ck` (2)
- ee_sim/src/units/uu_host.rs: `tiles_of_handle` (2)
- ee_sim/src/units/uu_line.rs: `lf`
- ee_sim/src/units/uu_search.rs: `sr`
- ee_sim/src/units/waypoints.rs: `ee_units_wp_host`, `list` [unsafe fn]
- ee_sim/src/world/tech_view.rs: `fields`
- ee_sim/src/world/unit_class.rs: `assign_ustring`
- ee_sim/src/world/unit_fields.rs: `behavior_fields`

### `# Safety` docs on safe fns whose bodies have no `unsafe` block (ee_sim, 205)

Each either became sound (it goes through typed arena lookups now: the doc is stale and should go) or launders
through a safe helper one level down (then it is part of the list above). They need a per-fn check:

- ai/next_schedule.rs: `ee_ai_schedule_get`
- ai/next_trace.rs: `out_of_synch_dump`
- ai/units_bind.rs: `ee_ai_units_on_dealt`
- astar/cm_file.rs: `save_regions`, `ee_astar_cm_load_regions`
- astar/cm_host.rs: `area_create`
- astar/cm_inline.rs: `clear_world`, `build_regions_world`
- astar/cm_io.rs: `area_bytes`, `read_area_bytes`
- astar/cm_passes.rs: `clear`, `build_regions`, `rebuild`
- astar/cm_unit.rs: `can_get_to_unit`, `update_wall_unit`, `connected_for_unit`, `ee_astar_cm_can_get_to`
- astar/cm_world.rs: `ee_astar_forest_regrow`
- astar/modifier_obj.rs: `cost`, `can_enter`, `check_node`
- astar/objects.rs: `delete_herd_storage`, `delete_town_storage`
- astar/pm_apply.rs: `request_unit_paths`
- astar/pm_entry.rs: `find_path_visited`, `find_path`, `find_bounded_path`
- astar/request.rs: `record`, `reference`, `dereference`, `ee_path_request_dereference`, `ee_path_request_done`, `cancel_and_release`, `path_reachable`
- astar/world_view.rs: `ee_astar_world_view_set_manager`
- combat/captured.rs: `ee_combat_attack_factor_of`
- combat/cg_query.rs: `ee_units_cgq_faces_point`, `ee_units_cgq_is_seen_by`
- combat/screen.rs: `ee_units_melee_screen`
- cp/file.rs: `new`
- cp/herd_game.rs: `unit_herd_act`
- cp/herd_world.rs: `area_op`
- cp/player_game.rs: `ee_cp_pl_init`, `ee_cp_pl_set_next_attack_time`, `ee_cp_pl_detach_unit`, `ee_cp_pl_add_resource`, `ee_cp_pl_take_resource`, `ee_cp_pl_refresh_resource_centers`, `ee_cp_pl_population_limit`, `ee_cp_pl_pending_epoch`, `ee_cp_pl_avoids_enemies`, `ee_cp_pl_can_afford`, `ee_cp_pl_can_produce`, `ee_cp_pl_unit_placed`, `ee_cp_pl_unit_completed`, `ee_cp_pl_unit_taken`, `ee_cp_pl_unit_stranded`, `ee_cp_pl_flare`, `ee_cp_pl_damage_taken`, `ee_cp_pl_pay_improvement`, `ee_cp_pl_pay`, `ee_cp_pl_unit_goal_done`, `ee_cp_pl_epoch_reached`, `ee_cp_pl_epoch_media`, `ee_cp_pl_update`, `ee_cp_pl_clear`, `ee_cp_pl_repair_pointers`, `ee_cp_pl_restore_deferred`, `cp_state_block`, `computer_at`, `ee_cp_pl_hero_count`
- cp/town_game.rs: `delete_town`
- netmsg/session.rs: `ee_netmsg_session`
- tech/area_effect_save.rs: `save_to`, `load_from`
- tech/nodes.rs: `ee_tech_walk_node`, `ee_tech_walk_epoch`, `ee_tech_walk_tree`, `ee_tech_is_latest_effect`
- units/actions.rs: `ee_units_action_changed`
- units/ai.rs: `ee_units_cu_ai_step`
- units/atc.rs: `ee_units_atc_checksum`, `ee_units_atc_dump`
- units/cls_host.rs: `ee_units_cls_push`
- units/cu_body.rs: `citizen_queue_len`, `ee_units_cu_body`
- units/cu_fwd_view.rs: `unit_reference`, `unit_dereference`, `class_test`
- units/cu_inline.rs: `ee_units_cu_outermost_carrier`
- units/cu_small.rs: `ee_units_cu_small`
- units/cu_view.rs: `uh_view`, `cond_host_view`, `save_view`
- units/dm_body.rs: `ee_units_dm_body`
- units/dm_dop.rs: `ee_units_dm_dop`
- units/eu_body.rs: `ee_units_eu_body`, `ee_units_eu_can_gather`
- units/eu_hit.rs: `ee_units_eu_take_hit`
- units/eu_more.rs: `ee_units_eu_more`
- units/fo_fwd_view.rs: `ub_fwd`
- units/ghost_make.rs: `ee_units_ghost_create`, `ee_units_ghost_create_gate`
- units/ghost_more.rs: `ee_units_ghost_more`
- units/goal_calls.rs: `ee_units_goal_new_call`, `new_load`, `ee_units_goal_field`
- units/goal_fwd_view.rs: `gt_fwd`
- units/goal_obj.rs: `call`, `call_in`, `goal_delete`, `ee_units_goal_call`
- units/group_host.rs: `ee_units_group_len`, `ee_units_group_unit`, `ee_units_group_contains`, `ee_units_group_do`, `ee_units_group_with`, `ee_units_group_get`, `ee_units_group_set_formation`, `ee_units_groups_player`, `ee_units_groups_save_active`, `ee_units_groups_load_active`
- units/group_obj.rs: `ee_units_player_groups_do`
- units/hidden.rs: `ee_units_update_hidden`
- units/host_fwd.rs: `player_epoch`, `player_class_media`, `upgrade_set_media`, `unit_pm_model`, `sight`, `uh_map`, `uu_world`, `uu_spot`
- units/improvement.rs: `ee_units_improvement`
- units/map_save.rs: `ee_units_map_load`, `ee_units_map_save`
- units/patrol_group.rs: `ee_units_pg_nearest`, `ee_units_pg_select`
- units/physics_save.rs: `ee_units_physics_load`, `ee_units_physics_save`
- units/player_body.rs: `ee_units_player_body`
- units/player_events.rs: `ee_units_events_file`
- units/player_kind.rs: `ee_units_player_add_resource`, `ee_units_player_take_resource`, `ee_units_player_can_produce`, `ee_units_player_epoch_media`, `ee_units_player_epoch_reached`, `ee_units_player_flare_received`, `ee_units_player_unit_stranded`, `ee_units_player_pay`, `ee_units_player_refresh_town_groups`, `ee_units_player_clear`, `ee_units_player_repair_pointers`
- units/player_lists.rs: `off_map_file`
- units/player_native.rs: `world_fields_mut`, `restart_towns`, `tick`, `save`
- units/player_rest.rs: `ee_player_set_game_result`, `ee_units_player_rest`
- units/player_save.rs: `new`, `ee_units_player_load`, `ee_units_player_save`, `ee_units_player_unit`
- units/player_save_members.rs: `rts_answer`
- units/player_tick.rs: `ee_units_player_update`
- units/pm.rs: `ee_units_pm_step`, `ee_units_pm_step0`
- units/rts_player_save.rs: `ee_units_rts_player_load`, `ee_units_rts_player_save`
- units/u12a_small.rs: `ee_units_cu_tiny`
- units/uc_class.rs: `ee_units_uc_class`
- units/uc_create.rs: `ee_units_uc_create_at`
- units/uc_host_fwd.rs: `kind`
- units/uc_produce.rs: `ee_units_uc_produce`
- units/uca_air.rs: `call`
- units/ucg_ground.rs: `ee_units_ucg_call`
- units/uck_dispatch.rs: `dispatch`
- units/uck_kinds.rs: `ee_units_uck_call`
- units/ucp_people.rs: `ee_units_ucp_call`
- units/ucs_impact.rs: `ee_units_ucs_impact`
- units/unit_calls.rs: `ee_units_unit_call`
- units/uu_body.rs: `ee_units_ub_body`
- units/uu_cloak.rs: `ee_units_ck_body`
- units/uu_ffi.rs: `units_on`, `player_units_of_type`, `unit_tiles`, `tile_units_standing`, `tiles_around`, `pick_tile_near`, `ee_units_uu_build_wall`, `plan_wall`
- units/uu_gather_tree.rs: `ee_units_gather_next_tree`
- units/waypoints.rs: `next_auto`, `waypoint_step`, `add`, `next`, `drop_path`, `snap_and_take`, `ee_units_waypoints_next`, `ee_units_waypoints_drop`, `waypoint_at_tile`
- units/world_save.rs: `ee_units_world_load_live`, `ee_units_world_save_live`
- world/check.rs: `ee_world_view_check`
- world/view.rs: `begin`

### The same pattern in other crates (inventory only; not changed in this round)

- Safe fns with a `# Safety` doc section: ee_render 97, ee_game 34, ee_won_lobby 9, ee_ui 8, ee_data 2,
  ee_won_gui 2.
- Safe fns whose body has an `unsafe` block dereferencing a parameter (rough scan): ee_game 232, ee_won_gui 90,
  ee_won_lobby 89, ee_render 55, ee_won_net 37, ee_ui 14, ee_base 3.
- `#[allow(clippy::not_unsafe_ptr_arg_deref)]` (the lint that flags a safe `pub fn` dereferencing a raw pointer
  argument) is switched off in 71 places: ee_game 39 (38 files, most of gamecpp/), ee_won_net 16 (13 in cppnet.rs),
  ee_render 5, ee_won_lobby 4, ee_sim 4 (scenario/entry.rs's whole `game` module, units/cls_air.rs,
  units/cls_condition.rs, units/save_prim.rs), ee_base 3.
- A `// SAFETY:` comment whose next statement has no `unsafe` (the block was stripped, the comment left): ee_game
  1,064, ee_sim 212, ee_render 149, ee_won_lobby 47, ee_won_gui 34, ee_won_net 18, ee_base 2, ee_ui 2. Many are
  stale after real typed rewrites; the rest are laundering.

A ratchet that only counts `unsafe` rewards all of these. Possible guards: count `not_unsafe_ptr_arg_deref` allows
and `# Safety` docs on safe fns as crust forms, and deny the lint workspace-wide once the lists above are empty.

## Burndown progress

### Wave 1 (2026-12-09, base `3c5f1b664`)

Five disjoint `ee_sim` families converted to owned Rust storage + typed ids (`Arc` / generational `Arena`), zero laundering, zero new `unsafe impl`:

1. **Scenario elements (`scenario/store.rs`, `elements.rs`, `entry.rs`)**: `ScenarioStore` (`LazyLock<RwLock<ScenarioStore>>`) owns `ScenarioManager`, `ScenarioElement` (`EESMTrigger`, `EESMCondition`, `EESMArea`, `EESMObject`, `EESMEffect`), trigger wrappers, and `EESMDialogMessage` in generational arenas (`ScenarioManagerId`, `ScenarioElementId`, `ScenarioCondEntryId`, `ScenarioEffEntryId`, `ScenarioMessageId`), using `UWideStringHandle` for `Send` safety. Deleted `elements::{of_handle, new, free, name, id}`, `entry::{with_element, with_two_elements, manager_lists, data_of, messages_of, manager_media, manager_fields, with_message_ptr, EeScenarioListContext}`, `ScenarioHostCtx`, `#[allow(clippy::not_unsafe_ptr_arg_deref)]` on `scenario::entry::game`, and `ee_scenariocpp_host_object`. (`ee_sim` -165, `ee_game` -22)
2. **Tech trees & area effects (`tech/`)**: Owned `Vec` for `EeAreaEffectList` & `EeAreaEffectTemplateList`; typed `CalamityIo` (deleted `buf_io` / `aes_io_call` `extern "C"` fns); owned `EeTechCivFileReply`; generational `TechTreeId` in `TechStore` (deleted `gTechTree`, `with_tree_mut`, `TechTreeView::fields`). (`ee_sim` -23, `ee_game` -25)
3. **WorldView & UnitView (`world/`, `ee_render`, `ee_game`)**: Fixed `ee_render::gfx::effect_reads` tests to register units in `World::units()`; deleted `UnitView::of`'s raw-address fallback (`unit_kind_at`); replaced all 18 `WorldRead::begin()` sites in `ee_render`, `render_object.rs`, and `world::check` with safe `&World` borrows (`*View::from_world*`, `goal_in`, `active_goal_in`, `GameFill(&World)`). (`ee_sim` -2)
4. **Combat (`combat/`)**: Typed `CgHost`, `WorldHost`, `ShotStatements`, `GoalHost::class_name`, `CaptureBytes`, `damage_table_row`, `World::units()` lookup in `intersects()`. (`ee_sim` -25, `test_unsafe` -10)
5. **AStar, CP & AI (`astar/`, `cp/`, `ai/`)**: `AreaTable::herds`, `TownTable` (`LazyLock<Mutex<TownTable>>`, `HumanPlayerHandle`, `Option<PatrolGroupId>`), `Option<Arc<EeAStarFlood>>`, `Option<Arc<EeCpPlacementObj>>`, typed `HerdHost` / `PlaceHost`, `Rc<RefCell<Host>>` for `LuaHost`, longjmp-safe `Host::sort_scratch`. (`ee_sim` -50)

| crate | base (`3c5f1b664`) | after Wave 1 | delta |
|---|---:|---:|---:|
| `ee_sim` | 740 (`blocks` 642, `fn` 83, `test` 50) | 475 (`blocks` 391, `fn` 70, `test` 37) | **-265 (-35.8%)** |
| `ee_game` | 2498 (`extern_c` 71) | 2451 (`extern_c` 69) | **-47** |
| Workspace TOTAL | 8709 | 8397 | **-312** |

Verified: `unsafe_census.py --ratchet 3c5f1b664` PASS; `extern_c_classify.py --strict` PASS (168/168); anti-laundering diff check CLEAN; `cargo fmt` + workspace `clippy -D warnings` PASS; `ee_sim` 2,674 passed; both Linux release builds PASS; oracle (`sim_capture.py --profile oracle --seeds 2`) PASS (106 digests equal to `golden_cpp.txt`); `tools/gates.sh` GATES PASS (`tour`, `ai-game`, `lan-game`). Remaining `ee_sim` focus for Wave 2: `units/` (~347 `unsafe`).

### Wave 2 (2026-12-09, base `06dcf2598`)

Six disjoint `ee_sim` lanes (zero laundering, zero new `unsafe impl`, all 4 `#[allow(clippy::not_unsafe_ptr_arg_deref)]` in `ee_sim` now removed):

1. **`units/cu_view.rs`, `cu_fwd_view.rs` (`sim-w2-cu-views`)**: Replaced ~270 raw `ref_at`/`mut_at`/`Record::at_offset` derefs on owned `Unit`/`UnitClass`/`Player`/`Map`/`Script`/`UnitSet` records with safe `World` lookups; typed `EuHost::part_take_hit`, `EuHost::death_sound_parameters`, `UpdSplitHost` location/matrix methods; safe `script::action_kind`. (`ee_sim` -45)
2. **`units/host_fwd.rs`, `pm.rs`, `uu.rs` (`sim-w2-host-fwd`)**: Eliminated all `unsafe` in `pm.rs` (5 → 0 via `PmHost` + `MODELS` bounds check) and `uu.rs` (4 → 0 via owned `Copy` snapshots); eliminated 21 `unsafe` in `host_fwd.rs` via typed `LfHost` (`LfTurretQuery`/`LfBoxTopQuery`), `World` lookups, and `ee_data::tables::game_variant`. (`ee_sim` -31)
3. **`units/goal_fwd_view.rs`, `uai_fwd_view.rs`, `group_host.rs`, `goal_obj.rs`, `waypoints.rs` (`sim-w2-goal-uai`)**: Eliminated all `unsafe` in `waypoints.rs` (3 → 0); stored `EeUnitsGoalContext` by value (deleted `GoalHostCtx`); replaced 5/6 `group_host.rs`, 15/18 `goal_fwd_view.rs`, and 12/14 `uai_fwd_view.rs` raw derefs with `World`/`AreaTable` lookups and typed scratch fields. (`ee_sim` -39, `ee_game` -1)
4. **`units/uc_*_view.rs`, `upgrade_media.rs`, `atc.rs`, `cls_air.rs`, `cls_condition.rs` (`sim-w2-uc-views`)**: Owned `EeUnitsAtc` in `LazyLock<RwLock<Arena<AtcId, EeUnitsAtc>>>` (`UnitPtrHandle` slots); eliminated all `unsafe` in `upgrade_media.rs` (5 → 0) and `uc_create.rs` (1 → 0); consolidated typed `UcTypedOp` matrix/fill ops and `ee_data::tables::object_bytes_by_addr`; removed stale `not_unsafe_ptr_arg_deref` allows in `cls_air.rs` and `cls_condition.rs`. (`ee_sim` -28)
5. **`units/dm_*`, `ghost_*`, `player*`, `improvement.rs`, `map_save.rs`, `save_prim.rs` (`sim-w2-ghost-dm-player`)**: Owned `DoppelgangerObj` and `GhostObj` in `LazyLock<RwLock<...>>` with typed `Option<ClassId>`, `Option<u32>` (`Map::tiles` index), `UnitPtrHandle`, `HumanPlayerHandle`, `GraphicObjectHandle`; owned `unplaced_players` and `Player::stats_store` in `World`; eliminated all `unsafe` in `save_prim.rs` (removed last `not_unsafe_ptr_arg_deref` allow in `ee_sim`), `improvement.rs`, `map_save.rs`, `dm_group_view.rs`, `ghost_view.rs`, `ghost_scratch_view.rs`, `player_units.rs`. (`ee_sim` -38, `test_unsafe` -7, `ee_game` -4)
6. **`scenario/event.rs`, `world_views.rs`, `host_native.rs`, `ai/units_bind.rs` (`sim-w2-scenario-ai-world`)**: Owned `Vec<i32>` in `EeScenarioEvent` (deleted `unsafe impl Send for TableGuard`, -1 `unsafe_impl`); owned `UnitsState` in `LazyLock<Mutex<Arena<UnitsStateId, UnitsState>>>`; typed `EvHost` and `register_environment -> bool`. (`ee_sim` -10, `unsafe_impl` -1)

| crate | base (`06dcf2598`) | after Wave 2 | Wave 2 delta | cumulative vs `3c5f1b664` |
|---|---:|---:|---:|---:|
| `ee_sim` | 475 (`blocks` 391, `fn` 70, `impl` 3, `test` 37) | **284** (`blocks` 207, `fn` 64, `impl` 2, `test` 23) | **-191 (-40.2%)** | **-456 (-61.6%)** |
| `ee_game` | 2451 (`repr_c` 206) | **2446** (`repr_c` 204) | **-5** | **-52** |
| Workspace TOTAL | 8397 | **8201** | **-196** | **-508** |

Verified: `unsafe_census.py --ratchet 06dcf2598` PASS; `extern_c_classify.py --strict` PASS (168/168); anti-laundering diff check CLEAN; `cargo fmt` + workspace `clippy -D warnings` PASS; `ee_sim` 2,674 passed; both Linux release builds PASS; oracle (`sim_capture.py --profile oracle --seeds 2`) PASS (106 digests equal to `golden_cpp.txt`); `tools/gates.sh` GATES PASS (`tour`, `ai-game`, `lan-game`). Remaining `ee_sim` focus for Wave 3: `UnitClassUpgrade` ownership, `Player::lists`/`group_lists` ownership, remaining `DoppelgangerObj`/`GhostObj` callers (`dop_calls`, `dm_body`, `cu_view`, `host_fwd`), `tile_node_links` → `tile_cursor`, and typed `uc_kind_view`/`host_fwd` matrix/point ops.

### Wave 3 (2026-12-10, base `1e46a0d70`)

Six disjoint `ee_sim` lanes — zero laundering, zero new `unsafe impl`, **zero new global mutable state or locks** (all three newly owned stores folded directly into lockless `Player` and `World` fields):

1. **Doppelganger & Ghost callers (`sim-w3-doppel-ghost`)**: Eliminated all `unsafe` in `dop_calls.rs`, `dm_body.rs`, `dop_file.rs`, `cu_view::dop_view`, `host_fwd::dm`, and `host_fwd::ghost` / `ghost_scratch_view.rs` via checked `with_doppelganger(_mut)` and `with_ghost(_mut)`. (`ee_sim` -21, `ee_game` -4)
2. **Owned `Player::lists` & `Player::group_lists` (`sim-w3-player-lists` + lockless `Player` fold)**: Owned `EeUnitsPlayerLists` and `EeUnitsPlayerGroups` directly as plain lockless `Option<Box<...>>` fields on `Player` inside `World`; eliminated all `unsafe` in `player_lists.rs` and `group_host.rs`, halved `cu_fwd_view.rs` (10 → 5), dropped the `groups` parameter from `ee_rts_eeplayer_{add,release}_pending_units`, and deferred `player_lists` ref/deref/unit-id callbacks outside `World` borrows. (`ee_sim` -7, `ee_game` -2)
3. **`units/uc_kind_view.rs` & `uc_host_fwd.rs` (`sim-w3-uc-kind-host`)**: Typed `create_unit_at` & `location_to_tile` dispatch (`uc_kind_view.rs` 9 → 2); replaced ~65 raw derefs in `uc_host_fwd.rs` with `World`/`ee_data`/`goals` lookups. (`ee_sim` -7)
4. **Owned `Unit::goals` & small `units/` files (`sim-w3-units-small`)**: Owned `EeUnitsGoalQueue` directly on `Unit` (`goals.rs` → 0); eliminated `unsafe` in `unit_file.rs`, `eu_hit.rs`, `eu_describe.rs`, `pm_host.rs`, `player.rs`, `player_views.rs`, and `world_save_tests.rs`; released `World` borrows around `player_events.rs` callbacks. (`ee_sim` -17, `test_unsafe` -10, `ee_game` -3)
5. **Owned `World::upgrades` (`sim-w3-upgrade-stats` + lockless `World` fold)**: Owned `UnitClassUpgrade` (`mStats`) directly in `World::upgrades` (`HashMap<u64, Box<UnitClassUpgrade>>`, zero locks/globals) with `UWideStringHandle`; `scenario/event.rs` 3 → 1. (`ee_sim` -2)
6. **Non-`units/` remaining files (`sim-w3-non-units`)**: Pure-Rust `ee_base::plat_sys::file::safe`; eliminated all `unsafe` in `rmap/object.rs`, `scenario/sm_capture.rs`, `cp/town_game.rs`, `cp/herd_game.rs`, `ai/next_host.rs`, `ai/units_cases.rs`, `scenario/world_compose.rs`, `scenario/ai_store.rs`; owned posted dialog messages in `ScenarioStore`. (`ee_sim` -17, `ee_game` -4)

| crate | base (`1e46a0d70`) | after Wave 3 | Wave 3 delta | cumulative vs `3c5f1b664` |
|---|---:|---:|---:|---:|
| `ee_sim` | 284 (`blocks` 207, `fn` 64, `impl` 2, `test` 23) | **213** (`blocks` 147, `fn` 53, `impl` 2, `test` 13) | **-71 (-25.0%)** | **-527 (-71.2%)** |
| `ee_game` | 2446 (`repr_c` 204) | **2433** (`repr_c` 204) | **-13** | **-65** |
| Workspace TOTAL | 8201 | **8117** | **-84** | **-592** |

Verified: `unsafe_census.py --ratchet 1e46a0d70` PASS; `extern_c_classify.py --strict` PASS (168/168); anti-laundering diff check CLEAN; `cargo fmt` + workspace `clippy -D warnings` PASS; `ee_sim` 2,675 passed; both Linux release builds PASS; oracle (`sim_capture.py --profile oracle --seeds 2`) PASS (106 digests equal to `golden_cpp.txt`); `tools/gates.sh` GATES PASS (`tour`, `ai-game`, `lan-game`). Next (Wave 4): burn down both remaining `ee_sim` `unsafe` (213 → ~100: `UnitClassUpgrade` callers, `RtsUnitLink`/`mTileNode`, `host_fwd`, `AreaEffect`/`Calamity`, `unit_arrays`/`view`) and `ee_sim` global locks (move the 7 Wave 1–2 global stores + pre-existing sim-state `static Mutex/RwLock` registries into plain lockless fields on `World`).

### Wave 4 (2026-12-10, base `bee807d73`)

Six disjoint `ee_sim` lanes burning down **both** `unsafe` and global mutable locks — zero laundering, zero new `unsafe impl`, **-31 global locks removed** (`ee_sim` production static locks **72 → 38**, with all Wave 1–3 stores and 23 pre-existing sim registries now plain lockless fields on `World`):

1. **Wave 1–2 global stores → `World` (`sim-w4-locks-w12`, `-7` locks)**: Folded `DOPPELGANGERS`, `GHOSTS`, `ATC_ARENA`, `UNITS_STATES`, `AREA_STORE` (unified with `World::areas`), `TOWN_STORE`, and `ScenarioStore` directly into `World`; hoisted nested `World` reads out of `player_save_members` and `ai/units_{bind,more}`.
2. **Pre-existing sim registries → `World` (`sim-w4-locks-sim`, `-23` locks)**: Folded 23 `static Mutex` globals across 20 files (`app/{active,ghosts,teams_ffi}`, `formations/units`, `astar/{request,choke,cm_file}`, `cp/player_game`, `rmap/object`, `scenario/event`, `units/{order,players,store,ffi,unit_sweep,town_save,dop_contacts,world_save,cu_life,cu_world}`) into plain lockless fields on `World`.
3. **`UnitClassUpgrade` callers (`sim-w4-upgrades-unsafe`, `-8` `ee_sim`)**: Added `StatsView::from_world_handle`; routed `cu_view`, `eu_view`, `upd_act_view`, `uc_host_fwd`, `uc_fwd_view` (→ 0 `unsafe`), `scenario/event_native`, and `rec` upgrade helpers through `World::upgrades`.
4. **Owned `Unit::tile_node` (`sim-w4-tile-node`, `-8` `ee_sim`, `-1` `repr_c`)**: Owned `RtsUnitLink` directly by value on `Unit::tile_node: Option<RtsUnitLink>` (zero heap allocation); deleted `Box::into_raw` tile-link allocation in `ee_game/src/gamecpp/unit_ai_host.rs`; made `rec::tile_node_links` safe and routed `cu_view::ck_view` (`EE_UNITS_CK_NEXT_UNIT`) through it.
5. **`host_fwd` & `units/` views (`sim-w4-host-fwd`, `-16` `ee_sim`, `-1` `ee_game`)**: `uc_kind_view.rs` 2 → 0, `uu_host.rs` 2 → 0, `cu_cargo.rs` 1 → 0, `uc_view.rs` 1 → 0, `host_fwd.rs` 27 → 18 (typed `PreloadPost`, `CuHost` matrix/unload/ballistic ops, `geffect_fields_by_handle`, atomic globals, `ee_ge_pm_set_model` outside `with_unit_mut`).
6. **`unit_arrays`, `calamity`, `area_effect` & `unit_class` (`sim-w4-ae-calamity-arrays`, `-21` `ee_sim`, `-1` lock)**: Deleted `unit_arrays::{slice_at_mut, cstr_bytes_at}` (10 → 6), `tech::area_effect::with_effect_mut` (3 → 1), and `SORTED_TYPES` `RwLock`; `script.rs`, `grp_fwd_view.rs`, `goal_fwd_view.rs`, `goal_view.rs`, `ag_host.rs`, `units/host.rs` all → 0 `unsafe`.

| crate | base (`bee807d73`) | after Wave 4 | Wave 4 delta | cumulative vs `3c5f1b664` |
|---|---:|---:|---:|---:|
| `ee_sim` | 213 (`blocks` 147, `fn` 53, `impl` 2, `test` 13) | **160** (`blocks` 102, `fn` 45, `impl` 2, `test` 13) | **-53 (-24.9%)** | **-580 (-78.4%)** |
| `ee_game` | 2434 (`repr_c` 204) | **2433** (`repr_c` 203) | **-1** | **-65** |
| Workspace TOTAL | 8118 | **8064** | **-54** | **-645** |

Verified: `unsafe_census.py --ratchet bee807d73` PASS; `extern_c_classify.py --strict` PASS (168/168); anti-laundering diff check CLEAN; `cargo fmt` + workspace `clippy -D warnings` PASS; `ee_sim` 2,678 passed; both Linux release builds PASS; oracle (`sim_capture.py --profile oracle --seeds 2`) PASS (106/106 digests equal to `golden_cpp.txt`); `tools/gates.sh` GATES PASS (`tour`, `ai-game`, `lan-game`). Next (Wave 5): burn down remaining sim-state locks (9 sim/AI/netmsg/map/class locks + 4 `OnceLock` host-fn slots) and remaining non-Lua `ee_sim` `unsafe` (`host_fwd.rs`, `cu_view.rs`, `unit_arrays.rs`, `rec.rs`, `uc_host_fwd.rs`, `cu_fwd_view.rs`, `uai_fwd_view.rs`, `player_native.rs`, `world/view.rs`).

### Wave 5 (2026-12-10, base `60de2addb`)

Five disjoint `ee_sim` lanes pushing `ee_sim` **below 100 `unsafe_total`** (`160 → 95`, **-87.2% cumulative** from `740`) and burning down **19 more global locks** (`ee_sim` production static locks **38 → 19**, `-53` from `72` — leaving only 13 debug/capture trace logs, 4 async AI LLM/chat/names_db locks, and `tile_cursor::RING`):

1. **Remaining sim/AI/netmsg/class locks & `OnceLock` host slots (`sim-w5-locks-sim-state`, `-12` locks)**: Deleted `CLASS_HANDLES` `RwLock` mirror (routing directly through `World::unit_classes()`); folded `ai/{next_game::LOSSES, next_reflex::{MILITIA_LAST, NAVAL_LAST}, next_schedule::SCHEDULE}`, `netmsg/bodies::{LOAD_MAIN_SCREEN, START_LOADING}`, and `scenario/event_native::EV_TEXT` into `World`; converted 4 one-time host-fn `Mutex`es (`cm_io::HOST_FN`, `goal_obj::REGISTERED`, `player::PLAYER_HOST`, `player_events::EVENTS_HOST`) to lockless `OnceLock`.
2. **Loaded DB/script lookup tables → `World` (`sim-w5-locks-db-tilecursor`, `-7` locks)**: Folded `app/unit_sets::TABLE`, `combat/damage_table::TABLES`, `tech/civ::TABLES`, `tech/tech_ids::{NODE_EPOCHS, TITLES}`, `units/script::SCRIPTS`, and `world/unit_class::TECH_CLASS_INFO` into `World` (preserved across `World::clear()`, zero new locks).
3. **`host_fwd`, `cu_view`, `rec`, `uu_*` (`sim-w5-host-fwd-cu`, `-17` `ee_sim` + `-10` cross-lane synergy)**: Added validated `preload_media::graphic_object_fields_by_handle` (`rec::with_graphic_fields`) and deleted `rec::{with_graphic, with_calamity_class}`; deleted `host_fwd::write_effect_handle`; routed `ghost_lock` via `GameHost`; typed `EeGfxOpacityHost::own`, `UbHost`, and 5 more `CuHost` ops; `dop_repair`, `uu_search`, `uu_line`, `uu_cloak`, `us_check`, `combat/cg_view`, `pm_host`, `uai_fwd_view`, `upd_entry` all → 0 `unsafe`; `host_fwd.rs` 16 → 7, `cu_view.rs` 5 → 2.
4. **`uc_*`, `player_*`, `goal_*`, `store` (`sim-w5-uc-uai-player`, `-25` `ee_sim`, `-2` `ee_game`, `-3` `test_unsafe`, `-2` `repr_c`)**: Owned `Option<Box<EeUnitsPlayerEvents>>` directly in `EeUnitsPlayerEventList` (`player_events.rs` → 0); owned `Vec` fields on `EeUnitsGoalIo`; deleted `world::unit_arrays::ref_at` (0 callers left in `ee_sim`); `player_stats`, `player_save_members`, `player_save`, `rts_player_save`, `player_diplomacy`, `player_areas`, `player_split_more`, `load`, `goal_more`, `rust_goal`, `goal_calls`, `ucx_view`, `physics_save`, `sweep_game`, `dop_contacts`, `world_save` all → 0 `unsafe`.
5. **Non-`units/` remaining files (`sim-w5-non-units-unsafe`, `-9` `ee_sim`, `-1` `unsafe_impl`, `-1` `test_unsafe`, `-1` `ee_game`)**: Owned `Map::unit_regions` (`Option<Box<EeCombatUnitRegions>>`); `Box<EeCpInfluence>` directly in `InfluenceTableObj`; dropped `unsafe impl Send for EeCalamityClassFields` (`ee_sim` `unsafe_impl` **2 → 1**); `combat/regions`, `netmsg/execute`, `cp/ffi`, `tech/calamity_class`, `scenario/{host_native, ca_compose}`, `ai/units_native` all → 0 `unsafe`.

| crate | base (`60de2addb`) | after Wave 5 | Wave 5 delta | cumulative vs `3c5f1b664` |
|---|---:|---:|---:|---:|
| `ee_sim` | 160 (`blocks` 102, `fn` 45, `impl` 2, `test` 13) | **95** (`blocks` 58, `fn` 25, `impl` 1, `test` 9) | **-65 (-40.6%)** | **-645 (-87.2%)** |
| `ee_game` | 2421 (`repr_c` 203) | **2418** (`repr_c` 203) | **-3** | **-80** |
| Workspace TOTAL | 8052 | **7984** | **-68** | **-725** |

Verified: `unsafe_census.py --ratchet 60de2addb` PASS; `extern_c_classify.py --strict` PASS (168/168); anti-laundering diff check CLEAN; `cargo fmt` + workspace `clippy -D warnings` PASS; `ee_sim` 2,684 passed; both Linux release builds PASS; oracle (`sim_capture.py --profile oracle --seeds 2`) PASS (106/106 digests equal to `golden_cpp.txt`); `tools/gates.sh` GATES PASS (`tour`, `ai-game`, `lan-game`).
