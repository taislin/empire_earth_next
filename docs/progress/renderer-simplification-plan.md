# The renderer: one wgpu renderer in place of GE → DX7 → GX

A plan to retire the three emulation layers the port kept from the original (the Graphics Engine, the DX7 display
plug-in and GX, the DirectDraw7/Direct3D7 emulation on wgpu) and draw the game through one renderer written for
wgpu. Checked against the code at `rust` 57d0adb41 (2026-12-07). It complements docs/MODERNIZATION_PLAN.md H11 and
H12 (texture compression, rendering upgrades), which become easy after it.

**Why:** the port did what PORT_LEARNINGS "DirectX -> wgpu: GX" said: "port the API, not the renderer; a later Rust
renderer can still redesign from the GX contract". Now there is no C++ left, and the cost of that choice is:
- three stacked state caches (GE's 16 state fields → DX7's 25 render states and 11 texture-stage states → GX's
  160-entry render-state array and 20 texture-stage states), then a pipeline key;
- D3D7 immediate mode: every draw's vertices are copied into a per-frame ring (16 MB vertices, 4 MB indices,
  8 MB uniforms); no mesh lives on the GPU; terrain and models are re-sent every frame;
- one fixed-function WGSL shader emulating D3D7 T&L (8 lights, material, vertex fog, the stage combiner);
- surfaces with CPU and GPU copies for DirectDraw blits and locks;
- 12 host-op enums, `cpp_shims!` traits and `*mut c_void` handles from the C++ seams;
- about 2,300 lines with `unsafe` (ee_render 1,933; the render glue in `ee_game` about 370);
- 56 golden files (117k lines) captured from the C++ that pin the emulation, not the picture.

## Where things are

`crates/ee_render`: 111,605 lines (about 30k test).

| module | lines (non-test) | unsafe | what it is |
|---|---|---|---|
| `gfx/` | 36,769 | 482 | the game's graphics thread: camera, pointer, render objects, picker, minimap math, ~40 effect kinds |
| `ge/` | 19,129 | 933 | the Graphics Engine's objects: rasterizer base, models, textures, 2D objects, terrain mesh, hit tests |
| `dx7/` | 11,491 | 437 | the DX7 plug-in: GE state → D3D states; 2D, model, terrain, water, text draw paths |
| `gx/` | 7,867 | 28 | DirectDraw7/Direct3D7 on wgpu 27; `gpu.rs` is the wgpu backend |
| `openformats/` | 4,383 | 48 | glTF and PNG import into GE's model store; JPG/BMP surfaces |
| `geval/` | 1,921 | 5 | GE value types (viewport, vertex arrays, field stream) |

A draw travels: `ee_game` render objects (`rts/render_objects.rs`, bodies in `gamecpp/ro_*.rs` and `gfx/ro_*.rs`)
→ the `gfx::raster::Raster` trait (88 methods) → GE objects → the DX7 rasterizer (12 `ee_dx7r_draw_*` entry points;
terrain and water are called directly from `gamecpp/rast.rs`) → the `dx7::api::Gx` trait (43 methods: blt, flip,
lock, SetRenderState, DrawPrimitiveVB...) → GX's objects → the `gx::Backend` trait (19 methods) → `gx/gpu.rs`.

What else matters:
- **Sim data lives in the renderer.** `ge/tmobj.rs`, `ge/terrain.rs` (heights, normals, line hits),
  `ge/terrain_mesh.rs` (fog of war, its file codec), `ge/map_raise.rs`, `ge/physical*.rs` (hit tests) are
  deterministic code the sim and the editor use (31 `ee_game` files). The camera's update runs in the sim tick.
  The renderer reads a snapshot for units, players, map and camera (docs/progress/r5a3-the-renderer-reads-a-snapshot.md);
  effects' own state, terrain heights and see-through flags are still read live.
- **In-world 2D is not UI.** Unit bars, labels, screen lines, the selection box and the minimap use the same 2D
  bodies (`dx7/draw2d.rs`) as the old UI. The iced migration (phase 3) deletes the UI's use of them, not them.
- **Text** is rasterized on the CPU (`gx` `draw_text_*`, `ee_base/src/plat_ui/ttf.rs`) into a GX surface.
- **The pointer** is drawn by save-under / draw / restore-under blits (`gfx/mouse_frame.rs`), plus a pointer thread
  drawing straight to the screen (`rts/mouse_pointer.rs`).
- **The lobby** (`ee_won_gui`) draws in software and `rts/graphics.rs::render_lobby` blits it letterboxed.
- **Test hooks:** `frame.bmp` capture (`gx::ffi::test_set_present_hook`, `test_read_frame`;
  `fixture/poll.rs`), the harness's rendering checks (`session_exercise.py::check_rendering`), `EE_GX_NULL3D`
  (`--no-render`), `EE_GX_STATS`, `EE_GX_CHECK_PRESENT`, `EE_DRAW2D_DIGEST`, `EE_RENDER_CAPTURE` (RFIL,
  `tools/rfil.py`), `tools/iced_compare.py`.
- **The test profile** renders through the same wgpu path (DX12 → WARP without a GPU; `EE_WGPU_FALLBACK`).
- **iced** draws into GX's back buffer through `Gx::draw_overlay`, after the frame and before the pointer.

## The target

- **One `Renderer`** owning the wgpu device, queue, surface and the frame's targets (colour, depth). It is the only
  user of wgpu outside `ee_iced`; iced draws through it (the overlay hook moves here).
- **A frame description, built on the CPU, tested without a device.** Each frame, the render thread turns the sim
  snapshot and the camera into typed draw lists: terrain chunks visible, model instances (model, frame, transform,
  player colour, flags), effect particles and quads, sky, shadows, in-world 2D (bars, labels, rings, the selection
  box, lines). No GE objects, no render states: each list says what to draw, each pass knows how.
- **Passes, each with its own pipeline(s) and WGSL**, in this order: sky → terrain → water → shadows → models →
  effects → in-world 2D → iced → pointer. Persistent GPU resources:
  - terrain in chunks, uploaded when the map changes (the editor raises and paints), fog of war as a texture
    sampled by the terrain shader instead of per-vertex colours;
  - models uploaded once at load (glTF already); frame blending on the GPU; instancing per model;
  - textures uploaded once, mipmapped (H11's compressed formats fit here later);
  - effects as instanced quads from a per-frame instance buffer.
- **The look is kept**: the same lighting model (directional light, ambient, the original's material), the same
  fog curve, the same blending per pass, so the frames compare. Improvements (MSAA, HiDPI, H12) come after, or
  inside R3 only with the owner's direct approval of each one.
- **Text** through the glyph renderer iced already ships (`iced_wgpu`'s, cosmic-text) or `glyphon` on the same
  device, not CPU rasterizing into surfaces.
- **The pointer** as a sprite drawn last (and later winit's hardware cursor, MODERNIZATION_PLAN E2); no save-under,
  no pointer thread.
- **No DirectDraw:** no CPU surface copies, no lock/unlock except explicit read-backs (the capture hook, the
  minimap's texture upload).

## Phases

### R0. Move the sim's data out of the renderer (first; also good on its own)

- Terrain heights, normals and line hits, the terrain mesh's fog-of-war state and its codec, `map_raise`, the
  physical hit tests and the camera's sim-tick update move from `ee_render/ge` and `gfx` into `ee_sim` (or
  `ee_data` for the codec). `ee_render` keeps only what it draws.
- The renderer reads terrain heights and fog through the snapshot (closes r5a3's open items).
- The picker keeps its CPU geometry: a pick becomes an order, so its results must not change.
- Proof: the oracle seeds 2-7 identical (this is a move, not a change), `gates.sh`, the editor tour.

### R1. References to compare against

- A fixed set of scenes captured as `frame.bmp` from today's renderer: a seeded game at set PTs, camera
  positions and zoom levels, fog explored/unexplored, water, night/sky, many units, effects (fire, projectiles,
  calamities), the editor's terrain tools, each epoch's look. A tool (an `iced_compare.py` sibling, or that tool
  generalized) runs both renderers over the set and writes three-panel diffs and a report.
- RFIL captures (`EE_RENDER_CAPTURE`) for the draw-level view.
- **Golden policy:** the C++-captured goldens of `ge/`, `dx7/` and `gx/` retire with their layer, after any
  assertion about *what* is drawn (not *how*) is moved into frame-description tests. The scene references and the
  frame-description tests replace them. Byte-identical frames are not required (owner rule); every difference is
  explained in the merge notes.

### R2. The skeleton beside the old renderer

- `crates/ee_render/src/renderer/` (the same crate, owner's decision): `Renderer`, the frame targets, the
  capture hook, stats, the overlay for iced. A switch `render.engine: classic | wgpu` in `config.yaml`
  (default classic), one flag as `ui_iced` does.
- With `wgpu` selected, the new renderer owns the frame; features not yet ported are drawn by the old path into the
  same colour and depth targets (GX gets its targets from the new renderer, as iced does today in reverse), so
  every R3 step is playable.
- Unit tests: frame-description logic with no device; pass tests on wgpu's fallback adapter (WARP on Windows,
  llvmpipe on Linux) where present, with pixel hashes, skipped with a message where no adapter exists.

### R3. The passes, one merge each

In this order (each switches its feature to the new path under `render.engine: wgpu`, passes the scene references,
and deletes nothing yet):
1. sky, stars, clouds;
2. terrain (chunks, fog-of-war texture, the editor's grid and highlight, the visible-tile plan reused from
   `ge/terrain_visible.rs` until a GPU-culling version proves itself);
3. water;
4. models (units, buildings, trees; selection rings);
5. ground shadows;
6. effects (the ~40 kinds keep their state code in `gfx/effect_*.rs`; only their output changes, from `Raster`
   calls to instance lists);
7. in-world 2D: bars, labels (GPU text), screen lines, the selection box (out of `ee_ui`'s `EEUICSelectUnits`);
8. the minimap as a texture the iced HUD shows; portraits likewise;
9. the pointer as a sprite.

Then `render.engine: wgpu` becomes the default; the old path stays one main merge as the fallback.

### R4. Delete

Execute R4 in this order so `ge/` and `dx7/` are never deleted out from under live callers:
1. **Load glTF straight into `MeshTable` (`openformats/`)** first, so models no longer flow through the GE bridge
   (`gamecpp/ro_models.rs` recorder, `dx7/draw_ffi.rs` `GeModels`).
2. **Move remaining sim/editor reads off `ge/` into `ee_sim` / `ee_data`** (keeping `oracle` seed 2 identical):
   - `ge/physical*.rs` model-triangle hit tests (combat's line test);
   - `ge/tmobj.rs` visibility/stats reads (`ambient_io.rs`, `ro_views.rs`);
   - `ge/pixel.rs` `pack_float` (`app/minimap.rs`);
   - `geval/values.rs` save/load codecs (`sim_host.rs`).
3. **Handle `screens/cu_direct.rs:173` (`cu_model_draw`)** (old UI `EEUICCommandUnits` 3D command-target marker):
   route through `ModelDraws` if R4 precedes `iced` Phase 3, or keep that path until `iced` Phase 3 removes
   `cu_direct.rs` along with `ee_ui`.
4. **Keep old-UI 2D paths** (`ee_ui` forms, `screens/*`, `ee_won_gui`, `render_lobby`) until `iced` Phase 3 — R4
   must not delete them.
5. **Delete the retired emulation layers**: `dx7/`, `gx/` (keeping only what the new renderer reuses: adapter
   selection, `EE_WGPU_*` switches), `ge/`'s draw objects, `geval/` where unused, the `Raster` trait, the 12 host-op
   enums, `ge/game_hosts.rs`, the render `cpp_shims!` (`GraphicsCpp` and friends), the render glue in
   `ee_game/src/gamecpp` (`rast.rs`, `ro_models.rs`, `ro_views.rs`, `ro_lists.rs`, `gfxops_direct.rs`,
   `render_to.rs`, `effect_host.rs`, `render_object.rs`) and `rts/ge_direct.rs`, `rts/mouse_pointer.rs`,
   surface-based text, `mouse_frame.rs` and the pointer thread, `EE_GX_*` switches without a successor,
   `EE_DRAW2D_DIGEST`, and the retired goldens.
6. The census should show `ee_render`'s unsafe near zero (the wgpu API is safe) and `ee_game`'s render-glue crust
   removed (see the attribution and deletion tables below).

### R5. Then (MODERNIZATION_PLAN H11, H12)

MSAA, HiDPI, any resolution and aspect ratio, compressed textures, and whatever the owner wants beyond the
original's look. Each is a small change on the new renderer.

## Ordering with other work

- **R0 and R1 can start now.** Neither touches drawing.
- **R2 and R3 after the iced phase 3** if possible: the old UI's 2D paths are then deleted, not ported. If R3
  starts earlier, the UI's 2D keeps going through the old path until iced removes it.
- **E1/E2 (winit):** the new renderer takes its surface from whichever window exists; switching SDL → winit
  changes only where the raw window handle comes from.
- **The unsafe burndown:** once this plan is approved, stop burning down unsafe in `dx7/`, `gx/`, `ge/`'s draw
  objects and the render glue in `ee_game`: R4 deletes them. This supersedes the iced plan's note that burndown
  effort goes to `ee_render` (3D). Burndown in R0's moved code (terrain, hit tests, fog) is still worth it.

## Checks per merge

- Both cargo builds; `tools/rust_build.py gate` with Windows clippy; the census ratchet.
- `gates.sh` (tour, AI game, LAN game).
- The scene references (R1): `render_compare.py` on `core` (including the `stone-volcano-later` crater glow check: the crater's red glow located in the reference capture itself — the largest patch of glowing red pixels inside the frame's 5-80% height band, any capture size — at most `5%` of it differing; it fails when the reference shows no glow; `tools/render_compare_tests.py`; on the Windows bad builds `36b992b3f`..`d94d72fd4` it reads `100%`, `FAIL`), `extended`, and `two-games` (verifying Game 2 retains `>= 0.9x` Game 1's static draw share with `0` steady-frame dynamic rebuilds; on pre-fix `0acc2ec91`, `Renderer::clear_meshes()` called `ModelStore::clear()`, dropping Game 2 `static_draws` to `0` and failing `SCENE assert_static_draws: expected static_draws > 0 in game 2`), with the report attached to the merge notes and every difference explained.
- Retail glTF differential collision tests (including `EeGeModel::store_loaded` -> `World::collision` vs GE arrays): `EE_DATA_ROOT=<data-root> cargo test -p ee_render openformats::find::tests::gltf_differential_collision_retail -- --nocapture 2>&1 | grep "RETAIL_GLTF_DIFF: PASS"` (verifying `air_a10_10.gltf`, `air_apache_10.gltf`, and `bld_capitol_15.gltf`; emits `RETAIL_GLTF_DIFF: PASS (3 models)` vs `RETAIL_GLTF_DIFF: SKIP (no data root)`).
- The oracle, seed 2 at least: nothing here may change the sim (R0 most of all).
- macOS once per R3 merge (Metal): `xbuild.py`, an ASan `ai-game`, a capture.
- The full check only at main merges.

## Don't

- Don't port the D3D7 emulation into the new renderer under other names (no render-state arrays, no
  fixed-function uber-shader with 160 states): each pass has the few states it needs.
- Don't move sim data back into the renderer, and don't let the renderer write anything the sim reads.
- Don't change the picker's results.
- Don't turn addresses into handles or handles into addresses (owner rule): models, textures and terrain chunks
  get typed ids into the renderer's own tables.
- Don't touch `ee_ui`, `ee_won_gui` or the screens' 2D beyond what R3.7 moves out.

## Owner decisions (2026-12-07)

1. **The look:** the original's lighting, fog and blending are kept by default. An improvement inside R3 is
   allowed only when the owner approves that specific change directly (ask before merging it; a lane does not
   decide it). Everything else waits for R5.
2. **Feature by feature** behind the one switch (`render.engine`), always playable, one pass per merge.
3. **The same crate:** the new renderer is a module of `ee_render` (`ee_render/src/renderer/`); R4 deletes the
   old modules around it.

## Done when

- One renderer on wgpu; no GE, DX7 or GX layer; no CPU surface copies; meshes and textures live on the GPU.
- Every pass's frame description is unit tested; every pass has pixel tests on the fallback adapter.
- The scene references match or every difference is explained; `gates.sh` and the tour pass with the new renderer
  as the only one.
- ee_render's unsafe near zero; no render host ops, render `cpp_shims!` or render C-named functions left.

## Status

- 2026-12-07: written. Nothing started.
- 2026-12-07: the owner decided the open questions (same crate, feature by feature, R3 improvements only with
  direct approval).
- 2026-12-07, lane `r1-renderer`, R1: the reference scenes. `tools/render_compare.py` (`run` a set, `compare` two
  runs, `ab`) over `tools/harness/render_scenes.py` (set `core`: seed 7, Small Continental, one computer; the
  Prehistoric home at four zooms, the fog's edge, unexplored land, a volcano and its aftermath, a later PT; the
  revealed map's coast, open water, an island, the sky at the map's corners, a forest, an overview; the Middle,
  Industrial and Nano Ages' starts; the scenario editor's painted terrains, raised ground, hills, units and brush).
  Each shot is taken by `fixture_game.py --exercise scenes` with the simulation halted at its PT, the graphics
  thread's clock frozen (the cloud, water and grid clocks restarted), the camera placed and updated, the pointer
  held, the terrain's colour fractal seeded with 1. Two classic runs: 17 of 27 shots within 0.05% of their pixels
  (most 0), the rest the noise floor a pass's report is read against: water (its animation frame and the ambient
  fish, seeded by the clock: 9-20%), the volcano's particles (1-3%), the editor's shots (1-4%), a few epochs'
  ambients (<1%). Pinning the water needs a TEST ONLY restart in `ge/tmobj.rs` (R0's file). References stay
  under `build/render_compare/` (retail media: never committed).
- 2026-12-07, R2: the skeleton. `ee_render::renderer` (engine switch, frame plan, frame description, typed ids, the
  quad pass as the template, the read-back, stats `EE_RENDER_STATS=<n>`); it lives beside GX's device
  (`gx::ffi::with_renderer`), gets the scene's colour and depth targets between GX's submissions
  (`gx::ffi::draw_into_frame`), and routes the iced overlay. `config.yaml` `render.engine: classic | wgpu`
  (default classic). Every RenderScene asks `rts::frame::classic(pass)`; nothing is ported yet, so both engines
  draw the same frames.
- 2026-12-07: R0 (branch `r0-sim-data`): the terrain is `ee_sim::terrain::TerrainField`, owned by the map
  (`ge/terrain.rs`, `ge/terrain_mesh.rs`, `ge/map_raise.rs` moved; `tmobj.rs` keeps the frame and reads the field);
  oracle seeds 2-7 identical, the mesh golden's digests unchanged. Not moved: `ge/physical*.rs` (the combat's
  unit-to-unit line tests walk the renderer's model triangles: model collision geometry has to become sim data
  first), the camera (a viewer's state; the sim does not read it). The renderer still reads the map's terrain in
  place (the snapshot holds the map, not a copy).
- 2026-12-07, lane `r1-renderer`, R3.1: the sky. The reference scenes' freeze also restarts the water's animation
  (its last step time is shared by every terrain mesh the process made), the water's ripple clock (`sWaterTime`)
  and the trees' sway clock. `renderer::textures` (PNG once, MIP chain when trilinear, uploaded at first use, by
  name and typed id) and `renderer::sky` (`SkyDraw` in `FrameDesc`: the meshes from the terrain's frame start,
  `ro_terrain::sky_meshes`, the same facts as the classic models; the camera, view rectangle and ambients placed
  just before the scene, `place_sky`; `SkyPass`: depth 1..1 LESS_EQUAL no writes, no culling, opaque or blended,
  texture x lit vertex colour, D3D7 pixel centres). `Pass::Sky` is ported; the classic `RenderScene` keeps its
  states and skips its sky draws. Reference report classic vs wgpu: `map-sky-corner` and `map-sky-far` 0.0000%;
  every other shot within the classic noise floor. The noise floor now (two classic runs): water 0.0000%
  (map-water, was 9-20%), the forest 0.8% (was 4.6%: the sway), the rest the same kinds as before: a few terrain
  tiles' texture differing (map-forest, map-island, map-home-later, the editor's painted tiles: a tile texture choice
  not yet pinned; R3.2 must pin it), the volcano's particles (1.4%), the later ages' ambients (<1.5%). Not yet seen
  in a scene: the star boxes (no space map in set `core`), the textures' trilinear path (the test profile's
  setting is bilinear).
- 2026-12-07, lane `r1-renderer`, R3.2: the terrain. First the last classic noise pinned (TEST ONLY): a tile's base
  layer was its lowest texture address and the materials were drawn in address order (allocation order, differing
  run to run); under `EE_SIM_CAPTURE` (the scenes' switch, as the fractal seed) the plan orders textures by their
  first appearance over the texture sets (`terrain_visible::TextureOrder`). **The noise floor now** (two classic
  runs): every terrain shot 0.0000% (forest, island, overview, home-later, the editor's painted tiles: were up to
  3.7%); left: the volcano's particles (stone-volcano-later 0.05-0.9%), the later ages' ambients (middle-home-near
  0.02%), and the camera's zoom not settling before a shot (a whole shot at another zoom, flagged unsteady:
  industrial-home-near once in classic, three stone shots once in a wgpu run while two runs shared the machine;
  a harness issue, rerun the session).
  `renderer::terrain` + `terrain_pass`: the map's points (height, lit colour) in 64 x 64 chunks of a points texture,
  uploaded when first seen and when their texels change (`PointCache`: the editor's raises and paints, new lights);
  the fog of war's visibility and the underwater ripple of the visible window as a texture the vertex shader reads at
  each corner (the classic fog is per vertex: Gouraud, kept); the visible plan's polygons (`ge/terrain_visible.rs`,
  kept by the mesh) material by material in the classic map's order; the editor's brush and the map's coloured
  rectangles (highlights, no depth test). Lighting (`TerrainLights`, now the classic `Light`'s own arithmetic), the
  linear vertex fog over the camera's y, alpha blending for colour and alpha, depth LESS_EQUAL with writes, the
  terrain textures' sampling (clamped, linear, MIP bias -1, GX's filtering setting: MIP linear and anisotropy 8 at
  2) and MIP levels made by the classic's filtered copy. `Pass::Terrain` is ported: it is drawn at its place in the
  classic `RenderScene` (te_draw), between the sky and the grid. **Reference report classic vs wgpu** (core): every
  terrain and editor shot within 0.003% (max channel 1-2 on most: the per-corner byte rounding on the GPU); the
  differences: a few pixels where a building's base or a unit's feet meet the ground (stone-home-mid/later-mid
  0.0028%, home-far 0.0003%, map-home-later, map-forest 0.0003%: the terrain's depth is computed on the GPU from
  world points, the classic's from CPU camera-space points, so ties with the models' depth resolve differently),
  editor-hills 0.0002% (the same at a slope). Not yet on the new path: the editor's grid (`mGridMode`) and the map's
  grid runs (lines textured with the area-effect texture), still classic after the new terrain; the polygons are
  still the visible plan's per frame (the next step: each chunk's tile layers resident, drawn per visible chunk);
  water (R3.3).
- 2026-12-07, lane `r1-renderer`, round 4. **A blank game view on rust since 59b022549** (H1b wave 4: the clears
  got a `GERectangle`'s members in their own order; the game view's z buffer was never cleared and no 3D draw
  passed its depth test, both engines): found by the scenes, fixed on r1-renderer (8e2835510, `device_rect` with a
  test) and on rust (b74a06659). Every reference taken on rust between them shows the stale 2D picture; the R3.2
  report's references predate it. The tour now checks that the view follows the camera (`view_moves`). The scenes'
  shots wait for two frames in a row that agree (a frame begun before the camera moved, on a busy machine).
- Round 4, R3.3: the water. `renderer::water` (the plan's water polygons over the map's points; each water
  material's texture its animation frame, read at the water's scene; the shore's invisible polygons skipped) drawn
  by the terrain pass's water draw (`Pass::Water`): the wave's height in the terrain's window texture, the water's
  lit colour a uniform, depth LESS_EQUAL without writes, blending, fog and texture as the terrain. Drawn at its
  place in `EEROWater::RenderScene`, before the effects' water pass (queue 6), which stays classic.
- Round 4, R3.4 (first part): the units' scene's models. `renderer::models` + `model_pass`: meshes by key (name,
  sub-model path, counts) uploaded once with every frame and LOD; pieces recorded at each `model_draw` between the
  scene's `models(true)` and `models(false)` (the classic walk: transforms, LOD, visibility; the GE state of the
  moment as typed fields); frames blended on the GPU; like pieces in a row instanced; Direct3D 7's lighting
  arithmetic. `Pass::Models` is ported for the units, buildings, trees and map objects; still classic: the
  selection rings and area rings (their ring mesh is stored again per unit: needs a content key), the placements
  (a model and screen lines), the bars, labels and the effects' models. Stone session classic vs wgpu: every shot
  within 0.1% (unit edges; the classic is itself unsteady there) but stone-volcano 1.5% (the particles).
- 2026-12-08, R3.4b (`9fb4c2356`, `2f9bd919b`): tree parity, stage ops, colour key, mesh clearing, and `ee_render`
  census recovery. `MeshKey` gained a 64-bit FNV-1a `content_hash` over frame-0 vertices, LOD-0 indices, center,
  and LOD/material counts (fixing broadleaf/conifer canopy collisions and per-unit dynamic ring meshes); per-material
  `mip_map_bias`, `StageOp` (`Modulate`/`Diffuse`/`Texture`), `AddressMode` (`Wrap`/`Clamp`/`Mirror`), and
  `ModelState::color_key` (`t.a == 0.0` discard) wired from `GETStage` / `GERScreenState`; case-insensitive PNG
  lookup; `MeshTable::clear` + `ModelPass::clear_meshes` between games; typed `EeGeModel` accessors brought R3.4a's
  census rise back down. `core` 27-shot report: `map-overview` 9.08% -> 0.0006%, 26/27 shots <= 0.031%.
- 2026-12-08, R3.5 & R3.6 (`ef9227595`, `372e96b11`): ground shadows (`Pass::Shadows`, `renderer::shadows`) and
  effects (`Pass::Effects`, `renderer::effects` + `effect_pass`) on wgpu. Static and unit ground shadows reuse
  `ModelPass` with alpha blend, depth test `LessEqual` without depth writes, alpha test `> 0`, and no culling.
  Effects are ported by draw primitive (batched camera/ground quads + 3D effect models recorded in submission order).
- 2026-12-08, R3.7, R3.8 & R3.9 (`e33b69fb4`, `96581d687`): in-world 2D (`Pass::World2d`, `renderer::world2d` +
  `world2d_pass`: health/build bars, placement lines, selection box, floating labels via GPU text), minimap GPU
  texture (`renderer::minimap`, composited camera trapezoid for iced HUD), and pointer sprite (`Pass::Pointer`,
  `renderer::pointer`, drawn last after the iced overlay without save-under).
- 2026-12-08, R3 review blockers (`r3-grid-specular-inv`):
  - **Terrain grid, map grid-run lines, and 3D terrain polylines** (`te_grid`, `te_grid_lines`, `te_lines`) ported
    into `TerrainPass` (`Kind::Grid`: `LineList`, viewport depth `0..0`, depth test `Less` without writes, replace
    blend, Nearest+Repeat sampler for `AreaEffect` textures), eliminating the last 3D terrain draws on DX7 under
    `render.engine=wgpu`.
  - **Specular lighting** implemented in `ModelPass` (`ModelLight::specular`, `ModelState::specular`,
    `ModelPiece::{specular, specular_power}`), wired safely via `dx7::gx::device_light_specular` with exact
    D3D7/GX Blinn-Phong arithmetic in GE camera space (`H = normalize(dir_cam + vec3(0, -1, 0))`), clamped and added
    before fog.
  - **Default switched to `render.engine=wgpu`** (`crates/ee_game/src/app/settings.rs`: `mRenderEngine: 1`), keeping
    `classic` selectable in `config.yaml` as fallback for one main merge.
  - **Known gaps deferred to R4/R5**: chunk-resident terrain tile layers (visible plan polygons are still rebuilt
    per frame; R5 optimization), `Textures-4x` pack lookup in `renderer::textures` (classic pack override),
    and `EEUICCommandUnits` 3D command-target marker (`screens/cu_direct.rs`, part of the old UI layer; see R4
    inventory below).
- 2026-12-08, extended R3 visual parity fixes (`r3-visual-fixes`):
  - **R3.7 `World2dPass` viewport & D3D7 pixel centres**: `World2dDraws::viewport` carries the 3D scene viewport rect
    for viewport-local in-world draws (`depth_test_zero == true`: HP bars and placement lines), applying
    `scaled_viewport` and D3D7's +0.5px pixel-centre offset (`screen_to_clip_d3d7`), fixing the ~15–20px upward Y
    shift (`world2d-bars`, `pointer-3d`, `world2d-placement`, `world2d-dragbox`, `world2d-damaged-bldg`: all
    `<= 0.0053%`, minimap `0.0000%`).
  - **Editor grid lines (`te_grid`)**: classic `DrawTerrainGrid` leaves the last terrain material texture bound when
    no highlights were drawn, modulating the red grid lines at UV `(0, 0)`. `ro_views.rs` now inherits
    `order.last().and_then(|&(t, _)| t)` when `draw.highlights.is_empty()` (`editor-grid-mid`: `3.5820% -> 0.0010%`,
    `editor-grid-far`: `4.9601% -> 0.0006%`).
  - **Space planet cliffs & cliff-edge rims**: `load_cliff_textures` keeps `GETexture`'s default point filtering,
    `0.0` MIP bias, and 16-bit `A4R4G4B4` surface format (`pixel_depth: 16, has_alpha: true`). `MaterialDraw::point_sample`
    (with `TerrainPass::point_sampler` and `flags` bit 7 `no_mip_bias`) + `Textures::named_a4r4g4b4` (filtering MIP
    levels via `FormatOps(kPixelFormatA4R4G4B4)` and expanding `nibble * 17`) match classic bit-for-bit
    (`space-stars-farthest`: `4.2268% -> 0.0011%`).
  - **Extended reference report (`render_compare.py ab --set extended`, classic vs `wgpu`, all 15/15 shots `<= 0.0053%`, steady `yes/yes`)**:

| Shot | Diff % | Max Δ | Steady (A/B) | Minimap Δ |
|---|---:|---:|:---:|---:|
| `editor-grid-mid` | 0.0010% | 204 | yes/yes | — |
| `editor-grid-far` | 0.0006% | 147 | yes/yes | — |
| `ortho-home-mid` | 0.0046% | 109 | yes/yes | — |
| `ortho-home-far` | 0.0001% | 31 | yes/yes | — |
| `space-home-mid` | 0.0029% | 132 | yes/yes | — |
| `space-home-far` | 0.0013% | 42 | yes/yes | — |
| `space-stars-farthest` | 0.0011% | 24 | yes/yes | — |
| `trilinear-home-near` | 0.0028% | 144 | yes/yes | — |
| `trilinear-home-far` | 0.0001% | 31 | yes/yes | — |
| `world2d-bars` | 0.0039% | 76 | yes/yes | 0.0000% |
| `pointer-3d` | 0.0036% | 76 | yes/yes | 0.0000% |
| `world2d-placement` | 0.0053% | 151 | yes/yes | — |
| `world2d-dragbox` | 0.0039% | 76 | yes/yes | — |
| `world2d-labels` | 0.0036% | 59 | yes/yes | — |
| `world2d-damaged-bldg` | 0.0039% | 76 | yes/yes | 0.0000% |

### `ee_render` Census Before / After R3

All new code in `crates/ee_render/src/renderer/` has **0 `unsafe`**, **0 `repr(C)`**, and **0 crust**. R3.4a's
temporary crust increase in `dx7/draw_ffi.rs` (`int_dispatch` +1, `raw_ptr_fns` +2, `ptr_casts` +2) was brought
back down in R3.4b and held flat through R3.9 + grid/specular:

| Milestone | `unsafe_blocks` | `unsafe_fn` | `unsafe_total` | `repr_c` | `untyped_fns` | `int_dispatch` | `raw_ptr_fns` | `ptr_casts` |
|---|---|---|---|---|---|---|---|---|
| pre-R0 (`57d0adb41`) | 779 | 756 | 1539 | 42 | 249 | 115 | 915 | 400 |
| pre-R3.4a (`ea7ca0c21`) | 595 | 649 | 1248 | 42 | 226 | 112 | 841 | 381 |
| R3.4a (`efc44a3ad`) | 596 | 653 | 1253 | 42 | 226 | 113 | 843 | 383 |
| R3.4b (`9fb4c2356`) | 595 | 650 | 1249 | 42 | 226 | 112 | 840 | 381 |
| R3.9 + blockers (`r3-grid-specular-inv`) | 595 | 650 | 1249 | 42 | 226 | 112 | 840 | 381 |

### `ee_game` Crust Attribution Since `efc44a3ad` (and R4 Deletion Recovery)

Between `efc44a3ad` (R3.4a) and `19b89d6df` (R3 complete), `ee_game`'s crust rose (`crust_c_types 4062 -> 4163 (+101)`,
`crust_raw_ptr_fns 1435 -> 1476 (+41)`, `crust_int_dispatch 1479 -> 1484 (+5)`, `crust_untyped_fns 1024 -> 1029 (+5)`,
`crust_ptr_casts -52`). Splitting by commit history (`efc44a3ad..b31b10e6b` vs `b31b10e6b..19b89d6df`) shows that
**100% of the rise came from non-R3 work** (Phase H1b Wave 8 `5bed16fcf` / `b31b10e6b`, which dissolved 105 internal
`EeGameCpp` `O::` ops into direct functions and burned down `-221` `unsafe` in `ee_game`), while **R3's own share
across R3.5–R3.9, grid/specular, and visual fixes was +0 on every metric**:

| Slice | `c_types` | `raw_ptr_fns` | `int_dispatch` | `untyped_fns` | `ptr_casts` | `ee_fns` | Primary files |
|---|---:|---:|---:|---:|---:|---:|---|
| Non-R3 (`efc44a3ad..b31b10e6b`, H1b Wave 8) | +101 | +41 | +5 | +5 | -52 | 0 | `gamecpp/mod.rs` (+44/+14/0/+1), `gfxops_direct.rs` (+9/+17/+5/+2), `app_direct_ops.rs` (+10/+7/0/+2), `scenario_host.rs` (+9/0/0/0), `persist_save.rs` (+7/0/0/0), + 35 other `gamecpp/` files |
| **R3 (`b31b10e6b..19b89d6df`, R3.5–R3.9 + fixes)** | **+0** | **+0** | **+0** | **+0** | **+0** | **+0** | `ro_models.rs`, `ro_views.rs`, `ro_lists.rs`, `rts/frame.rs`, `app/minimap.rs` |
| **Total (`efc44a3ad..19b89d6df`)** | **+101** | **+41** | **+5** | **+5** | **-52** | **0** | |

Every R3 bridge and classic render-glue file in `ee_game` is slated for deletion in R4 (step 5 above), which will
drop `ee_game`'s crust well below `efc44a3ad`:

| `ee_game` file slated for R4 deletion | `unsafe_total` | `c_types` | `raw_ptr_fns` | `int_dispatch` | `untyped_fns` | `ptr_casts` | Role |
|---|---:|---:|---:|---:|---:|---:|---|
| `gamecpp/effect_host.rs` | 1 | 47 | 43 | 4 | 6 | 14 | Classic effect rasterizer host / `ee_dx7r_draw_polygon_array` |
| `gamecpp/gfxops_direct.rs` | 5 | 30 | 21 | 7 | 2 | 8 | Classic 2D/3D `ee_dx7r_draw_*` shims & R3 recorders |
| `gamecpp/rast.rs` | 1 | 12 | 21 | 1 | 0 | 2 | Classic `ee_dx7r_draw_terrain`/`water`/`model` wrappers |
| `gamecpp/render_object.rs` | 1 | 25 | 22 | 1 | 2 | 10 | Classic GE render-object dispatch glue |
| `gamecpp/render_to.rs` | 1 | 13 | 5 | 0 | 0 | 5 | Classic GE render-target / surface glue |
| `gamecpp/ro_lists.rs` | 0 | 8 | 0 | 0 | 1 | 5 | Render-object list bridge |
| `gamecpp/ro_models.rs` | 3 | 0 | 0 | 0 | 0 | 0 | R3 GE->`ModelDraws`/`EffectDraws` recorder bridge |
| `gamecpp/ro_views.rs` | 2 | 22 | 18 | 1 | 0 | 6 | R3 GE->`SkyDraw`/`TerrainFrame`/`WaterFrame` bridge |
| `rts/ge_direct.rs` | 23 | 22 | 16 | 1 | 3 | 17 | Classic GE screen/view clear & device glue |
| `rts/mouse_pointer.rs` | 1 | 10 | 4 | 0 | 0 | 5 | Classic pointer thread & save-under blit glue |
| `rts/frame.rs` (classic branches) | 0 | 0 | 0 | 0 | 0 | 0 | R3 `classic(pass)` dispatch & minimap seam |
| **Total R4-deletable render glue** | **38** | **189** | **150** | **15** | **14** | **72** | |

### R4 Deletion Inventory (audited against `crates/ee_game/` under `render.engine=wgpu`)

Audit of every remaining call into `ee_render::{dx7, ge, gx}` from `crates/ee_game/src/`:

#### 1. 3D world passes — ZERO active DX7 draws under `render.engine=wgpu` (ready for R4 deletion)

| Pass | Classic DX7/GE entry points | Status under `render.engine=wgpu` | R4 action |
|---|---|---|---|
| Sky (`Pass::Sky`) | `rast.rs::draw_model` / `ee_dx7r_draw_model` via `gfx/ro_terrain.rs` | Skipped (`!sky`); drawn by `SkyPass` | Delete classic sky models/draws & `ro_views::te_sky_meshes` bridge |
| Terrain (`Pass::Terrain`) | `ee_dx7r_draw_terrain`, `ee_dx7r_draw_terrain_highlight`, `ee_dx7r_draw_terrain_grid`, `ee_dx7r_draw_grid_lines`, `ee_dx7r_draw_3d_line` | All skipped; drawn by `TerrainPass` (terrain + highlights + `Kind::Grid` lines/polylines) | Delete `dx7/draw_terrain.rs` draw calls, `rast.rs` terrain wrappers, `gfxops_direct::draw_3d_line` |
| Water (`Pass::Water`) | `ee_dx7r_draw_water` (`ro_views.rs::wa_render_scene`) | Skipped; drawn by `TerrainPass::draw_water` | Delete `dx7/draw_terrain.rs::draw_water_and_mark` & `rast.rs::draw_water` |
| Ground Shadows (`Pass::Shadows`) | `ee_dx7r_draw_model` via `gfx/shadows.rs` | Recorded to `ShadowDraws`, drawn by `ModelPass` | Delete classic shadow draw path |
| Models (`Pass::Models`) | `ee_dx7r_draw_model` (`gfxops_direct.rs:670`), `dx7/draw_ffi.rs::{GeModels, ge_model_state}` | Recorded to `ModelDraws`, drawn by `ModelPass` | Delete `dx7/draw_model.rs`, `ro_models.rs` GE bridge once models load directly into `MeshTable` |
| Effects (`Pass::Effects`) | `ee_dx7r_draw_polygon_array` (`effect_host.rs:1001`), `ee_dx7r_draw_model` | Recorded via `ro_models::record_batch` / `EffectDraws`, drawn by `EffectPass` | Delete `ee_dx7r_draw_polygon_array` & GE batch vertex/polygon arrays |
| In-world 2D (`Pass::World2d`) | `ee_dx7r_draw_rhombus` (`gfxops_direct.rs:541`), `ee_dx7r_draw_lines` (`gfxops_direct.rs:588,596`), `ee_dx7r_draw_text` | Recorded to `World2dDraws`, drawn by `World2dPass` | Delete `gfxops_direct.rs` 2D world draw shims |
| Minimap (`Pass::Overlay` / iced) | `app/minimap.rs` -> `renderer::minimap` (`MinimapDesc`) | Uploaded to GPU texture for iced HUD; classic bitmap path only when `ui_iced.hud=false` | Delete `screens/mm_direct.rs` bitmap draw after iced HUD replaces form 11 |
| Pointer (`Pass::Pointer`) | `gfx/mouse_frame.rs` save-under blits, `rts/mouse_pointer.rs` | Drawn as sprite by `PointerPass` after iced overlay | Delete `gfx/mouse_frame.rs` save-under & pointer thread |

#### 2. Non-draw GE/GX infrastructure in `ee_game` (R4 deletes or replaces)

- **Device/window/frame lifecycle**: `app_direct_ops.rs` (`ee_ge_initialize`, `ee_dx7r_activate_screen`, `ee_dx7sc_*`, `ee_ge_win_*`), `rts/graphics.rs` (`render_lobby` software blit, `gx::ffi::draw_into_frame`), `rts/ge_direct.rs`, `gamecpp/rast.rs`, `gamecpp/gfxops_direct.rs`, `gamecpp/render_to.rs`, `gamecpp/effect_host.rs` — replaced in R4 when `Renderer` owns the wgpu surface/device directly without GX.
- **Test hooks**: `fixture/poll.rs` (`gx::ffi::test_set_present_hook`, `test_read_frame`) — move directly onto `Renderer::capture`.
- **Sim/editor reads still on `ge/`**: `ge/tmobj.rs` (`EeGeTerrainMesh` visibility/stats in `ambient_io.rs`, `ro_views.rs`), `ge/physical*.rs` (model-triangle hit tests), `ge/pixel.rs` (`pack_float` in `app/minimap.rs`), `geval/values.rs` (save/load codecs in `sim_host.rs`) — keep or move to `ee_sim`/`ee_data` before deleting `ge/`.

#### 3. Old UI 2D & UI-owned draws — STAYS until `iced` Phase 3 deletes the old UI

- **Old UI 2D drawing**: `screens/editor_setlb_direct.rs` (`ee_dx7r_draw_rhombus`, `ee_dx7r_draw_bitmap`, `ee_dx7r_draw_lines`), `screens/tk_direct.rs` (`ee_dx7r_draw_rhombus`, `ee_dx7r_draw_lines`), `screens/mm_direct.rs` (`rast.draw_bitmap`), `screens/obj_direct.rs` (`rast.draw_bitmap`), `ge/list2d.rs` (`ee_dx7r_draw_{bitmap,lines,rhombus}` for `ee_ui` forms), `ge/game_hosts.rs` (`ee_dx7r_draw_text{,_clipped}`), `won_front.rs` / `won_glue.rs` (old WON lobby surfaces/bitmaps), `test_fixture.rs` (old UI widget inspection).
- **One UI-owned 3D control draw (routed in R4.3, classic fallback deleted in R4.4a)**: `screens/cu_direct.rs` (`cu_model_draw` in `EEUICCommandUnits`, the right-click command target marker drawn during `EEROUserInterface::RenderScene` UI polygon drawing) routes unconditionally through `gamecpp/ro_models.rs::draw_model` -> `Pass::Models` (`ModelDraws` / `ModelPass`). Zero 3D draws remain on DX7 anywhere in the codebase.

## Hand-off (2026-12-08, R3 complete — ready for R4)

### Where it stands

All nine R3 passes (R3.1 sky, R3.2 terrain + editor grid/polylines, R3.3 water, R3.4 models + rings + specular,
R3.5 ground shadows, R3.6 effects, R3.7 in-world 2D, R3.8 minimap GPU texture, R3.9 pointer sprite) are implemented
in `crates/ee_render/src/renderer/` with **0 `unsafe`**, **0 `repr(C)`**, and **0 crust**.

- **`render.engine: wgpu` is the default** in both `crates/ee_render/src/renderer/engine.rs` (`Engine::default()`
  and `Engine::from_index` fallback) and `crates/ee_game/src/app/settings.rs` (`mRenderEngine: 1`). `classic` stays
  selectable in `config.yaml` as the fallback for one main merge before R4 deletes it.
- **Visual parity**: `core` (27 shots) and `extended` (15 shots, covering world2d bars/placement/dragbox/labels/
  damaged-bldg, minimap check, pointer-3d, ortho, editor-grid, space/star-boxes, trilinear) all pass steady
  (`extended`: 15/15 shots `<= 0.0053%`, minimap `0.0000%`).
- **Cross-platform harness**: `world2d-dragbox` uses the game's own cross-platform fixture commands (`draghold` /
  `dragrelease` in `crates/ee_game/src/fixture/boxsel.rs`) with zero OS/X11 input injection; editor sessions park
  the pointer at `EDITOR_PARK` away from the bottom-left editor toolbar tabs so hover tooltips cannot flake shots.

### How the module is organised (`crates/ee_render/src/renderer/`)

- `engine.rs` `Engine` (`Classic | Wgpu`, default `Wgpu`, from `config.yaml` `render.engine`); `plan.rs` `Pass`
  (draw order: `Sky`, `Terrain`, `Water`, `Shadows`, `Models`, `Effects`, `World2d`, `Overlay`, `Pointer`) and
  `FramePlan` (`Pass::PORTED` includes all passes).
- `mod.rs` `Renderer`: currently co-located with GX's device (`gx::ffi::with_renderer(|r| ...)`; in R4 it takes sole
  ownership of the wgpu device/queue/surface). `begin_frame` / `end_frame` (`rts/frame.rs`), `run_pass(pass, targets)`
  draws each pass into the frame's colour/depth targets.
- `frame.rs` `FrameDesc`: typed CPU-side frame description per pass, unit-tested without a GPU device.
- `ids.rs` `Table<T>` / `Id<T>`: typed generational ids. `textures.rs` (`Textures`, PNG + MIP chains + A4R4G4B4
  cliff textures), `models.rs` (`MeshTable`, keyed by `MeshKey` with FNV-1a `content_hash`).
- Passes (each with its own WGSL and minimal pipeline state):
  - `sky.rs` (`SkyPass`)
  - `terrain.rs` + `terrain_pass.rs` (`TerrainPass`: terrain chunks, fog/ripple/wave window texture, highlights,
    `Kind::Grid` editor grid/polylines, and water)
  - `water.rs` (`WaterFrame`)
  - `models.rs` + `model_pass.rs` (`ModelPass`: GPU frame blending, instanced runs, D3D7 diffuse + Blinn-Phong
    specular, colour key, stage ops, address modes)
  - `shadows.rs` (`ShadowDraws`, rendered through `ModelPass`)
  - `effects.rs` + `effect_pass.rs` (`EffectPass`: batched camera/ground quads + 3D effect models in submission order)
  - `world2d.rs` + `world2d_pass.rs` (`World2dPass`: viewport-local HP/build bars, placement lines, selection box,
    floating labels via GPU text)
  - `minimap.rs` (`MinimapDesc` GPU texture for iced HUD)
  - `pointer.rs` (`PointerPass`: cursor sprite drawn last after iced overlay)
  - `quad.rs` (template), `capture.rs` (read-back), `stats.rs` (`EE_RENDER_STATS`).

### R4 Kickoff Checklist

Before deleting `ge/`, `dx7/`, and `gx/`, execute R4's prerequisite steps in order (see `### R4. Delete` and
`### R4 Deletion Inventory` above):
1. Load glTF straight into `MeshTable` in `openformats/` (removes `ro_models.rs` and `dx7/draw_ffi.rs` `GeModels`).
2. Move the four remaining sim/editor `ge/` reads (`ge/physical*.rs`, `ge/tmobj.rs` visibility, `ge/pixel.rs`
   `pack_float`, `geval/values.rs` save codecs) into `ee_sim` / `ee_data` and verify `oracle` seed 2 is identical.
3. Decide `screens/cu_direct.rs:173` (`cu_model_draw`): route through `ModelDraws` if R4 lands before `iced` Phase 3,
   or keep until `iced` Phase 3 deletes `cu_direct.rs`.
4. Leave old-UI 2D paths (`ee_ui` forms, `screens/*`, `ee_won_gui`, `render_lobby`) intact until `iced` Phase 3.
5. Move `Renderer` onto direct wgpu surface/device ownership and `Renderer::capture` (replacing GX present hooks),
   then delete `dx7/`, `gx/` emulation, `ge/` draw objects, the 11 `ee_game` render-glue files listed above, and
   the retired C++ goldens.

### Known Pitfalls to Watch in R4

- **Lock order**: `with_renderer` takes a mutex; read game/GE state outside it, then acquire once.
- **Depth ties**: GPU world-space depth vs classic CPU camera-space depth can differ by <0.003% where unit feet or
  building bases meet terrain.
- **Determinism (`oracle` seed 2)**: moving `ge/physical*.rs` and `ge/tmobj.rs` reads must not change any floating-
  point arithmetic or ordering visible to the simulation.
- **Cross-platform builds**: avoid redundant casts (`c_ulong as u32` breaks Windows clippy) and verify `tools/rust_build.py gate`
  plus `tools/port/unsafe_census.py --ratchet`.

### R4.3 Completion (2026-12-08, branch `r4-3-baseline-cu`)

- **Command-target 3D arrow routed to `wgpu`**: `crates/ee_game/src/screens/cu_direct.rs::cu_model_draw` was routed through `crates/ee_game/src/gamecpp/ro_models.rs::draw_model` into `Pass::Models` (`ModelDraws` / `ModelPass`) with zero added `unsafe` or crust (the temporary `classic` fallback was subsequently deleted in R4.4a). Zero 3D draws remain on DX7 anywhere in the codebase.
- **Capturing / comparing against a `classic` reference baseline (not committed)**:
  - Capture `core` (27 shots) and `extended` (15 shots) from pre-R4.4a commit `26b9d20d6` (the last commit before classic 3D removal) with `python3 -I tools/render_compare.py run --set core --label classic --config render.engine=classic --data <data-root> --into <baseline-dir>/core` (and `--set extended --into <baseline-dir>/extended`).
  - Run `wgpu` on the current build (`python3 -I tools/render_compare.py run --set core --label wgpu --data <data-root> --into <wgpu-dir>/core`) and compare with `python3 -I tools/render_compare.py compare <baseline-dir>/core <wgpu-dir>/core` (and likewise for `extended`).
- **Visual parity (`wgpu` vs saved `classic` baseline)**:
  - `extended` (15/15 steady): 14/15 shots `<= 0.0066%`, minimap `0.0000%` (3/3), `space-stars-farthest` `0.0408%`.
  - `core` (27/27 steady on Linux; `industrial-home-near` varies between ~0.002% and ~0.018% across runs and is unsteady on Windows runs from ambient animation/citizen noise): 24–25/27 shots `<= 0.0054%` (`map-sky-corner`, `map-sky-far`, `stone-fog-edge`, `stone-unexplored` `0.0000%`), `stone-home-farthest` `0.0309%`, `stone-volcano` `1.1363%` (expected particle noise floor).
- **Sim determinism**: `oracle` seed 2 exact match (`CT 3086 pt=43204 rng=65664aa9 oos=c2b4de7e`).

### R4.4a Completion (2026-12-08, branch `r4-4-delete-classic-3d`)

Deleted the obsolete classic 3D DX7/GE/GX rendering paths and `Engine::Classic` 3D fallbacks (`-5,040` net LOC across 34 files: `+227 / -5,267`) while preserving all old-UI 2D paths (`dx7/draw2d*`, `ge/list2d*`, `ge/game_hosts*`, `screens/*`, `ee_ui`, `ee_won_gui`, `render_lobby`) and `ge/`'s model store / `GameModels` / `GeModels`:

1. **`Engine::Classic` 3D fallback removal** (`a6c8341bd`, `f990f31da`): All 3D, in-world 2D, and pointer passes now run unconditionally on `wgpu` (legacy `render.engine: classic` config values remain accepted by `settings.rs` and map to `wgpu` for 3D). Deleted classic 3D/world2d `RastCmd`/`GfxCmd` variants and wrappers in `ee_game/src/gamecpp/{ro_views.rs, ro_lists.rs, ro_models.rs, ro_raster.rs, ro_units.rs, gfxops_direct.rs, rast.rs, render_object.rs, effect_host.rs}`, classic pointer save-under branches in `rts/graphics.rs`, and the classic fallback in `screens/cu_direct.rs`; routed standalone `ro_raster::model_draw` (selection rings & placement ghosts) through `ro_models::draw_model`.
2. **Dead DX7 3D modules deleted** (`1c239db58`): Deleted `dx7/draw_model.rs`, `dx7/draw_terrain.rs`, `dx7/draw_terrain/tests.rs`, all 8 dead 3D `ee_dx7r_draw_*` entry points, and 3D `DrawHost`/matrix/material helpers in `dx7/{draw.rs, draw_ffi.rs, gx.rs}`. Simplified `ee_dx7r_light_terrain` and `ee_dx7r_transform_to_camera` to gather `TerrainLights` and advance `water_time` directly with no per-frame CPU vertex transform/lighting loop.
3. **GX 3D shader/uniforms & GE terrain render buffers stripped** (`d9bfb7173`): Stripped the 8-light Blinn-Phong lighting, material, and 3D fog paths from GX's WGSL shader and uniform struct (`FixedFunctionUniform` 1,200 B -> 112 B, deleted `LightUniform`), leaving only the 2D textured/colored quad pipeline for the old UI. Removed dead classic 3D terrain render-vertex, polygon, skirt/cliff vertex, and material-list buffers/FFI from `ge/tmobj.rs` plus retired goldens (`gx/golden_{shaders,uniforms}.txt`, `ge/tmobj_golden.rs`, `ge/golden_gtm.txt`).

#### Census Before / After R4.4a (`26b9d20d6` -> `r4-4-delete-classic-3d`)

| Scope | `unsafe_blocks` | `unsafe_fn` | `unsafe_total` | `repr_c` | `test_unsafe` | `untyped_fns` | `int_dispatch` | `raw_ptr_fns` | `c_named_fns` | `ptr_casts` | `c_types` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `ee_render` before | 595 | 650 | 1249 | 42 | 383 | 223 | 112 | 839 | 467 | 381 | 1386 |
| `ee_render` after | 532 (`-63`) | 631 (`-19`) | 1167 (`-82`) | 36 (`-6`) | 362 (`-21`) | 219 (`-4`) | 108 (`-4`) | 811 (`-28`) | 453 (`-14`) | 358 (`-23`) | 1359 (`-27`) |
| `ee_game` before | 2090 | 401 | 2505 | 210 | 166 | 1029 | 1484 | 1475 | 1210 | 3028 | 4163 |
| `ee_game` after | 2090 (`0`) | 401 (`0`) | 2505 (`0`) | 210 (`0`) | 166 (`0`) | 1029 (`0`) | 1478 (`-6`) | 1462 (`-13`) | 1210 (`0`) | 3024 (`-4`) | 4155 (`-8`) |
| **Workspace TOTAL** | **5729 (`-63`)** | **2356 (`-19`)** | **8159 (`-82`)** | **724 (`-6`)** | **1514 (`-21`)** | **3996 (`-4`)** | **3305 (`-10`)** | **4882 (`-41`)** | **3858 (`-14`)** | **6258 (`-27`)** | **11449 (`-35`)** |

#### Verification
- `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `unsafe_census.py --ratchet 26b9d20d6`, `extern_c_classify.py --check --strict`: all PASS.
- Unit tests: `ee_render` 902 passed, `ee_game` 1,521 passed, `ee_sim` 2,664 passed (0 failed).
- `tools/gates.sh`: `GATES PASS` (`tour`, `ai-game` PT 10781, `lan-game` PT 2655/2655).
- `oracle` seed 2: exact match (`CT 3086 pt=43204 tick=43204 ms=2700250 rng=65664aa9 oos=c2b4de7e units=373/e960cc94 ai=73ed1e7a inputs=3`).
- `render_compare.py` (`wgpu` vs saved classic baseline):
  - `extended` (15/15 steady `yes/yes`): 14/15 shots `<= 0.0066%`, `space-stars-farthest` `0.0408%`, minimap `0.0000%` (3/3).
  - `core` (27/27 steady `yes/yes`): 25/27 shots `<= 0.0054%` (`map-sky-corner`, `map-sky-far`, `stone-fog-edge`, `stone-unexplored` `0.0000%`), `stone-home-farthest` `0.0309%`, `stone-volcano` `0.9252%` (particle noise floor).

#### Remaining Prerequisites Before Deleting `ge/` & Old-UI 2D
- **R4.1b (renderer-owned model description walk) — COMPLETE** (see below).
- **R4.2b (sim-owned collision geometry) — COMPLETE** (`0bd050725`, `ee_sim::geom::collision::CollisionStore`).
- **R4.4b (GE model/physical bridge deletion) — COMPLETE** (see below).
- **`iced` Phase 3 (old-UI 2D retirement)**: Keep `dx7/draw2d*`, `gx` 2D textured quad/blit/text paths, `ge/list2d*`, `ge/game_hosts*`, `ee_ui`, `ee_won_gui`, `render_lobby`, and `test_fixture.rs` until `iced` Phase 3 removes the old UI.

### R4.1b Completion (2026-12-08, branch `r4-1b-renderer-model-walk`)

Moved model mesh/LOD/bounds/internal-transform hierarchy walking onto a pure safe Rust, renderer-owned `ModelStore` (**0 `unsafe`, 0 `repr(C)`, 0 crust** inside `crates/ee_render/src/renderer/`), while per-frame node draw state (graphics transforms, scales, opacities, animation frames, and material/texture overrides) is still read from GE (`EeGeModel` / `EeGeMat` / `EeGeTexture`) in `ro_models.rs` until the next step moves per-frame draw state off GE:

1. **Renderer-owned `ModelStore` & `LoadedModel` hierarchy** (`crates/ee_render/src/renderer/{gltf_mesh.rs, model_store.rs, mod.rs}`):
   - Enriched `LoadedNode` / `LoadedMaterial` with per-frame bounding radii (`frame_radii`), local bounding boxes (`frame_boxes: Vec<ModelBounds>`), per-frame internal transforms (`internal_transforms`), per-LOD ranges, and full material properties (diffuse, opacity, specular, specular power, texture, MIP bias, address mode, colour/alpha stage ops).
   - Added `ModelStore` (keyed by typed `ModelId = Id<LoadedModel>` plus opaque transition handles distinguishing static glTF models from dynamic/procedural models), `ModelView` (pure safe Rust perspective frustum & orthographic box visibility + screen `pixel_size` matching `ge/rastobj.rs` bit-for-bit), `NodeDrawState` / `MaterialDrawOverride`, and recursive `record_model` / `record_model_for` emitting `ModelPiece` directly from preloaded `MeshId`s.
2. **Lifecycle hooks, lazy procedural sync & `ro_models.rs` switch** (`crates/ee_render/src/ge/modobj.rs`, `crates/ee_game/src/gamecpp/{ro_models.rs, map.rs}`, `crates/ee_game/src/rts/frame.rs`):
   - `EeGeModel::store_loaded` registers root glTF models into `Renderer`'s `ModelStore` at load; `EeGeModel::destroy` unregisters them; `Renderer::clear_meshes` is wired into active map teardown (`gamecpp/map.rs::map_destroy` via `rts/frame.rs::clear_meshes`) to clear `MeshTable`, `ModelStore`, and GPU mesh buffers between games.
   - Removed `GeModels::new` / `model_pieces` / `piece` from `ro_models.rs` and switched all model, shadow, effect-model, and standalone `draw_model` passes to walk `ModelStore` (`record_model_for`). Static glTF models walk directly with preloaded `MeshId`s (zero `EeGeModel::mesh_key` or `EeGeModel::mesh_data` per frame; then `ge_mesh_key` / `ge_mesh_data` in `dx7/draw_ffi.rs`); procedural/dynamic models and UV-scrolled effect models reuse cached `LoadedModel` entries via `sync_dynamic_model` whenever their `MeshKey`s are unchanged and extract `EeGeModel::mesh_data` lazily on `MeshTable` misses only.
3. **Tests & Verification**:
   - Added 4 CPU + llvmpipe GPU unit tests in `crates/ee_render/src/renderer/model_tests.rs` verifying multi-node hierarchy transform/scale composition and culling, root LOD selection & orthographic culling, material/specular/override & handle lifecycle, and GPU rendering of `ModelStore` models + shadows without `GEModel`.
   - `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets -- -D warnings`, `extern_c_classify.py --check --strict`, `unsafe_census.py --ratchet cb11961b3` (`ee_game` `unsafe_blocks` `-1`, `unsafe_total` `-1`, `+0` crust across workspace): all PASS.
   - Unit tests: `ee_render` 907 passed, `ee_game` 1,521 (+ 6 integration) passed (0 failed).
   - `tools/gates.sh`: `GATES PASS` (`tour`, `ai-game` PT 11109, `lan-game` PT host=2669 joiner=2659).
   - `oracle` seed 2: bit-for-bit identical (`CT 3086 pt=43204 tick=43204 ms=2700250 rng=65664aa9 oos=c2b4de7e units=373/e960cc94 ai=73ed1e7a inputs=3`).
   - `render_compare.py` (`wgpu` vs saved classic baselines):
     - `extended` (15/15 steady `yes/yes`): 14/15 shots `<= 0.0066%`, `space-stars-farthest` `0.0408%`, minimap `0.0000%` (3/3).
     - `core` (27/27 steady `yes/yes`): 25/27 shots `<= 0.0054%` (`map-sky-corner`, `map-sky-far`, `stone-fog-edge`, `stone-unexplored` `0.0000%`), `stone-home-farthest` `0.0309%`, `stone-volcano` `1.0640%` (particle noise floor).

### R4.2b Completion (2026-12-08, `ee_sim` Collision Geometry)

Moved model-triangle collision/picking geometry into `ee_sim::geom::collision::CollisionStore` (world-owned with generational `CollisionModelId` handles, removing global collision state and preserving bit-exact hit-test arithmetic):

- `CollisionStore` stores per-node frame vertices, triangle indices, bounding spheres/boxes, and internal transforms keyed by generational `CollisionModelId`, with `gfx/pick_walk.rs::PickModels` reading directly from `CollisionStore` instead of `ge/physical_walk.rs`. Entries live for the lifetime of their owning `EeGeModel` (`insert_or_replace` in `EeGeModel::store_loaded`, per-model `remove` in `EeGeModel::destroy`) and are NOT cleared by `World::clear()` because persistent unit/building models outlive a single game.
- Restored synthetic LCG differential collision goldens (`golden_physical*.txt`) verifying ray/line-segment and model-vs-model hit tests against the original arithmetic across frames and sub-model hierarchies, paired with real decoded glTF differential collision tests in `crates/ee_render/src/openformats/find_tests.rs`, with `oracle` seed 2 bit-for-bit identical.

### R4.4b Completion (2026-12-08, branch `r4-4b-delete-ge-bridge`)

Deleted the retired `dx7/draw_ffi::GeModels` bridge, `ge/physical_walk` (`GameModels`), dead `ge/`/`geval/` 3D wrappers & retired goldens, and unused 3D render-glue bridges in `ee_game` (`-2,110` net LOC across 25 files: `+106 / -2,216` over `4dd7fa3b3`):

1. **`dx7/draw_ffi::GeModels` & dead DX7 3D helpers deleted** (`be66ea9f1`, 2 files, `+5 / -163`): Removed the retired `GeModels` `ModelSource` bridge, its `Host` model/material hierarchy query helpers, and the unused `ee_dx7r_set_viewport` wrapper now that `ModelStore` owns model hierarchy walking (R4.1b).
2. **`ge/physical_walk` & dead `ge/`/`geval/` 3D wrappers deleted** (`1be5c55bf`, 16 files, `+51 / -1,954`): Switched `gfx/pick_walk.rs::PickModels` directly onto `ee_sim::geom::collision::CollisionStore` and deleted `ge/physical_walk.rs` (`GameModels`, `ee_ge_physical_*`), its retired goldens (`golden_physical*`, `golden_physical_walk*`), `ee_ge_mod_triangle`, dead `ge/tmobj.rs` wrappers, dead `ge/rastobj.rs` 3D visibility methods and `golden_grast.txt`, and unused `geval/values.rs` transform/orientation codecs.
3. **Dead 3D batch polygon array & render-glue bridges trimmed** (`a719e358b`, 7 files, `+50 / -99`): Removed the unused `BATCH_POLYGONS` GE polygon array from `gamecpp/effect_host.rs` (`EffectPass` generates quad indices directly), simplified obsolete `bool` classic-fallback returns on `ro_models::{record_batch, bar_set, bar_draw, record_placement_lines, record_label}` to `()`, and narrowed internal helpers in `ro_views.rs` and `rts/frame.rs`.

#### Census Before / After R4.4b (`4dd7fa3b3` -> `r4-4b-delete-ge-bridge`)

| Scope | `unsafe_blocks` | `unsafe_fn` | `unsafe_total` | `repr_c` | `test_unsafe` | `untyped_fns` | `int_dispatch` | `raw_ptr_fns` | `c_named_fns` | `ptr_casts` | `c_types` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `ee_render` before | 532 | 631 | 1167 | 36 | 362 | 219 | 108 | 811 | 453 | 358 | 1359 |
| `ee_render` after | 512 (`-20`) | 618 (`-13`) | 1134 (`-33`) | 36 (`0`) | 343 (`-19`) | 215 (`-4`) | 108 (`0`) | 796 (`-15`) | 438 (`-15`) | 350 (`-8`) | 1338 (`-21`) |
| `ee_game` before | 2089 | 401 | 2504 | 210 | 166 | 1029 | 1478 | 1462 | 1209 | 3022 | 4155 |
| `ee_game` after | 2089 (`0`) | 401 (`0`) | 2504 (`0`) | 210 (`0`) | 166 (`0`) | 1029 (`0`) | 1478 (`0`) | 1462 (`0`) | 1208 (`-1`) | 3021 (`-1`) | 4155 (`0`) |
| **Workspace TOTAL** | **5708 (`-20`)** | **2343 (`-13`)** | **8125 (`-33`)** | **724 (`0`)** | **1495 (`-19`)** | **3992 (`-4`)** | **3305 (`0`)** | **4867 (`-15`)** | **3841 (`-16`)** | **6247 (`-9`)** | **11428 (`-21`)** |

#### Verification
- `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --no-deps --all-targets -- -D warnings`, `unsafe_census.py --ratchet 4dd7fa3b3`, `extern_c_classify.py --check --strict`: all PASS.
- `tools/build_game.py` & `tools/build_game.py --test-profile`: both PASS.
- Unit tests (`--test-threads=1`): `ee_data` 127 passed, `ee_game` 1,521 (+ 6 integration) passed, `ee_render` 900 passed, `ee_sim` 2,668 passed (0 failed).
- `tools/gates.sh`: `GATES PASS` (`tour`, `ai-game` PT 10979, `lan-game` PT host=2666 joiner=2666).
- `oracle` seed 2: exact match (`CT 3086 pt=43204 tick=43204 ms=2700250 rng=65664aa9 oos=c2b4de7e units=373/e960cc94 ai=73ed1e7a inputs=3`).

#### Remaining Live 3D GE Sources (NOT Old-UI 2D)
Until per-frame 3D draw state and terrain visibility move off `ge/`, these modules remain **live 3D model, texture, and terrain data sources**:
- `ge/modobj.rs`, `ge/manobj.rs`, `ge/texobj*.rs`, `ge/smallobj.rs`, `ge/cppobj.rs`, and `geval/vertarr.rs`: still hold live 3D `EeGeModel` per-frame transforms/animation/materials/textures and procedural vertex/polygon arrays read by `ro_models.rs` (via typed `EeGeModel::{mesh_key, mesh_data, build_loaded_node}` on procedural/dynamic cache misses).
- `ge/tmobj.rs`: still holds registered `GETextureSet` lookups (`db_media.rs:36`), texture-set/global water setup (`map.rs:18/88`), and the per-frame camera-frustum visible tile window (`gfxops_direct.rs:152`), plus `ge/tmobj.rs` itself until `EeGeTerrainMesh` is retired. (`effect_host.rs::volcano_light`, `db_media.rs` pixel unpacking, and `calamity_io.rs` value codecs have moved directly onto `ee_sim::terrain::TerrainField`, `ee_data::pixel`, and `ee_data::value_codecs`.)

#### Remaining Old-UI 2D Items Kept for `iced` Phase 3
- `dx7/draw2d*` & `gx` 2D textured/colored quad, blit, and CPU text surfaces.
- `ge/list2d*`, `ge/game_hosts*`, and `ge/rastobj.rs` (2D rasterizer state).
- `ee_ui` forms, `ee_won_gui`, `screens/*` (`editor_setlb_direct.rs`, `tk_direct.rs`, `mm_direct.rs`, `obj_direct.rs`, `cu_direct.rs`), `won_front.rs` / `won_glue.rs`, `rts/graphics.rs::render_lobby`, and `test_fixture.rs`.

#### Visual Parity (`wgpu` vs Saved Classic Baselines)

**`extended` (15/15 steady `yes/yes`, 14/15 `<= 0.0066%`, minimap `0.0000%` 3/3):**

| Shot | PT | Diff % | Max Δ | Steady (A/B) | Minimap Δ |
|---|---:|---:|---:|:---:|---:|
| `editor-grid-mid` | 0 | 0.0010% | 204 | yes/yes | — |
| `editor-grid-far` | 0 | 0.0006% | 147 | yes/yes | — |
| `world2d-labels` | 60 | 0.0066% | 161 | yes/yes | — |
| `ortho-home-mid` | 60 | 0.0061% | 109 | yes/yes | — |
| `ortho-home-far` | 60 | 0.0002% | 86 | yes/yes | — |
| `space-home-mid` | 60 | 0.0026% | 132 | yes/yes | — |
| `space-home-far` | 60 | 0.0006% | 95 | yes/yes | — |
| `space-stars-farthest` | 60 | 0.0408% | 29 | yes/yes | — |
| `trilinear-home-near` | 60 | 0.0020% | 144 | yes/yes | — |
| `trilinear-home-far` | 60 | 0.0002% | 86 | yes/yes | — |
| `world2d-bars` | 1000 | 0.0057% | 136 | yes/yes | 0.0000% |
| `pointer-3d` | 1000 | 0.0054% | 136 | yes/yes | 0.0000% |
| `world2d-placement` | 1000 | 0.0043% | 151 | yes/yes | — |
| `world2d-dragbox` | 1000 | 0.0057% | 136 | yes/yes | — |
| `world2d-damaged-bldg` | 1000 | 0.0057% | 136 | yes/yes | 0.0000% |

**`core` (27/27 steady `yes/yes` on Linux; `industrial-home-near` varies ~0.002%–0.018% across runs and is unsteady on Windows runs from ambient animation/citizen noise; 24/27 `<= 0.0054%`, `industrial-home-near` `0.0179%` in this capture, `stone-home-farthest` `0.0309%`, `stone-volcano` `0.9252%` particle noise floor):**

| Shot | PT | Diff % | Max Δ | Steady (A/B) |
|---|---:|---:|---:|:---:|
| `editor-mid` | 0 | 0.0003% | 23 | yes/yes |
| `editor-far` | 0 | 0.0004% | 55 | yes/yes |
| `editor-hills` | 0 | 0.0004% | 31 | yes/yes |
| `editor-brush` | 0 | 0.0003% | 71 | yes/yes |
| `industrial-home-near` | 60 | 0.0179% | 110 | yes/yes |
| `industrial-home-far` | 60 | 0.0006% | 85 | yes/yes |
| `middle-home-near` | 60 | 0.0033% | 194 | yes/yes |
| `middle-home-far` | 60 | 0.0016% | 112 | yes/yes |
| `nano-home-near` | 60 | 0.0018% | 202 | yes/yes |
| `nano-home-far` | 60 | 0.0017% | 40 | yes/yes |
| `map-coast` | 60 | 0.0019% | 52 | yes/yes |
| `map-water` | 60 | 0.0002% | 23 | yes/yes |
| `map-island` | 60 | 0.0011% | 50 | yes/yes |
| `map-sky-corner` | 60 | 0.0000% | 1 | yes/yes |
| `map-sky-far` | 60 | 0.0000% | 1 | yes/yes |
| `map-forest` | 60 | 0.0014% | 49 | yes/yes |
| `map-home-later` | 3600 | 0.0005% | 86 | yes/yes |
| `map-overview` | 3600 | 0.0006% | 82 | yes/yes |
| `stone-home-near` | 60 | 0.0020% | 144 | yes/yes |
| `stone-home-mid` | 60 | 0.0054% | 136 | yes/yes |
| `stone-home-far` | 60 | 0.0002% | 86 | yes/yes |
| `stone-home-farthest` | 60 | 0.0309% | 69 | yes/yes |
| `stone-fog-edge` | 60 | 0.0000% | 2 | yes/yes |
| `stone-unexplored` | 60 | 0.0000% | 2 | yes/yes |
| `stone-later-mid` | 1200 | 0.0054% | 136 | yes/yes |
| `stone-volcano` | 1240 | 0.9252% | 162 | yes/yes |
| `stone-volcano-later` | 1320 | 0.0001% | 52 | yes/yes |

### R4.5a Completion (2026-12-08, branch `r4-5a-draw-state-off-ge`)

Replaced address-keyed `ModelStore` handles with generational `ModelId`s stored on `EeGeModel`, introduced instance-level `ModelDrawState` + sparse `NodeOverride` with pure-safe `compose_graphics_transform`, and moved `cu_direct.rs` per-frame draw state off `GEModel` (keeping `crates/ee_render/src/renderer/` at **0 `unsafe`, 0 `repr(C)`, 0 crust**):

1. **Typed generational `ModelId` replacing `by_handle: HashMap<u64, ModelId>`** (`664041534`, refined in R4-C / R4-D):
   - Removed `by_handle: HashMap<u64, (ModelId, bool)>` from `ModelStore` (`crates/ee_render/src/renderer/model_store.rs`) and replaced handle-keyed APIs with direct generational `ModelId` (`Id<LoadedModel>`) operations (`insert`, `insert_dynamic`, `update_dynamic`, `is_static`, `is_dynamic`, `matches_keys`, `remove`, `clear_dynamic`). `update_dynamic` never overwrites or flips a static slot (allocating a distinct dynamic `ModelId` instead); `91019c9eb` fixed the `stone-volcano-later` crater regression (`0.8915% -> 0.0005%` on Windows) by preventing `RecordTarget::Effects` draws from overwriting a static model's shared `ModelStore` slot. `clear_dynamic_meshes()` drops dynamic/procedural models and their meshes on map teardown while retaining persistent static models across games; `unregister_model` removes the `ModelStore` slot immediately and leaves its CPU/GPU meshes until the next `clear_dynamic_meshes()`.
   - Added separate `render_model_id: Option<ModelId>` (static) and `dynamic_render_model_id: Option<ModelId>` (dynamic/effect) handles on `EeGeModel` (`crates/ee_render/src/ge/modobj.rs`). `store_loaded` marks root models `static_loaded = true` and registers immediately when DirectDraw is active (or lazily as static on first draw via `Renderer::register_static_loaded` if preloaded before DirectDraw exists, while keeping headless `ee-sim` allocation-free); `EeGeModel::destroy` unregisters via `with_initialized_renderer` so post-teardown destruction does not leak `ModelStore` slots.
   - `with_exposed_provenance_mut` moved into `EeGeModel::sub_model_ptrs` (`modobj.rs`); `cppobj::counted(usize)` and `tex_addr: usize` remain in `ro_models.rs` until R4.5b replaces GE handles with renderer `TextureId`s.
2. **Instance-level `ModelDrawState`, sparse `NodeOverride`, and `cu_direct.rs` off `GEModel`**:
   - Replaced per-node recursive `NodeDrawState` in `model_store.rs` with instance-level `ModelDrawState` (world/pre transform, scale, opacity, current/next frame, fraction, root material overrides, sparse `node_overrides: Vec<NodeOverride>`) and pure-safe `compose_graphics_transform` matching `model_geom::graphics_transform` bit-for-bit.
   - Simplified `ro_models.rs`: deleted `FlatDrawNode` and per-frame `NodeDrawState` tree reconstruction; static models without sub-models skip the `EeGeModel` sub-model walk, while models with sub-models still run a per-frame sub-model BFS collecting `NodeOverride`s (including non-sparse material overrides whenever sub-models have materials). Per-frame `ge_model_state`, `read_mats`, and `with_renderer` mutex locks remain until R4.5b moves per-frame draw state off GE (steady-frame `te_texture_named` string lookups and per-draw `MeshKey` vertex re-hashing were eliminated in R4.5b Step 1).
   - Added `ro_models::draw_model_with_state` and moved `screens/cu_direct.rs` (`cu_model_scale`/`cu_model_draw`) onto `CuState::model_scale` + `ModelDrawState` (removing 4 `unsafe` GE calls and the obsolete `cu_model_{frame,transform,prepare}` stubs).
   - Added `model_draw_state_propagates_animation_and_composes_sparse_overrides`, `clear_dynamic_meshes_retains_static_models_and_drops_dynamic`, `update_dynamic_never_overwrites_static_slot`, and `lazy_static_registration_and_unregister_lifecycle` unit tests in `model_tests.rs`.

#### Census Before / After R4.5a (`a59faffa3` -> `r4-5a-draw-state-off-ge`)

| Scope | `unsafe_blocks` | `unsafe_fn` | `unsafe_total` | `repr_c` | `test_unsafe` | `untyped_fns` | `int_dispatch` | `raw_ptr_fns` | `c_named_fns` | `ptr_casts` | `c_types` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `ee_render` | 512 (`0`) | 618 (`0`) | 1134 (`0`) | 36 (`0`) | 343 (`0`) | 212 (`-3`) | 108 (`0`) | 765 (`-31`) | 438 (`0`) | 347 (`-3`) | 1301 (`-37`) |
| `ee_game` | 2086 (`-3`) | 401 (`0`) | 2501 (`-3`) | 210 (`0`) | 166 (`0`) | 1029 (`0`) | 1478 (`0`) | 1462 (`0`) | 1208 (`0`) | 3021 (`0`) | 4154 (`-1`) |
| **Workspace TOTAL** | **5705 (`-3`)** | **2343 (`0`)** | **8122 (`-3`)** | **724 (`0`)** | **1495 (`0`)** | **3989 (`-3`)** | **3305 (`0`)** | **4836 (`-31`)** | **3841 (`0`)** | **6244 (`-3`)** | **11390 (`-38`)** |

#### Verification
- `cargo fmt --all -- --check`, `cargo clippy --offline --workspace --no-deps --all-targets -- -D warnings`, `unsafe_census.py --ratchet a59faffa3`, `extern_c_classify.py --check --strict`: all PASS.
- `tools/build_game.py` & `tools/build_game.py --test-profile`: both PASS.
- Unit tests (`--test-threads=1`): `ee_render` 902 passed, `ee_game` 1,540 (+ 6 integration, 2 ignored) passed, `ee_sim` 2,671 (1 ignored) passed (0 failed).
- `tools/gates.sh`: `GATES PASS` (`tour`, `ai-game` PT 10888, `lan-game` PT host=2669 joiner=2669).
- `oracle` seed 2: exact match (`CT 3086 pt=43204 tick=43204 ms=2700250 rng=65664aa9 oos=c2b4de7e units=373/e960cc94 ai=73ed1e7a inputs=3`).
- `render_compare.py` (`wgpu` vs saved classic baselines at `1280x1024x24`):
  - `extended` (15/15 steady `yes/yes`): 14/15 shots `<= 0.0066%`, `space-stars-farthest` `0.0408%`, minimap `0.0000%` (3/3).
  - `core` (27/27 steady `yes/yes`): 25/27 shots `<= 0.0054%` (`map-sky-corner`, `map-sky-far`, `stone-fog-edge`, `stone-unexplored` `0.0000%`, `industrial-home-near` `0.0019%`), `stone-home-farthest` `0.0309%`, `stone-volcano` `1.0489%` (particle noise floor).

#### R4.5b Step 1 Progress (`36b992b3f` + review fixes)
- **Positive-only `TextureId` cached on `EeGeTexture` (`crates/ee_render/src/ge/texobj_tex.rs`, `crates/ee_game/src/gamecpp/ro_models.rs`)**:
  - Cached `cached_render_texture: Option<TextureId>` on `EeGeTexture` (positive-only — never negatively caches `None`, so unnamed/unloaded textures retry cleanly on subsequent frames), invalidated on `construct_on_surface`, `set_surface`, `ee_ge_tex_load`, `ee_ge_tex_recreate`, `ee_ge_tex_set_frame` (all formats), `NumMipLevelsToDrop` changes, and `destroy`.
  - Updated `ro_models::{record_for, draw_model_with_state, record_batch}` to resolve model and effect-batch material textures in O(1) via `EeGeTexture::cached_render_texture()`, eliminating per-frame `te_texture_named` string lookups and extra per-draw `with_renderer` locks on steady frames.
- **Typed `EeGeModel` mesh builders & cached `MeshKey` (`crates/ee_render/src/ge/modobj.rs`, `crates/ee_render/src/geval/vertarr.rs`)**:
  - Moved mesh key/data extraction off `dx7/draw_ffi.rs` onto typed `EeGeModel::{mesh_key, mesh_data, build_loaded_node}` shared by `record_for`, `draw_model_with_state`, and `modobj_tests`.
  - Cached `MeshKey` on `EeGeModel` against per-array write revisions on `StandardVertexArray`, `StdColorVertexArray`, and `PolygonArray` (plus explicit invalidation on `allocate`/`store_loaded`/`compute_bounding_volumes`/`compute_normals`/`remove_model_scale`) so steady dynamic/Effects/`draw_model_with_state` frames skip per-draw vertex/index hashing.
- **Regression guards**:
  - Added `stone-volcano-later` crater region assertion `[385, 200, 505, 282]` (`<= 0.50%`; a Linux-capture box that missed the Windows crater, replaced by the scene-located glow check in R4.5b Step 1 crater fix below) to `tools/render_compare.py`, `ro_models::tests::effects_target_routes_static_model_through_dynamic_slot_without_touching_static_id`, and `model_tests::two_games_clear_dynamic_meshes_preserves_static_draw_share_unlike_0acc2ec91` (proving `0acc2ec91`'s `ModelStore::clear()` drops Game 2's static draw share to `0`, failing `two-games`).

#### R4.5b Step 1 crater fix (branch `r4-crater-fix`)
- **Symptom:** on Windows `stone-volcano-later` drew the crater pale grey (`0.8621%`, all in the crater) from `36b992b3f` through `d94d72fd4`; Linux was fine. The old crater box `[385, 200, 505, 282]` was picked on Linux's 1280x1024 captures and saw grass in Windows' 1382x866 ones, so it passed every broken Windows build.
- **Bisect (Windows, `stone` session):** `88d26caef` good (`0.0005%`); `4ac12c31e` (= the iced2 merge `539745581` plus tests) bad; `ce89107de`, `bb2ef4d25`, `36b992b3f`, `d94d72fd4` bad. The culprit merge touches no renderer code, and debug logging alone flipped the result either way: the symptom followed the heap, not the code.
- **Root cause:** the effect render queues (`gfx/effect_obj.rs`, the original's `gEffectQueues`: `std::map<GETexture*, ...>`) drew a pass's effects grouped per texture in texture *address* order. In the crater's pass 6 the order was `sfx_lavaglow` (additive red glow), `sfx_smokepuff` (alpha smoke), `sfx_firetrail` when the bug showed, `sfx_smokepuff` before the glows in the reference: the smoke drawn after the glow covered its red (the frames differ only in red). A third order (`firetrail`, `smokepuff`, `lavaglow`) gave the `0.0480%` variant seen in some runs (smoke puffs over the crater grey instead of red).
- **Fix:** `EffectDraws::draw_order` draws each effects flush's additive quad batches (`Blend::Add`, no depth write) after its other draws, in submission order (they commute, so the queue order no longer matters, and it is the reference look); the queues group by texture in first-queued order instead of address order (no address orders anything). Tests: `draw_order_puts_additive_glows_after_blended_smoke_and_models`, the GPU test `additive_glow_over_blended_smoke_keeps_its_red_whatever_the_submission_order`, and `the_render_queues_keep_queue_order_not_texture_address_order_and_release_their_references` (fails on the address order).
- **Check:** `render_compare.py`'s crater check now locates the glow in the reference capture (largest glowing-red patch in the 5-80% height band) and fails above `5%` differing or when the reference has no glow; on Windows it reads `100%` FAIL on `4ac12c31e`, `ce89107de`, `bb2ef4d25`, `d94d72fd4` and the earlier `R4D` run, `0%` PASS on `88d26caef` and the fix (`tools/render_compare_tests.py`).
- **Census laundering undone:** `EeGeModel::mesh_data` is again an `unsafe fn`, the raw array dereferences in two documented `unsafe fn` accessors (`vertex_array`, `polygon_array`) shared with `mesh_key` (`ee_render` `unsafe_fn` `617 -> 620`, honest).

- **Checks (Windows, merged tip `r4-crater-fix`):** both builds link; clippy `-D warnings` and rustfmt clean; workspace tests pass except two load-sensitive tests untouched here (`gx::gpu::tests::device_dropped_bind_groups_stay_bounded_when_the_gpu_lags` passes alone and fails under concurrent load; `ee_net` `tokio_host` UDP/TCP tests fail while other harness sessions hold the LAN ports); census ratchet vs `origin/rust`: only `ee_render` `unsafe_fn 617 -> 620` (the restored boundary); `gates.sh` `GATES PASS` (tour, ai-game PT 10224 `alive_computers [2, 3]` `classic_lua` x2, lan-game PT 3209/3203); oracle seeds 2-7 equal to golden (598 digests); `two-games` PASS (static share 0.5 in both games, 0 rebuilds); editor exercise PASS. `core` vs `20261208-022505-A`: `stone-volcano-later` `0.0005%` (crater `0%` PASS, was `0.8621%`), all other shots `<= 0.0072%` but `stone-volcano` `1.4385%` (the rising cone's jitter draws a process-wide generator once per graphics queue, so its shape follows the frame count: seen on `88d26caef` too) and `industrial-home-near` `0.0237%` (an unpinned citizen animation, unsteady in both runs). `extended` vs `20261208-024233-A`: all `<= 0.0100%` but `world2d-placement` `0.4640%` (the HUD's new placement cost text, `House: Stone: 40 Wood: 50 (E)`, from `origin/rust`'s iced HUD, not the renderer).
- **`two-games` on `0acc2ec91`:** not run there: `0acc2ec91`'s renderer stats line has no `static` / `dynamic` / `dynamic_rebuilds` counters (they came with `b7d88f0d7`, after it), so `fixture_game.py`'s `assert_static_draws` could only fail with "no renderer stats lines recorded", not on the static draw share it checks. The evidence that the check catches `0acc2ec91`'s `ModelStore::clear()` stays the unit test `two_games_clear_dynamic_meshes_preserves_static_draw_share_unlike_0acc2ec91`; a live proof needs `0acc2ec91` with the counters backported.

#### Concrete Remaining R4.5b Steps (Deleting `modobj` / `manobj` / `vertarr` & 3D `smallobj` / `texobj`)
1. **Per-frame setters -> `ModelDrawState`**: switch `ee_render/src/gfx/{ro_units.rs, shadows.rs, effect_*.rs}` (via `gfx/raster_direct.rs`) from mutating `EeGeModel` transforms, frames, opacity, and sub-model offsets (`beam::stretch`/`unstretch`, `sub_model_offset`) to building `ModelDrawState` + sparse `NodeOverride` directly.
2. **Player colour & remaining `EeGeMat` reads**: resolve player-colour material indices and material overrides from `LoadedNode::materials` + `Textures` (`TextureId`), retiring `gfx/tags.rs::set_material_color`, `ro_models::read_mats`, and 3D `EeGeMat` usage.
3. **Procedural meshes through `MeshTable` / `ModelStore`**: migrate selection rings, placement ghosts, farm meshes, the command-target arrow (`screens/cu_direct.rs`), and effect quad batches (`gamecpp/{gfxops_direct.rs, effect_host.rs}`) to direct `MeshTable`/`ModelStore` builders, retiring `manobj::ee_ge_modman_create*` and `geval/vertarr`.
4. **(Done: r45i, below.) Metadata, tag points & picking off `GEModel`**: serve `Center`, `BoundingBoxes`, `FrameCount`, `FrameTagPoints`, `InternalTransforms`, `Parent`, `Name`, and `PlacedModel` visibility (`ee_game/src/gamecpp/{camera_host.rs, unit_class_host.rs, unit_gfx.rs, render_object.rs, ro_misc.rs, picker.rs, unit_objs.rs}`, `preload_media.rs`, `ee_render/src/gfx/{effect_reads.rs, gobj_media.rs, rfil.rs, units_lists.rs}`) from `LoadedModel` / `CollisionStore`.
5. **Split `smallobj` / `texobj`**: separate the old-UI 2D objects (`EeGeWin`, `EeGeText`, `EeGeFont`, 2D `texobj*` surfaces/sprites, kept until `iced` Phase 3) from the retired 3D material/texture objects (`EeGeMat`, 3D `EeGeTextureManager`).
6. **(Done for 3D: r45i, r45j below; vertarr stays for the 2D objects and the effect batches.) Delete `modobj` / `manobj` / `vertarr`**: once steps 1–5 land, delete `ge/modobj*.rs`, `ge/manobj*.rs`, `geval/vertarr*.rs`, and the remaining 3D `ro_models.rs` GE-read bridge.

### R4 Step 2 (leftover): Retiring `ge/tmobj.rs` (`EeGeTerrainMesh`) — inventory (2026-12-09, branch `r4-step2-tmobj`)

`EeGeTerrainMesh` is reached by every caller through a double box (the map's `terrain_mesh_handle: usize` -> a
boxed `GeTerrainMeshObj { rust: *mut EeGeTerrainMesh }`, read with `records::at_head_mut`), and its object reaches
its texture sets, textures and clock through a host function (`EeGeTmOp`, `tm_game_host`, `direct_op`). Every use:

| Caller | Reads / writes | Through |
|---|---|---|
| `ee_game gamecpp/map_more.rs` `terrain_mesh_new`/`terrain_mesh_delete` (map alloc/delete) | creates/destroys the object (texture sets deleted, terrain textures released) | `ge::game_hosts::ee_ge_tm_game_new`, `EeGeTerrainMesh::destroy`, `#[repr(C)] GeTerrainMeshObj` |
| `map_more.rs` `EE_UNITS_MAP_SAVE_MESH_LOAD` | the registered sets' validity (`TerrainField::load`) | `valid_texture_sets` via `records::ref_of(mesh_of(map))` |
| `map_more.rs` `EE_UNITS_MAP_SAVE_TERRAIN_LOAD`, `map.rs::terrain_mesh`, `screens/editor_selt_ffi.rs` (terrain load/unload) | a terrain's texture set by id (attach / detach textures) | the raw `GETerrainMesh*` -> `db_media::ee_gamecpp_db_terrain_mesh` -> `ee_ge_tm_texture_set` (`DbGeCmd::TerrainTextureSet`) |
| `map.rs::map_register_terrain_sets` | registers one texture set per terrain (`tset_make`, the C++-shaped `*mut *mut EeGeTextureSet`), then the global water state (`set_global_water_state`: water frames, 33x33 water texture grid, underwater colours) and the colour table | `ee_ge_tm_register_texture_set_out`, `MapCmd::{RegisterTextureSet, WaterAndColors}` |
| `map.rs::map_destroy`/`map_create_tiles` | the global water set id | `MeshRef::get(EeGeTmVal::GlobalWaterSetId)` |
| `render_object.rs::ee_gamecpp_ro_fn10e8d1` (terrain frame set-up) | sets the space-cliff textures, plans the visible frame (`update_visible_terrain`: references this frame's materials, releases the last's) | `RoCmd::UpdateTerrain`, `ee_ge_tm_set_space_cliff_textures`; `mesh_cliff_textures` (`EeGeTmVal::SpaceCliffTextureCount`) |
| `render_object.rs` (fill lists, glow, rows; 3 sites) | the visible tile rows | `mesh_visible_rows`/`mesh_visible_row` -> `RastCmd::{MeshGet, MeshVisibleRow}` -> `ee_ge_tm_get`, `ee_ge_tm_visible_row_parts` |
| `gfxops_direct.rs` `GfxCmd::{VisibleRect, GlowRows}` | bottom-left, tile dimensions, row count | `ee_ge_tm_get_pair`, `ee_ge_tm_get` |
| `rast.rs` `light_terrain`/`transform_to_camera` -> `dx7/draw_ffi.rs` | row count, visible water share | `ee_ge_tm_get(_f)` on a `*mut EeGeTerrainMesh` |
| `ro_views.rs::ee_gamecpp_te_frame_starting` | the fog of war (`update_fog_of_war`: point visibility, water/space shares) | `records::ref_mut(world_mesh())` |
| `ro_views.rs::te_terrain_frame` | the plan, the material map in draw order, the terrain window (fog + ripple), the colour table (`MeshPoints`) | `&EeGeTerrainMesh` from the snapshot's `mesh: usize` |
| `ro_views.rs::wa_water_frame` | the water materials' textures, the water colour, the plan | as above |
| `rts/render_objects.rs` (WATER, 0) | steps the water animation (shared static clock) | `EeGeTerrainMesh::update_water_animation(world_mesh())` |
| `render_object.rs::restart_frame_clocks` | TEST ONLY: restarts the shared water clock | `EeGeTerrainMesh::restart_water_animation` |
| `minimap.rs` `MiniMapIoHost::vertex_color` | the colour table | `records::at_head_mut::<EeGeTerrainMesh>` on a stored `*mut` |
| `ee_render renderer/terrain.rs::plan_window` | `EE_GE_TM_SIDE` | constant |
| `ee_render ge/tmobj_tests.rs` (7 tests, mock host) | creation, colour table, water state, frame reference/release, water steps, restart, out forms | the seams |
| `tools/harness/fixture_game.py` | comment only (`EE_SIM_CAPTURE` pins the texture order) | — |

There is no C++-captured golden left on the object (`ge/tmobj_golden.rs`/`golden_gtm.txt` were retired in R4.4a);
`ge/golden_visible.rs` pins the visible plan (`terrain_visible.rs`), which stays. The plan for this step:
`terrain_visible.rs`, `terrain_water.rs` and `terrain_volume.rs` move under `renderer/` (0 `unsafe`, used only by the
terrain's render state and the passes); the texture sets become a renderer type (`TerrainTextureSet`, texture
references through typed callbacks, not the C++ double box); the object becomes `renderer::terrain_state::TerrainRender`
owned by its map (a typed render slot on `ee_sim::world::Map`, no address), with typed accessors in place of
`EeGeTmVal` and the `ee_ge_tm_*` forwarders, the clock passed in, and its tests moved onto the new type.

### R4 Step 2 Completion: `EeGeTerrainMesh` retired (2026-12-09, branch `r4-step2-tmobj`)

What moved where:

- `ge/terrain_visible.rs`, `ge/terrain_water.rs`, `ge/terrain_volume.rs` -> `renderer/` (unchanged code; `ge/golden_visible.rs`
  still pins the plan).
- `ge/tmobj.rs` (`EeGeTerrainMesh`, `EeGeTmOp`, `EeGeTmVal`, the `ee_ge_tm_*` forwarders, `MeshPoints`) and
  `ge/texset.rs` (`EeGeTextureSet` behind a C++-shaped double box) -> `renderer/terrain_state.rs`:
  `TerrainRender` (texture sets, colour table, water animation, last visible plan, fog of war point visibility,
  material map) with typed methods; `TerrainTextureSet` (owned values, `Drop` releases); `TextureSetId`;
  `TextureRefs` (the GE texture reference counts as two safe fn pointers, `ge::game_hosts::GE_TEXTURE_REFS`;
  `unsafe` only where a texture enters: `TerrainTextureSet::set`, `TerrainRender::set_space_cliff_textures`);
  `RenderPoints` (the new renderer's `TerrainPoints`). The water clock is passed in (`update_water_animation(now)`).
  The visible rows/window/flags are read from the plan instead of being copied into fixed arrays.
- Ownership: `ee_sim::world::Map::render` (`MapRenderSlot`, an opaque `Box<dyn Any + Send>` the simulation never
  reads) replaces `terrain_mesh: usize`; `ee_game::gamecpp::rast::{attach_render_terrain, render_terrain_of[_mut],
  world_render_terrain[_mut]}` downcast it. The map drops it in `map_delete` (sets first, then the frame's
  textures, as `~GETerrainMesh`). `EeCxxTerrainMesh`, `GeTerrainMeshObj`, `tset_make`, `tm_game_host`,
  `ee_ge_tm_game_new` are gone.
- Callers: `map.rs` (registration, water state, colour table, water set id), `map_more.rs` (create/destroy, save
  load validity, terrain load), `db_media.rs` (attach/detach a terrain's textures to `&mut TerrainTextureSet`),
  `editor_selt_ffi.rs`, `render_object.rs` (visible frame, cliffs, rows, restart), `rts/render_objects.rs` (water
  step), `ro_views.rs` (fog, terrain and water frames; the snapshot keeps the map only), `minimap.rs` (colour
  table), `gfxops_direct.rs` (window, rows), `rast.rs` + `dx7/draw_ffi.rs` (light/ripple take the counts they read).
- Tests: the seven `tmobj_tests.rs` mock-host tests moved onto `TerrainRender` (`terrain_state_tests.rs`, eight
  tests: reference/release order, water state and steps, restart, frame references, fog, colours, cliffs). No
  C++-captured golden was left on the object.

Remaining GE ties: the textures are still GE texture addresses (`usize`) until GE's texture objects retire (R4.5b
step 5); `terrain_visible.rs` still uses `ge::texture::texture_set_slot` and `ge::viewport::GeViewport`.

#### Census (`origin/rust` 59bdf152c -> `r4-step2-tmobj`)

| Scope | `unsafe_blocks` | `unsafe_fn` | `unsafe_total` | `repr_c` | `test_unsafe` | `untyped_fns` | `int_dispatch` | `raw_ptr_fns` | `c_named_fns` | `ptr_casts` | `c_types` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `ee_render` | 0 | -24 | -23 | 0 | -7 | -3 | -1 | -23 | -15 | -9 | -26 |
| `ee_game` | -1 | 0 | -1 | -1 | 0 | 0 | 0 | -9 | 0 | -9 | -12 |
| `ee_sim` | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 | 0 |

Lines: `crates/` +949 / -1,459 (the moved files counted once each side).

#### Verification

- `tools/build_game.py` and `--test-profile`: both PASS. `cargo clippy --workspace --all-targets -D warnings`,
  `cargo fmt --check`: PASS. Tests: every crate passes (`ee_render` 914, `ee_game` 1,572 + 6, `ee_sim` 2,672, ...);
  two timing tests failed once under load and passed alone (`ee_net` `udp_lan_query_collect_datagrams_real_time_window`,
  `ee_render` `gx::gpu::tests::device_dropped_bind_groups_stay_bounded_when_the_gpu_lags`).
- `unsafe_census.py --ratchet origin/rust`: PASS.
- `oracle` seed 2: `sim capture: PASS (106 digests equal to golden_cpp.txt)`.
- `render_compare` against an `origin/rust` (57df47d6e) build of the same test profile, same data: every core shot
  0.0000% (`editor-*`, `map-*` incl. coast/water/island/sky, `stone-*` incl. fog/unexplored, `nano-*`,
  `industrial-home-far` 0.0001%, `map-overview` 0.0001%) except `middle-home-near` 0.0237% (a unit's animation,
  box 219,573-268,614) and the volcano shots, whose run-to-run modes are the base's own (two base runs: 0.0000% and
  1.4337% between themselves; the branch matches the second at 0.0000%). Extended: `world2d-labels`,
  `editor-grid-mid/far`, `space-home-mid/far`, `space-stars-farthest`, `ortho-home-mid/far`,
  `trilinear-home-near/far` 0.0000%. `ui-world2d` fails its PT 1000 halt on the base build too (the machine's load).
  Under load (other lanes' games on the software adapter) both builds sometimes capture a stale frame after a zoom
  (`GX: read-back ... timed out`); those shots were played again alone.
- `fixture_game.py --exercise editor`: PASS (base: PASS).
- `bash tools/gates.sh`: `GATES PASS` (`tour`; `ai-game` PT 10306, units [5, 30, 29], `classic_lua` x2; `lan-game`
  PT host=3290 joiner=3289). A first run concurrent with scene runs failed the tour's "no new frame presented"; the
  base build fails the same way under that load.

### R4.5b Steps 1–3 (2026-12-09, branch `r45b-drawstate`)

What moved:

- **Step 1, the draws' per-frame state** (`a14a3ae97`): the raster table's setters (`gfx/raster_direct.rs`:
  `model_transform`, `model_transform_scaled`, `model_pre_transform`, `model_scale`, `model_opacity`, `model_frame`,
  `model_tween`, the tracer beam's `stretch`/`unstretch`, the gate's `sub_model_offset`) and `GfxCmd::VolcanoPrepare`
  write the drawn model's root `ModelDrawState` (`EeGeModel::with_root_draw`: the setter's model's sub-model path
  up its `parent` links) instead of the GE model's `pre`/`post`/`graphics`, scale, opacity and frames. Every drawer
  (`gfx/ro_units.rs`, `shadows.rs`, `effect_*.rs`, `ro_terrain.rs`) goes through those setters, so none mutates GE
  draw fields any more. The state keeps the original's semantics, unit tested
  (`draw_state_setters_keep_the_originals_semantics_through_the_walk`): a value stays until set again (models are
  shared by every unit of a type: the original relied on it, e.g. `effect_shot` resets the opacity it set); the
  identity is stored as `None`; opacity, frames and fraction set on a node reach its own sub-models (the walk now
  inherits them from the parent node, not the root) and drop what was set below; the beam's stretch is a frame-0
  internal-transform override (`NodeOverride::internal_frame0`). `model_prepare` is a no-op: the walk composes every
  transform (`compose_graphics_transform`), for procedural models too (their explicit GE graphics transforms are no
  longer read). `ro_models::record_for` clones the root's state: no per-sub-model transform or scale reads.
- **Step 2, the colours** (`1a7ef71af`): `model_color`, `model_material_opacity` and the graphic objects' player
  colour (`EeGfxGraphicTags::set_color` -> `TagModels::set_material_color`) set `MaterialDrawOverride`s in the same
  state (`set_material_color`/`set_material_opacity`, at the material's sub-model path); `ro_models` lays them over
  the GE materials field by field (`lay_materials`). The GE material colours are written only at load.
- **Step 3, the effect quad batches** (`238afe2f1`, `fb420048d`, `40561fb7a`): `gfx/effect_batch.rs` keeps both
  batches' vertices as `EffectVertex` (packed as `StdColorVertexArray::set_vertex` packed them; unit tested against
  it), typed by `EffectBatchKind`; the raster table's `batch_draw` hands them to `ro_models::record_batch`.
  `effect_host.rs`'s GE coloured vertex arrays (`BATCH_VERTICES`, addresses in `AtomicUsize`), its
  `ee_gamecpp_fx_batch_quad/create/delete` and the table's `batch_quad` entry are gone.

Retired: `raster_direct::prepare`, `ee_ge_mod_prepare_transforms`, `ee_ge_mod_set_current_frame`, the GE model's
draw-state getters (`pre_transform`, `post_transform`, `graphics_transform`, `graphics_scale`, `opacity`,
`current_frame`, `next_frame`, `fractional`), the GE material colour/opacity writes of `raster_direct` and of
`tags::CppModels::set_material_color`, the effect batches' GE arrays.

Still on GE (the rest of steps 2 and 3):

- **Material textures and stages.** `model_texture`, `model_own_texture`, `frame_textures`, `texture_frame`,
  `texture_wrap`, `GfxCmd::ModelSetTexture` and `cu_direct`'s arrow texture still set GE material textures, and
  `ro_models::read_mats` still reads every material's texture, stage and loaded colour per draw (a sub-model walk for
  models with sub-models). A texture cannot be a `TextureId` fixed at set time: animated textures change frame after
  they are set (`texture_frame` on the GE texture; `cached_render_texture` is dropped then), so textures need a
  renderer-side animated texture (a `TextureId` per frame plus the current frame) first: with step 5 (`texobj`).
  The player colour's material indices still come from the GE material names at load (`collect`).
- **Procedural meshes.** Selection and area rings (`ro_units::load_media`, `draw_rings`' `store_mesh` per unit),
  the placement ghost (a unit model), the plane models (`effect_batch::create_planes`), shadows' quad, farm meshes
  (`effect_farm`: `create_sub_model`, `copy_vertices`, `set_vertex_point` sway), the command-target arrow
  (`cu_direct`: `vertex_set`, `ee_ge_pa_set_index`) and `ui15a_direct`'s unit direction model are GE models made by
  `ee_ge_modman_create*` over GE vertex/polygon arrays, synced into `ModelStore` by mesh key. Building them directly
  needs a non-GE model handle in the `Raster` trait (today `EeGfxModel` is a `GEModel*`): a typed procedural model
  id the table's `create_model`/`store_mesh` return and the draws take.

#### Census (merged base `373ddebc0` -> `r45b-drawstate`)

`ee_render`: `unsafe_blocks` -8, `unsafe_fn` -1 (+1 `EeGeModel::with_root_draw`, honest: it follows raw `parent`
links; -2 the retired GE setters), `unsafe_total` -9, `raw_ptr_fns` -1, `c_named_fns` -2, `test_unsafe` +1.
`ee_game`: `int_dispatch` -5, `raw_ptr_fns` -3, `c_named_fns` -3, `ptr_casts` -3, `c_types` -3. Ratchet: PASS.

#### Verification (Windows, merged tip)

- `tools/build_game.py` and `--test-profile`: both PASS. `tools/rust_build.py gate`: PASS, no failure (`ee_render`
  920, `ee_game` 1,603, `ee_sim` 2,673, ...).
- `oracle` seed 2: `sim capture: PASS (106 digests equal to golden_cpp.txt, 4 without a golden)`.
- `bash tools/gates.sh`: `GATES PASS` (tour; `ai-game` PT 10316, units [5, 30, 29], `alive_computers [2, 3]`,
  `classic_lua` x2; `lan-game` PT host=3081 joiner=3085).
- `core` vs `20261208-022505-A`: every shot as on `r4-crater-fix` (`<= 0.0072%`), `stone-volcano-later` `0.0005%`
  (crater `0%` PASS), `industrial-home-near` `0.0237%` (unsteady in both runs), `stone-volcano` `1.4385%` (the
  frame-count jitter mode; a step-1-only run read `0.0044%`, the other mode). `extended` vs `20261208-024233-A`: all
  `<= 0.0100%` but `world2d-placement` `0.4640%` (the iced HUD's placement text). Same numbers as the crater fix's
  merge, so no A/B against an `origin/rust` build was needed.
- `two-games`: PASS (static share 0.5 in both games). `fixture_game.py --exercise editor`: PASS.

### R4.5b Step 2 rest: animated textures, material textures in the draw state (2026-12-09, branch `r45c-textures`)

What moved:

- **A renderer-side animated texture** (`renderer::textures`): `AnimatedTextures` (typed generational ids) holds a
  texture's frames as `TextureId`s (`<name>`, `<name>@<k>`, decoded by name once), the frame it shows now and its
  `TextureStage` (MIP bias, addressing, colour/alpha operations: one per texture, as GE sets a format-0 texture's
  stage on every frame). A material holds a `MaterialTexture`: the texture at a fixed frame (a unit's frame textures)
  or at the frame it shows when drawn (`frame: None`); the walk resolves it at record time.
- **Material textures in the draw state**: `model_texture`, `model_own_texture` (every material of the model and its
  sub-models), `frame_textures` and `GfxCmd::ModelSetTexture` set `MaterialDrawOverride::texture` in the drawn root's
  `ModelDrawState` (`set_material_texture`), sticky like the other overrides. `texture_frame` and `texture_wrap` still
  set the GE texture, whose `SetFrame` and stage setters give the frame and stage to its renderer texture
  (`EeGeTexture::render_texture`, positive only; a reload marks it stale and refills the same id).
- **`ro_models::read_mats` retired**: the GE materials' textures, colours and opacities (written only by the loader
  now) are taken once per `ModelId` at its first draw (`ModelStore::set_loaded_materials`, again after a dynamic
  rebuild) instead of per draw with a sub-model walk. `MaterialDrawOverride`/`LoadedMaterial` lost their stage fields,
  `lay_materials` and `cached_render_texture` are gone; `cu_material_texture` (a GE material write nothing read) too.
- **A wgpu regression fixed on the way** (toward the classic baseline): a material holding a named animated
  `GETexture` resolved to frame 0's file whatever `texture_frame` had set, so fires (`sfx_fire1`, 16 frames), sparks,
  smoke trails, muzzle flashes, the click confirmation and the effect batches showed one frame. The classic drew
  `GetFrameTexture`. No core or extended shot shows an animated effect past frame 0, so the reference runs do not
  move; it is visible in play (a change toward the classic look, reported for the owner's approval).

Census vs `origin/rust` (ratchet reports FAIL; every rise is honest): `ee_game` `unsafe_fn` +2
(`ro_models::material_texture`, `db_media::texture_animation`: GE textures read by address, as `unsafe fn` with
their contracts instead of safe readers), `unsafe_blocks` -1 (the arrow's dead material write); `ee_render`
`unsafe_fn` +2 (the census counts the raster table's `unsafe fn` pointer type, `EeGfxRaster::material_texture` and
its alias), `unsafe_blocks` -3 (the GE material texture writes), `unsafe_total` not above the base.

Verification (Windows, merged with `origin/rust` 9d32ec8e9): both builds PASS; `rust_build.py gate` PASS (`ee_render`
921, `ee_game` 1,610, `ee_sim` 2,673, no failure); oracle seed 2 PASS (106 digests, 4 without a golden);
`gates.sh` GATES PASS (ai-game PT 10398, units [5, 30, 29], `alive_computers [2, 3]`, `classic_lua` x2; lan-game PT
2966/2972); `core` vs `20261208-022505-A`: all `<= 0.0072%` but `stone-volcano` 1.4385% (the jitter mode),
`industrial-home-near` 0.0237% (unsteady), `middle-home-near` 0.0305% (the citizen at 200-260, 560-640, the unit
animation r4-step2 saw), crater 0% PASS; `extended` vs `20261208-024233-A`: all `<= 0.0100%`
(`world2d-placement` 0.0071%); `two-games` PASS; editor exercise PASS. Not covered by any shot: an animated effect
past frame 0 (fires), farms, the command arrow.

Still on GE (3D): the base materials are read from the GE materials once (`record_for`), `frame_textures` reads the
GE material texture indices, the texture handles in the `Raster` trait are still `GETexture*` (`EeGfxModel`), and
`texture_frame`/`texture_wrap` write GE textures that push to the renderer. These go with step 5 (`texobj`).

### R4.5b Step 3 rest (procedural models): inventory (done below, but the farm ground and the volcano)

`EeGfxModel` (`*mut c_void`) is both the model and the texture handle of the `Raster` trait (334 uses in 19 files).
A typed procedural model needs, in order: (1) a separate texture handle type in the trait (`texture_frame`,
`model_texture`, `load_texture`, `batch_draw`, ...); (2) a model handle enum (`Ge(GEModel*)` | `Built(BuiltModelId)`,
`BuiltModelId` a generational id into a renderer table of `{ ModelId (dynamic, ModelStore), ModelDrawState, vertex
and index data }`) taken by every model setter, `model_draw` recording a `Built` model straight from the table;
(3) `create_model`/`create_sub_model`/`store_mesh`/`material_ranges`/`vertex_point`/`set_vertex_point`/
`copy_vertices`/`model_bounds`/`model_normals`/scrolls on `Built` models operating on the table (the mesh re-keyed on
change, as `sync_dynamic_model` does by content hash today); (4) the callers: `ro_units::load_media` (area and three
selection rings, `store_mesh` per drawn unit), `effect_batch::create_planes`, `effect_farm` (ground/crops, sway via
`set_vertex_point`, `copy_vertices`), `effect_quake`, `effect_weather` (rain drop), `effect_volcano` (vertex edits of
a loaded model: stays `Ge`), `shadows`' quad, `cu_direct`/`ui15a_direct::cu_model_new` (the arrow:
`ee_ge_modman_create`, `cu_point`/`cu_vertex*` vertex and polygon writes); (5) retire `GfxCmd::CreateModel`,
`ee_ge_modman_create*` callers and the `geval/vertarr` uses they leave. The placement ghost is a unit's loaded model
(stays `Ge` until step 4/6).

### R4.5b Step 3: procedural models built in Rust (2026-12-09, branch `r45d-procmodels`)

What moved:

- **A texture handle apart from the model handle** (`963aa8aa3`): `EeGfxTexture` (still the GE texture, until step 5)
  and `EeGfxObject` (a graphic object, `group_color`'s) in the `Raster` trait, the raster table, `raster_direct`, the
  effects' hosts and the units' records. `ro_units`' and `ro_terrain`'s media arrays are split into textures and
  models.
- **A model handle enum**: `EeGfxModel` is `Ge(GEModel*)` or `Built(BuiltModelId)`. `renderer::built_models` is the
  renderer's table of built models (typed generational ids, owned by `Renderer`): what `CreateModel` made of its counts
  (one frame, one material, one LOD, a vertex array with or without colours), the mesh operations the draws make
  (`store_mesh`, `material_ranges`, `set_vertex_point`, `copy_vertices`, normals and bounding volumes through
  `ge::model_geom`, the uv scrolls), sub-models, outside references (a root goes at its last dereference, its
  sub-models and store entries with it), and the root's `ModelDrawState` (a sub-model's setters write the root's at
  its path). Its draw (`Renderer::record_built_for`) rebuilds the model's dynamic `ModelStore` entry only when the
  model changed since its last draw (a revision, not a key walk). Every raster setter dispatches on the enum.
- **The callers**: the raster table's `create_model` builds in Rust, so the effects' planes, the selection and
  area-effect rings, the ground shadows' quad, rain and snow, the earthquake, the farm's draw copies and the sky's
  (undrawn) models are built models. Their statics are `BuiltSlot`s (an `Option<BuiltModelId>`); the effect head's
  plane model is an `EeGfxModel` (handed to the answers by value: one pointer read less) and is released by
  `effect_obj::release_model` (a GE model through the world, a built one in the renderer). The command arrow
  (`ui15a_direct::cu_model_new`) is built with its quad (`command_units_calls::arrow_mesh`); its record keeps the id
  as `BuiltModelId::to_raw` (0: none, as the zeroed control has it), and the eleven `cu_point`/`cu_normal`/
  `cu_coordinate`/`cu_vertex*`/range/`cu_bounds` shims are gone. `draw_model_with_state` draws only built models.
- **Retired**: the GE-model creation of every procedural model above, `ee_ge_modman_create` in `cu_model_new`, the
  arrow's GE vertex/polygon/material writes (`cu_direct`'s `model`, `model_part`, `array_rust`, `vertex_set`,
  `polygon_index`, `material_set`), `obj_direct::model_dereference`, the effects world's `model_reference`, the GE
  branch of `ro_models::draw_model_with_state`.

Still on GE:

- **The farm's ground** (`effect_farm`'s `ground` and its sub-models, the placeholder and the crops): the farm hands it
  to its unit's physical model (`set_scaled_model` -> `EE_UNITS_CU_T_PM_SET_MODEL` -> `ee_ge_pm_set_model`, a
  `GEModel*` slot in `ee_sim`'s `UnitPhysicalModel`), and its bounding radius reaches the effects' saved state (EFST).
  It is made by `Raster::create_ge_model` (the table's `create_ge_model`/`create_ge_sub_model`/`store_ge_mesh`, which
  is `GfxCmd::CreateModel` underneath); its draw copies are built and take its vertices (`copy_vertices`, GE into
  built). It moves when a unit's physical model can hold a built model (an `ee_sim` change; the collision store
  already ignores procedural models).
- **The volcano's model** (`effect_host.rs`' `volcano_build`: `gfxops_direct::create_model`, `mat_set`,
  `volcano_model_prepare`, `ge_model_radius_f`; `effect_volcano`'s vertex edits): its radius also reaches EFST.
- So `GfxCmd::CreateModel`, `ee_ge_modman_create`/`_create_sub` and `gfxops_direct::store_mesh` keep these two
  callers; `geval/vertarr` keeps the GE models' (loaded models', the volcano's, the farm ground's) uses.
- The placement ghost is a unit's loaded model (step 4/6).

Note for EE-SIM: the effects run there (oracle, `effects`, `calamity` captures) and now build their models in the
renderer's table, so `gx::ffi`'s shared state is made there on first use (no device: `Gx::with_settings` and an empty
`Renderer`). Nothing the captures read comes from a built model (the farm's radius is the GE ground's).

Census (origin/rust `a864d326e` -> `r45d-procmodels`; ratchet vs origin/rust: PASS): `ee_render` unsafe forms
unchanged, `crust_c_types` -4, `crust_int_dispatch` -4, `test_unsafe` +1 (the GE-vs-built parity test builds a GE
model through its arrays); `ee_game` `unsafe_blocks` -10, `unsafe_total` -10 (the arrow's GE shims,
`obj_direct::model_dereference`), `crust_untyped_fns` -8, `crust_ptr_casts` -3, `crust_raw_ptr_fns` -1,
`crust_c_types` -2.

Verification (Windows, merged with `origin/rust` 5b3376e66): both builds link; `rust_build.py gate` PASS (`ee_render`
929, `ee_game` 1,611, `ee_sim` 2,674, no failure); oracle seed 2 PASS (106 digests, 4 without a golden); `effects`
seed 2 PASS (3 digests: EFST equal); `gates.sh` GATES PASS (ai-game PT 10180, units [5, 30, 29],
`alive_computers [2, 3]`, `classic_lua` x2; lan-game PT 3121/3125); `core` vs `20261208-022505-A`: all
`<= 0.0072%` but `stone-volcano` 1.4385% (the jitter mode), crater 0% PASS; `extended` vs `20261208-024233-A`: all
`<= 0.0100%` (the ring shots `world2d-bars`, `-dragbox`, `-damaged-bldg`, `pointer-3d` 0.0072%, the
`stone-home-mid` difference every run has); `procmodels` A/B against an `origin/rust` build: `pm-quake` 0%,
`pm-hurricane` 0%, `pm-overview` 0.0001% (one pixel), `pm-overview-far` 0%; `two-games` PASS (0 dynamic rebuilds in
steady frames); editor exercise PASS. Not covered by a shot: the command arrow (no right-drag in the fixture), rain
drops, farms up close; the parity test covers their meshes.

### R4.5b Step 3 rest: the farm's ground and the volcano built in Rust (2026-12-09, branch `r45e-farm-volcano`)

R4.5b step 3 is now finished: the game creates no GE model. Every procedural model is a built model. The GE model
manager only loads models.

- **The farm.** Its ground and the ground's sub-models (the placeholder and the crops) are built models
  (`create_model(.., 1, "farm ground model", 0)`). The vertex sway, `copy_vertices` into the draw copies and the
  bounds now all run on the built table. The unit no longer holds the model. `set_scaled_model` became
  `set_scaled_volumes(Option<ModelVolumes>)`: the unit's GE model is released, the tile scale is set, and the
  ground's centre, frame 0 radius and box go into `UnitPhysicalModel::built_volumes` (ee_sim). That field is cleared
  whenever a GE model or no model is set. None (no ground) keeps the old "no model". The slot's readers take the
  volumes when they are set:
  - `camera_host`'s unit point (the centre, the box's height);
  - the picker's pixel size (`rastobj::volumes_pixel_size`; the pick entry carries `volumes`);
  - `render_object::drawn_complex` and `unit_class_host`'s `IN_VIEW` (`physical::volumes_visible`: `model_visible`
    with the identity internal transform);
  - combat's `Q_MODEL` (`host_fwd::unit_has_model`).

  The collision store ignored the ground before and still does. The farm's EFST radius is the built ground's
  (`model_geom`, the same `f32` order).
- **The volcano.** `effect_host::ee_gamecpp_fx_volcano_build` builds its model through the raster table: create,
  reference, material ranges, mesh, normals, bounds, the post transform, the centre from `bounding_volumes`, the
  radius, material 0's texture. A model from an earlier build (from `Repair`) is now released; the original leaked
  it. The effect head's `volcano_model` is an `EeGfxModel`, released by `effect_obj::release_model`.
- **Retired:**
  - `GfxCmd::CreateModel`, `VolcanoPrepare`, `ModelSetTexture` and `MatSet`, and `gfxops_direct::create_model`,
    `store_mesh`, `mat_set`, `volcano_model_prepare` and `model_set_texture`;
  - the raster table's `create_ge_model`, `create_ge_sub_model` and `store_ge_mesh`, and `Raster::create_ge_model`;
  - `ee_ge_modman_create` and `_create_sub`, `cppobj::made::model_make_counts`, `ee_ge_mod_new_with_counts` and the
    created-model name counter (`managers::next_created_model_name`, `MODEL_NUMBER`);
  - `BuiltModels::write_vertices`;
  - the GE branches of `raster_direct`'s procedural mesh operations (`vertex_count`, `vertex_point`,
    `set_vertex_point`, `bounds`, `normals`, `material_ranges`, `copy_vertices`), with their `vertarr` and
    `ee_ge_mat_set` uses.

  The manager golden (`golden_modman.txt`) creates the models it then loads, removes and dumps. Its `create` and
  `create_sub` steps are now the replay's own code: the `ModelNew`, `ModelNewSub`, `ModelName` and `ModelSetSub`
  ops are `#[cfg(test)]`, and the name counter is a field of the replay.
- **Also fixed** (a Wave 4 regression): `effect_reads::ghost_units` nested a world access (`ghosts::count` inside its
  own `with_world`). EE-SIM panicked in the `effects` capture.

Still on GE (3D):
- loaded models: units, the placement ghost (step 4/6), graphic objects. Their scrolls, stretches and frame
  textures in `raster_direct` keep the `vertarr` uses;
- the textures (step 5). `EeGeModel::create_with_counts` remains only as the tests' GE model factory (modobj tests,
  the GE-vs-built parity test).

ee_sim changes (for the Wave 4 merge):
- `world/unit.rs`: `ModelVolumes` and `UnitPhysicalModel::built_volumes`;
- `units/host_fwd.rs`: `cu`'s `set_unit_pm_model` closure clears `built_volumes`, and the new `unit_has_model`;
- `combat/cg_context.rs`: `EE_COMBAT_Q_MODEL` calls `unit_has_model`.

Census (origin/rust `e911f0453` -> `r45e-farm-volcano`; ratchet vs origin/rust: PASS):
- `ee_render`: `unsafe_blocks` -5, `unsafe_fn` -4, `unsafe_total` -9, `crust_c_types` -15, `crust_ptr_casts` -7,
  `crust_raw_ptr_fns` -4, `crust_c_named_fns` -3, `crust_untyped_fns` -2;
- `ee_game`: `crust_c_types` -3, `crust_raw_ptr_fns` -3, `crust_untyped_fns` -2, `crust_ptr_casts` -1;
- `ee_sim`: unchanged.

Verification (Windows, merged with `origin/rust` `e911f0453`):
- both builds link;
- `rust_build.py gate` PASS;
- oracle seed 2 PASS (106 digests, 4 without a golden);
- `effects` seed 2 PASS (3 digests: EFST equal);
- `gates.sh` GATES PASS: ai-game PT 10058, units [5, 28, 28], `alive_computers [2, 3]`, `classic_lua` x2;
  lan-game PT 2893/2895;
- `core` vs `20261208-022505-A`: all `<= 0.0072%` except `stone-volcano` 1.4385% (the jitter mode),
  `industrial-home-near` 0.0237% and `middle-home-near` 0.0305%; `stone-volcano-later` 0.0005%, crater 0% PASS;
- `extended` vs `20261208-024233-A`: all `<= 0.0100%`;
- `procmodels` A/B against an `origin/rust` build: `pm-quake`, `pm-hurricane` and `pm-overview-far` 0%,
  `pm-overview` 0.0001% (one pixel, as before), and the new `farms` session's `pm-farm-near` and `pm-farm-mid` 0%;
- `two-games` PASS.

The editor exercise FAILS on this branch and on `origin/rust` alike: a Wave 4 nested world access,
`units/player.rs:873` (`with_player_mut` inside itself). It is not fixed here: it is ee_sim's.

The `farms` session places its farms in the scenario editor, so only their ground is drawn (unbuilt, not stepped):
the crops' sway is covered by the unit tests, not by a shot.

### R4.5b Step 5 (part 1): the texture handle and its setters off GE (2026-12-09, branch `r45f`)

What moved:

- **A typed texture handle.** `EeGfxTexture` (the `Raster` trait's texture, a `GETexture*` until now) is a newtype
  over `Option<MaterialTexture>`: one of the renderer's animated textures (`AnimatedTextureId`), at a fixed frame or
  at the frame it shows when drawn. No address. `EeGfxGeTexture` (`*mut c_void`) names what is still a GE texture:
  a graphic object's media (`mTextures`, `mShadowTexture`, the effects' parts and objects, the effect queues'
  texture keys, the command arrow's `mTexture`). The draws turn one into the handle at the draw with
  `Raster::ge_texture` (the table's `ge_texture`, `ro_models::ge_texture`: the old `material_texture` resolver, now
  the one `unsafe fn` with the GE contract). `load_texture` returns the handle (the table's GE load, then
  `ge_texture`). The effects' hosts' `texture`/`texture_at`/`object_texture`/`part_texture` answer
  `EeGfxGeTexture`; the units' and shadows' records carry it; `ro_units`/`ro_terrain` keep handles (a `Mutex` of
  handles in place of the `AtomicPtr` statics).
- **The setters set the renderer's texture.** `texture_frame` is `AnimatedTextures::set_frame` (a fixed frame
  follows none, as a GE frame texture did), `texture_wrap` is `AnimatedTextures::set_address_mode(Wrap)`;
  `frame_textures` takes the frame count from the animated texture (`frame_count`; a fixed frame has none, as GE's
  frame textures had no frame array) and frame k as `{id, Some(k)}` (frame 0: the texture itself). No GE texture is
  written by a draw. The renderer's texture is the authority for frame and stage: `AnimatedTextures::refill` (a GE
  reload) keeps them.
- **References retired.** `Raster::texture_reference`/`texture_dereference`, `EeGfxTextureLoad::reference`, the
  effect batches' two references per batch (`effect_batch::end`, `ee_gfx_effect_batches_end`), the units' and the
  sky's texture releases, the ground circles' `tex_reference` and the line list's `release_counted`: the renderer
  keeps its textures for the session, so the GE references only kept GE objects the draws no longer read.
- **The area-effect texture** (`gAreaEffectTexture`, the ground circles' 3D lines) is a handle; the terrain pass
  resolves the lines' texture through `AnimatedTextures::resolve` instead of `te_texture_named` (same name and load:
  the same `TextureId`). RFIL's line digest orders the handle's id as it ordered the pointer.
- **Terrain:** `texture_set_slot` moved from `ge::texture` to `renderer::terrain_state` (its test with it;
  `texture_set_coordinate`, unused, deleted); `terrain_visible.rs`/`terrain_state.rs` take `GeViewport` from
  `geval` directly: the terrain modules import nothing from `ge::`.

Behaviour notes (no pixel change expected; see the checks):
- A texture's frame and stage now live only in the renderer. GE's frame is no longer written by the draws; it was
  read only when a renderer texture was first made (frame 0 then) or refilled (now kept).
- A texture released and loaded again (a second game) keeps the renderer's id, frame and stage instead of a fresh GE
  object's frame 0; every multi-frame texture's draw sets its frame before drawing.

Still on GE for 3D textures:
- the graphic objects' media hold GE textures (`EeGfxGeTexture`, resolved at the draw; the records are
  `preload_media`'s, a sim lane's file);
- the loader materials: `record_for` still reads the GE materials' textures, colours and opacities once per model
  (`set_loaded_materials`); `frame_textures` reads the GE materials' texture indices. Reading them from the glTF
  loader needs GE's texture manager decisions (pack substitution, `load_plan`'s drop, `NoAlpha`) made in Rust;
- every texture is still loaded by GE's texture manager (`load_texture`, `db_media`), then resolved by name;
- terrain: the texture sets hold GE texture addresses (`TerrainTextureSet`, `TextureRefs`, `db_media`'s attach) and
  `te_texture_named` reads GE texture facts for the materials;
- the split of `smallobj`/`texobj` (2D UI objects vs `EeGeMat`/3D `EeGeTextureManager`) and their deletion: not
  started.

Where a GE texture becomes the handle (each an `unsafe` block with its contract, replacing the safe readers that
hid it: `raster_direct::texture_of`/`texture`, the GE setters' blocks): the raster table's `load_texture` (the texture
just loaded), the units' and objects' records (`units_lists`: the graphic object's `mTextures`/`mTexture`), the effect
hosts' `texture`/`texture_at`/`object_texture`/`part_texture` (the effects world's `ge_texture`), the batches' queue
key (`ee_gfx_effect_queues_draw`), the shadows' records and the volcano's texture (`ee_game`). The draws themselves
(`Raster`, the effects, `ro_units`, `shadows`) see only `EeGfxTexture`.

Census (origin/rust `b895f23f2` -> `r45f`; ratchet FAIL on these honest rises only):
- `ee_render`: `unsafe_blocks` 496 -> 498 (9 explicit boundaries above, 7 hidden ones gone), `unsafe_fn` unchanged,
  `unsafe_total` 1095 -> 1098;
- `ee_game`: `unsafe_blocks` 2003 -> 2006 (the shadows' two records, the volcano), `unsafe_fn` unchanged (the
  resolver folded into one `ge_texture`).

Verification (Windows, merged with `origin/rust` `b895f23f2`):
- both builds link;
- `cargo clippy --workspace --all-targets -D warnings` clean; `rust_build.py gate` PASS;
- oracle seed 2 PASS (106 digests, 4 without a golden); `effects` seed 2 PASS (3 digests);
- `gates.sh` GATES PASS: ai-game PT 9720, units [5, 28, 27], `alive_computers [2, 3]`, `classic_lua` x2; lan-game
  PT 6170/6159;
- `core` vs `20261208-022505-A`: all `<= 0.0072%` but `stone-volcano` 1.4385% (the jitter mode) and
  `industrial-home-near` 0.0237% (unsteady); `middle-home-near` 0.0068%; `stone-volcano-later` 0.0005%, crater 0%
  PASS;
- `extended` vs `20261208-024233-A`: all `<= 0.0100%` but `world2d-placement` 0.4640%, which `origin/rust` shows
  too (the iced HUD's placement text): `ui-world2d` A/B against an `origin/rust` build is 0% on every shot;
- `procmodels` A/B against an `origin/rust` build: `pm-quake`, `pm-hurricane`, `pm-overview-far`, `pm-farm-near`,
  `pm-farm-mid` 0%, `pm-overview` 0.0001% (one pixel, as before);
- `two-games` PASS (static share 0.5, 0 dynamic rebuilds);
- the editor exercise panics on the known `ee_sim` nested World access (`units/player.rs:875` outer,
  `gamecpp/records.rs:427` inner), simfix1's; `origin/rust` panics at the same place.

### R4.5b Step 5 (part 2): textures loaded by the renderer; terrain textures by id (2026-12-10, branch `r45g`)

What moved:

- **The texture manager's decisions in Rust** (`renderer/texture_files.rs`): the cache name (`texture_stem`), the
  texture pack (`TexturePack`, `with_pack`, moved from `ge/managers.rs`; GE's manager calls them), and
  `texture_files(name, request, pack, frames_in)`: the pack's file first when the request takes the pack and the pack
  is on (never for the data pictures), else the original; the frame count from the file found; frame 0 with the
  caller's drop (a pack file's extra drop given back, as `SetTexturePackSizes` did) and the load's MIP chain (a pack
  file always gets one); with one texture per frame, frame k is `<name>@k` loaded bare (no drop, no MIP chain: the
  frame textures `Load` made); `no_alpha` only for a 32-bit surface without alpha. Each is pinned against GE:
  `no_alpha` against `surface_format`, the pack choice against `load_plan`/`pack_sizes`, and the frame loads against
  a GE texture's own facts after `ee_ge_tex_load` (`texobj_tex_tests.rs`). The renderer decodes from the cache name's
  files whether or not the pack had the texture, as it did when it read GE's facts (no pixel change; see below).
- **Loaded textures by name with use counts** (`AnimatedTextures::{use_loaded, insert_loaded, release_loaded,
  loaded_as}`): a name's first load decides its files until its last use is released (GE's cache dropped a texture
  at its last dereference); the name and load a texture was loaded as stay known for the session.
- **The raster table's `load_texture`** (sky stars and clouds, area-effect, line and command textures, weather) is
  `ro_models::load_texture` -> `load_animated`: no GE texture, no unsafe boundary (`EeGfxRaster::load_texture` is a
  safe `fn(&str, &EeGfxTextureLoad) -> EeGfxTexture`); `ee_gamecpp_ro_load_texture` is gone.
- **Terrain textures by id.** The terrains' textures (`EeGameTerrainMembers::mTextures`, now a
  `Vec<Option<AnimatedTextureId>>`) and the space-cliff textures (`CLIFF_TEXTURES`) are loaded by the renderer;
  `TerrainTextureSet::set` and `set_space_cliff_textures` are safe and take ids; the visible plan keys a texture by
  its raw id (`terrain_state::texture_key`, 0 none) where it keyed the GE address; `material_map_in_order` and
  `water_textures` answer ids; `te_texture_named` reads `loaded_as` instead of GE's facts (`db_media::texture_facts`
  deleted). `TextureRefs`, `GE_TEXTURE_REFS`, the frame materials' references and the terrain's texture releases are
  gone; the terrain's unload releases its loads.
- Deleted: `GfxCmd::LoadTexture`, `gfxops_direct::load_texture`, `render_object::TextureDescription`,
  `db_media::new_array`.

Behaviour notes:
- The live game's terrain draw order (`TextureOrder::Address`, the material map's order) now follows the renderer's
  allocation order instead of GE's heap addresses (already run-dependent). The reference scenes use the ranked
  order (`EE_SIM_CAPTURE`), which depends only on which tiles share a texture: unchanged.
- With the 4x pack on and a pack file present, GE's facts (and so the renderer's load) gave the original's file a
  MIP chain; `texture_files` keeps that. The 3D renderer still decodes the original `Data/Textures` files, not the
  pack's (it did before too): drawing the pack's files in 3D would be a visible change for the owner to approve.
- The editor's terrain-list previews stay GE textures (the old UI's list draws them; until iced Phase 3).

Still on GE for 3D textures:
- the graphic objects' media (`gobj_media.rs` loads; the records in `preload_media.rs`, simids' file): units' skins,
  shadows, effects' parts and objects, the effect queues' texture keys, the command arrow's `mTexture`; they reach the
  renderer through `ro_models::ge_texture` (the GE facts, `db_media::texture_animation`);
- the loader materials (`record_for` / `set_loaded_materials`, `frame_textures`): GE model loads
  (`EeGeModel::load_textures` through the GE texture manager); moving them needs the model loader's description per
  load and the glTF material data in `ModelStore`;
- `smallobj`/`texobj` split and deletion: not started (`EeGeMat` is still read by the loader materials and
  `tags::set_material_color`).

Census (origin/rust `3aa929721` -> `r45g`; ratchet PASS):
- `ee_render`: `unsafe_blocks` 498 -> 495, `unsafe_fn` 593 -> 591, `unsafe_total` 1098 -> 1092, `test_unsafe` 359 -> 357;
- `ee_game`: `unsafe_blocks` 2001 -> 1997, `unsafe_total` 2416 -> 2412, `repr_c` 203 -> 202, `c_types` 4023 -> 4011,
  `raw_ptr_fns` 1419 -> 1414, `ptr_casts` 2798 -> 2794; `[world]` unchanged.

Verification (Windows; branch checks on `origin/rust` `3aa929721`, then on the tip merged with `origin/rust` `080fbd7aa`: both
builds, clippy, the ratchet, the gates (PT 9936, lan 2930/2925), `core` and the oracle/effects captures again, same results):
- both builds link (`tools/build_game.py`, release and `--test-profile`);
- `cargo clippy --workspace --all-targets -D warnings` clean; `rust_build.py gate` PASS (a first run under load failed
  `gx::gpu::device_dropped_bind_groups_stay_bounded_when_the_gpu_lags`, a GX timing test this lane does not touch;
  it passed on the idle machine);
- oracle seed 2 PASS (106 digests, 4 without a golden); `effects` seed 2 PASS (3 digests);
- `gates.sh` GATES PASS: ai-game PT 9936, units [5, 28, 28], `alive_computers [2, 3]`, `classic_lua` x2; lan-game
  PT 2887/2887;
- `core` vs `20261208-022505-A`: all `<= 0.0072%` but `stone-volcano` 1.4385% (the jitter mode); `industrial-home-near`
  0.0017%, `middle-home-near` 0.0068%, crater PASS;
- `extended` vs `20261208-024233-A`: all `<= 0.0100%` (`world2d-placement` 0.0071% this run: the iced placement
  text is timing-dependent; the base build's run showed it); `ui-world2d` A/B against an `origin/rust` build 0% on
  every shot;
- `procmodels` A/B against an `origin/rust` build: 0% but `pm-overview` 0.0001% (one pixel, as before);
- the 4x pack present (a test pack of the 109 textures this lane moved, upscaled 4x, `texture_resolution: 4`): `core`
  A/B against an `origin/rust` build 0% on every shot but `industrial-home-near` 0.0222% (unsteady in both);
- `two-games` PASS (static share 0.5, 0 dynamic rebuilds); the editor exercise PASS.

### R4.5b Step 5 (part 3): graphic objects' media and loader materials off GE; GEMaterial split (2026-12-10, branch `r45h`)

What moved:

- **Graphic objects' textures are renderer ids.** `EEGraphicObject`'s `mTextures[14]`, `mTexture` and `mShadowTexture`
  (`preload_media::EeGameGraphicObject`) are `Option<AnimatedTextureId>`. `gobj_media::ee_gfx_gobj_load` loads them
  through the host's `load_texture` (`ro_models::load_animated`: `texture_files`' decisions, the stage the load asks for:
  modulated, the record's MIP bias, wrapped) and `ee_gfx_gobj_unload` gives each use back (`release_loaded`; a part
  without a texture name of its own shares `mTexture` and takes no use). Every reader takes the id: the units' and
  objects' records (`units_lists`, through `Gobj::texture` / `shared_texture` / `shadow_texture`), the ground shadows
  (`ro_views`), the effects' object and part textures (`texture_at`, `part_texture`), the effect model texture
  (`effect_host`), the effect queues' keys (`Option<AnimatedTextureId>`) and the RFIL maps' keys (the raw id,
  `terrain_state::texture_key`). `EeGfxGeTexture`, the raster table's and the effects world's `ge_texture`,
  `ro_models::ge_texture` and `db_media::texture_animation` are gone.
- **The facing arrow's texture** ("Unit Facing Arrow", `EEUICCommandUnits`) is loaded by the renderer
  (`obj_direct::cu_load_texture`, no texture pack as its description asked) and held as a raw id in the control's zeroed
  record. `EeGfxTextureLoad` gained `use_pack` (the description's `mUseTexturePack`); every other load keeps `true`.
- **The old UI's epoch backgrounds** (the main game form's bitmaps 0x64..0x7c, `mf_bg_texture`) took the graphic
  object's GE texture: they now load a GE texture of the same file with `LoadMedia`'s description and stage
  (`preload_media::ui_texture`, unreferenced: the bitmap references it). Old UI only, until iced Phase 3.
- **Loader materials.** GE's materials never get a texture in the game (`LoadTexturesForScreen` and
  `GEModel::SetTexture` have no caller) and keep the constructor's white colour and opacity 1: exactly
  `LoadedMaterial`'s defaults, which the glTF loader (`parse_materials`) and `build_loaded_node` give. So
  `set_loaded_materials` (record_for's walk of the GE materials at a model's first draw) wrote back what was already
  there: it is deleted with `ModelStore::{loaded_materials, needs_loaded_materials, set_loaded_materials}`,
  `BaseMaterial` and `Renderer::set_loaded_materials`; `build_loaded_node` no longer reads GE's colour and opacity.
- **GE textures no longer reach the renderer**: `EeGeTexture`'s `render_texture` link (`push_render_texture`, the
  invalidations), `EeGeTStage::render_stage`, `AnimatedTextures::refill`, the texture manager's `name_of`/`entries` are
  gone, with the GE-link test.
- **The split.** `GEMaterial` (3D) moved from `ge/smallobj.rs` to `ge/material.rs`; `smallobj.rs` keeps the old UI's
  `GEFont`, `GEText`, `GEWindow`. The GE texture manager (`texobj*.rs`) now serves only 2D (the old UI's bitmaps,
  buttons, the editor's terrain-list previews, the epoch backgrounds).

Behaviour notes:
- Unit/object draw order within a pass follows the RFIL maps' keys, now the renderer's texture ids (allocation order)
  where they were GE heap addresses (already run-dependent); the RFIL digest is order-independent (unchanged).
- A graphic object's texture now shares one renderer texture with any other renderer load of the same name (the raster
  table's, the terrain's), as GE's cache shared them before r45g; the last load's stage applies, as GE's setters did.
- The epoch backgrounds' GE texture: when the GE cache already holds the file (the UI's own `UIManager::LoadTexture`,
  clamped, biased -0.75), `ui_texture` keeps its stage, as the shared GE texture had it (a first version set
  `LoadMedia`'s wrap again and showed one wrapped column at x=690 of the bottom bar: fixed, 0% against `origin/rust`).

**The 4x pack in 3D (owner approval, 2026-12-10).** The owner approved the 3D drawing the texture pack's files (the
one visible change of this round, its own commit after the no-visible-change work). `texture_files` gives, beside
GE's facts (`frames`: the original's name and size, which `loaded_as` keeps), the files the renderer decodes
(`decode`: `<packed>`, `<packed>@k` with every level GE's load dropped from the pack file, `pack_decode_loads`) when
the pack is on, the request takes it and the pack has the texture; else the original's. Every 3D texture the renderer
loads goes through `load_animated`: terrain, the raster table, graphic objects' media (the loader materials have no
texture); the arrow (`use_pack` false, as its description) and data pictures never take the pack.

Still on GE:
- `EeGeMat` readers outside GE: `raster_direct::frame_textures` (the materials' texture index) and
  `tags::CppModels::material_names`; plus GE's own (`store_loaded`, `build_loaded_node`, picking's polygon ranges).
  They go with step 4: the same facts are in `LoadedNode::materials`, but a GE model's `LoadedModel` is registered
  lazily at its first draw when it was loaded before DirectDraw (`render_model_id` None until `record_for`'s
  `RegisterStatic`), so step 4 first needs every loaded model's `LoadedModel` (or a GE-free metadata record) made at
  load, headless included.
- Step 4 (model metadata off `GEModel`): not started this round (done in r45i, below).
- 2D: the GE texture manager, `EeGeWin`/`EeGeText`/`EeGeFont`, `GEBitmap` (iced Phase 3).

Census (origin/rust `34236dfc1` -> `r45h` before the merge; the ratchet is run again on the merged tip below):
- `ee_render`: `unsafe_blocks` 495 -> 483, `unsafe_fn` 591 -> 589, `unsafe_total` 1092 -> 1076, `test_unsafe` 357 -> 355,
  `c_types` 1250 -> 1249;
- `ee_game`: `unsafe_blocks` 1992 -> 1991, `unsafe_fn` 401 -> 399, `unsafe_total` 2407 -> 2404, `c_types` 3997 -> 3992,
  `ptr_casts` 2773 -> 2771, `untyped_fns` 1017 -> 1016; nothing rose.

Verification (Windows; the no-visible-change work on `origin/rust` `34236dfc1`, A/B against an `origin/rust` build of
the same test profile and data):
- `core` vs `20261208-022505-A`: the same figures as r45g (all `<= 0.0072%` but `stone-volcano` 1.4385%, the jitter
  mode; `industrial-home-near` 0.0237% unsteady; `middle-home-near` 0.0068%; crater PASS); `core` stone A/B 0% on
  every shot (the 4x commits included, without the pack);
- `extended` vs `20261208-024233-A`: all `<= 0.0100%` but `world2d-placement` 0.4640% (the iced placement text, the base
  shows it too); `extended` A/B (incl. `ui-world2d`) 0% on every shot;
- `procmodels` A/B 0% on every shot; `two-games` PASS (static share 0.5, 0 dynamic rebuilds);
- oracle seed 2 PASS (106 digests, 4 without a golden); `effects` seed 2 PASS (3 digests);
- the 4x pack (`open-textures-4x-cb74e27`, `graphics.texture_resolution: 4`): before the pack commits the pack changed
  only the old UI's 2D frame (HUD, minimap: GE textures); after, `core` shows the pack's files on the terrain, units,
  buildings and trees (`stone-home-mid` 21%, `middle-home-near` 28% of pixels, ...), the HUD and minimap frame
  unchanged, the sky shots 0% (the pack has no sky texture), the crater check PASS.

### R4.5b Step 4: model metadata off GEModel; step 6 (part): GEModel slimmed, GEMaterial deleted (2026-12-10, branch `r45i`)

What moved:

- **The loaded record** (`openformats/model_info.rs`, `ModelInfo`): what `GEModel` kept beside its meshes, as plain
  immutable data: the name, the centre, the counts, each frame's internal transform, bounding radius, box and tag
  points (a shared frame reading its source frame's array, as the GE arrays aliased), the tag point names, the
  materials' names, texture file names, texture indices and ranges, the sub-models (by slot) and the parent (a
  `Weak` link). `ModelInfo::from_cem` makes it from the decoded model in `store_loaded` for every root, **headless
  `ee-sim` included** (no renderer, no device); each GE node holds its node (`Arc`). The values are those
  `AllocateInternalData` + `StoreLoaded` left in the GE arrays, bit for bit: pinned by
  `the_loaded_record_equals_the_ge_arrays` on the commit that added it (tag points, a shared frame, two levels of
  detail, short boxes, a refused and a missing sub-model), then by `model_info_tests` and `find_tests`' retail
  differential after the arrays went.
- **Every metadata reader reads the record** (no `ee_ge_mod_get` / `ee_ge_mod_ptr` caller is left; both are deleted):
  the units' and effects' hosts (`unit_gfx`: boxes, internal transforms, frame counts, tag points; `gfxops_direct`:
  a graphic object's frame count and the weapon tag chain; `unit_class_host`: the launch tag chain, whose parent walk
  is now `ModelInfo::chain_at`), the camera's unit point, the orbitals' speeds and the wheels (`preload_media`), the
  tag point scan (`tags::CppModels`: names, points, transforms, frame counts, boxes, **material names**), the part
  scan (`gobj_media`), the RFIL model names, the units' centres (`units_lists`), the effects' reads
  (`effect_reads`), the rasterizer's pixel sizes (`rastobj`), the placed models' visibility (`ee_ge_pm_visible`),
  and the raster table's `frame_textures` (**the materials' texture indices**), `own_texture`, `bounding_radius`,
  `stretch` and `sub_model_offset`. The two `EeGeMat` readers outside GE are gone; `LoadedNode`s built from GE
  meshes (`build_loaded_node`, `mesh_key`) take the centre, names, materials and volumes from the record too.
- **What stays a GE handle:** the C++-shaped records still hold `GEModel*` (the graphic objects' `mModels`, the tag
  points' `mModel`, the turrets, orbitals and wheels, the units' `GEPhysicalModel`), so a reader turns the handle into
  the record once (`modobj::info_of`, `gamecpp::model_info`); the parent and sub-model *handles* the simulation's
  tag-point walk (`EE_UNITS_LF_PARENT`) and the tag scan's lists hold stay the GE model's links
  (`parent_handle`, `sub_model_handles`).

Step 6 (part), deleted:

- `GEModel`'s metadata arrays and state: the internal transforms, boxes, radii, frame and current tag points, the
  name and texture file name strings, the centre, the materials, the graphics/pre/post transforms, scale, opacity,
  fraction, current/next frame, clip flags. The model keeps its meshes (vertex arrays, a shared frame's its source's;
  the polygon arrays: the effects' UV scrolls and the tracer beam still write them, and the Effects target rebuilds
  its dynamic entry from them), the sub-models, the parent, the record, the collision and renderer handles and the
  draw state. `modobj.rs` 2070 -> 1092 lines, `modobj_tests.rs` 1625 -> 686.
- The members no game code called: `create_with_counts`, `ComputeBoundingVolumes` / `ComputeBoundingBoxes`,
  `ComputeModelNormals`, `RemoveScale`, `SortTagPoints`, `LoadTexturesForScreen`, `SetTexture`, `PrepareTransforms`,
  the frame and opacity setters, the header's get/getf/ptr/set accessors, `GEPhysicalModel::operator=`, the host's
  string, material, texture and screen operations; the C++ class's golden replay (`golden_gmod.txt`,
  `modobj_cemgen.rs`) and the GE-vs-built procedural parity test went with them (`built_models` keeps its own tests).
- `GEMaterial` whole (`ge/material.rs`, `ee_ge_game_mat_new`, `cppobj::made::material_make`, `EeRefKind::GeMaterial`
  / `GeMaterialRust`, `texture::material_size_of`, its test).
- `vertarr_capture.rs`, the store gate's shadow of every array keyed by the array's address (no switch was left: the
  C++ store gate does not build since the cargo-only build).
- The rasterizer's unused `ModelGraphicsRadius` op; ee_game's `HostCmd::{ModGet, ModPtr, OrbitalSpeed}`.

Behaviour notes (no pixel or sim change expected; see the checks):
- The manager's `SizeOf` estimate (summed into its footprint, which nothing shows) counts what the model still holds
  and the record's names; `Verify` (the manager's, uncalled in the game) reads the record's material ranges.
- A reader asked for a frame or tag point past the model's (which read past the GE arrays) gets the arrays' default.

Still on GE:
- The records' `GEModel*` handles and the model manager (`manobj.rs`: the cache by name, the references); the mesh
  arrays (`vertarr`): the loaded models' vertex and polygon arrays (UV scrolls, the tracer beam's stretch, the
  Effects target's dynamic rebuild), the 2D objects' (`bmpobj`), the effect batches' colour array. Deleting
  `modobj`/`manobj`/`vertarr` needs: the scroll and stretch as draw-state overrides (no mesh writes), then typed
  handles in place of the GE addresses in the graphic objects, tag points, parts and placed models (the simulation's
  tag walk included), then the loaded models' cache in Rust.
- A loaded model's `LoadedModel` is still registered at its first draw when it was loaded before DirectDraw
  (`RegisterStatic`): nothing reads it for metadata any more (the record does), so registering it at load in headless
  `ee-sim` would only spend memory on meshes nothing draws.
- 2D: the GE texture manager, `EeGeWin`/`EeGeText`/`EeGeFont`, `GEBitmap` (iced Phase 3).

Census (origin/rust `b683bbcfd` -> `r45i`; ratchet PASS, nothing rose):
- `ee_render`: `unsafe_blocks` 483 -> 465, `unsafe_fn` 588 -> 552, `extern_c_fn` 12 -> 11, `repr_c` 36 -> 35,
  `unsafe_total` 1075 -> 1021, `test_unsafe` 358 -> 322; crust `untyped_fns` 206 -> 202, `int_dispatch` 103 -> 101,
  `raw_ptr_fns` 735 -> 710, `c_named_fns` 416 -> 390, `ptr_casts` 330 -> 319, `c_types` 1249 -> 1218;
- `ee_game`: unsafe forms unchanged (1989 / 399 / 2402); `ptr_casts` 2764 -> 2758, `c_types` 3987 -> 3985;
  `[world]` unchanged.

Verification (Windows, on `origin/rust` `b683bbcfd`; A = an `origin/rust` test-profile build, same data):
- both builds link (`tools/build_game.py`, release and `--test-profile`); `cargo clippy --workspace --all-targets
  -D warnings` clean; rustfmt clean; `rust_build.py gate` PASS;
- `RETAIL_GLTF_DIFF: PASS (3 models)` (the GE-side reference now reads the record);
- oracle seed 2 PASS (106 digests, 4 without a golden); `effects` seed 2 PASS (3 digests);
- `gates.sh` GATES PASS: ai-game PT 9858, units [5, 28, 28], `alive_computers [2, 3]`, `classic_lua` x2; lan-game PT
  3118/3107;
- `core` vs `20261208-022505-A`: r45h's figures exactly (all `<= 0.0072%` but `stone-volcano` 1.4385%, the jitter
  mode; `industrial-home-near` 0.0237% unsteady; crater 0% PASS); `core` A/B 0% on every shot but
  `industrial-home-near`/`-far` 0.0002%/0.0001% (unsteady in both runs);
- `extended` vs `20261208-024233-A`: all `<= 0.0100%` (`world2d-placement` 0.0071% this run); its first session
  failed once under load (`halt at PT 1000: the simulation is at PT 1020`, clippy and the captures running) and
  passed played again;
- `procmodels` A/B 0% on every shot; `two-games` PASS (static share 0.5 in both games);
- an EE-SIM headless game (seed 2, 1,200 game seconds, release `EE-SIM.exe`): exit 0, both computers growing (49
  units each at the end).

### R4.5b Step 6: the model cache in Rust by typed handle; GEModel and GEModelManager deleted (2026-12-10, branch `r45j`)

In r45i's order:

1. **The scrolls and the stretch in the draw state.** `model_scroll_u/v` + restores, `model_shift_v` (the nuclear
   cloud's, kept) and the tracer beam's `model_stretch` / `unstretch` no longer write the loaded model's vertex array:
   they set a frame-0 *vertex edit* in the root's `ModelDrawState` (`vertex_edits`: `push_vertex_edit` /
   `pop_vertex_edit` / `set_vertex_uvs`, per node path, the root's `[]` included). The mesh key and the mesh build
   apply the edit to frame 0 and to the frames sharing frame 0's array, hashing exactly as the written array did
   (test: an array written and an edited copy give the same key and mesh). The built models keep their kept scroll per
   model; the raster table's `KEPT_U`/`KEPT_V`/`KEPT_BEAM` statics are gone.
2. **Typed handles.** `ee_sim::geom::model_handle::ModelHandle` (an index and a `NonZeroU32` generation;
   `Option<ModelHandle>` is 8 bytes) replaces every `GEModel*`: the graphic objects' `mModels`/`mModel`/`mShadowModel`,
   `EETurretPart`/`EEOrbital`/`EEWheel::mModel` and the units' orbital and wheel copies, the tag points
   (`EeGfxTagPoint { model, index }`), the units' `physical_model.model`, the picker's entries, the render units' part
   models; `EeGfxModel::{None, Loaded(ModelHandle), Built(BuiltModelId)}` replaces `Ge(*mut c_void)`. The sim's host
   ops that pass a model as an integer carry `ModelHandle::to_raw` (0: none). The tag lists key by the root's handle
   and walk the record (`TagModels::chain`, `root`); **the simulation's tag walk** (`EE_UNITS_LF_POINT_MODEL` +
   `EE_UNITS_LF_PARENT`) is one host call (`LfHost::tag_chain` -> `ee_units_tag_chain` -> `ModelInfo::chain_at`).
   The placed models' visibility and pixel size are `model_cache::PlacedModel::visible` and
   `rastobj::placed_pixel_size` over the record (the rasterizer's model ops went).
3. **The cache in Rust** (`ee_render/src/model_cache.rs`): a generational table of nodes (record `Arc<ModelInfo>`,
   meshes `Arc<NodeMesh>` stored once at the load, parent and sub-model handles, the reference count, the collision
   id, a root's renderer entries and draw state, the cached mesh key) and the roots by name. `load` (the data path
   passed by the graphic object's load), `reference`, `dereference` (the original's counting: the cache's reference on
   a root, a parent's on a sub-model; the last outside reference uncaches the root), `remove`, `remove_all`,
   `dump_text`, the walks and `draw_view` (a draw's state, entries, node keys and its `LoadedModel`). The table lock is
   a leaf; loads are serialized by their own lock; collision removals and renderer unregistrations are done after the
   table lock is released. The cache is the one `static` replacing `gModelManager` (the global pointer and its heap
   object are gone; the tests' threads each have their own cache). `LoadedModel` is still registered lazily at a
   model's first static draw when no device was up at its load (headless `ee-sim` never holds one).
4. **Deleted:** `ge/modobj.rs` + tests, `ge/manobj.rs` + tests and `golden_modman.txt` (the model manager's C++
   replay; the cache's tests cover the counting, the dump and the walks; the texture manager keeps the shared ops in
   `texobj.rs` and the trace helpers in its tests), `ge/model_ffi.rs`, `cppobj::made::{model_make_empty,
   polygon_array_make/free}`, `EeRefKind::{GeModel, GeModelRust}`, the rasterizer's model and placed-model ops, the
   effects' `model_release` hook, `HostCmd::{ModParent, ModInfo}`, `gModelManager`, vertarr's polygon arrays and the
   arrays' write revisions.

Pinning: the cache's meshes and mesh keys were compared node for node with `EeGeModel`'s arrays (fixtures with shared
frames, two levels of detail, sub-models, and the retail differential's three models) on the commit that added the
cache (`2b2e417cf`); the comparison went with `modobj.rs`. The collision differential (`find_tests`) now reads the
cache's meshes.

Behaviour notes (no pixel or sim change expected; see the checks):
- Loads read `gDataPath` at the load (the manager kept its own reference to the path `ManagersSetPath` gave it, always
  `gDataPath`).
- The manager's footprint (`SizeOf` sums, shown nowhere) and `VerifyModels` (uncalled) went.
- A model's identity in the RFIL digests is its handle (was its address); the tag lists' release walks roots in handle
  order (was address order).
- A sub-model beyond the slots its counts made is no longer stored (the original stored it and held it nowhere).

Still on GE (2D, iced Phase 3): the texture manager (`texobj`, `texobj_tex`), `EeGeWin`/`EeGeText`/`EeGeFont`,
`GEBitmap` (`bmpobj`) and the 2D bitmaps' and effect batches' vertex arrays (`vertarr`'s vertex arrays), the editor's
terrain previews and the epoch backgrounds.

Census (origin/rust `ad4e68f74` -> `r45j`; ratchet PASS, nothing rose):

| Crate | `unsafe_blocks` | `unsafe_fn` | `repr_c` | `unsafe_total` | `test_unsafe` | `untyped_fns` | `raw_ptr_fns` | `c_named_fns` | `ptr_casts` | `c_types` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `ee_render` | 465 -> 432 | 552 -> 500 | 35 -> 34 | 1021 -> 936 | 322 -> 295 | 202 -> 189 | 710 -> 681 | 390 -> 368 | 319 -> 294 | 1218 -> 1169 |
| `ee_game` | 1989 -> 1988 | 399 | 202 -> 201 | 2402 -> 2401 | 166 -> 164 | 1016 | 1410 -> 1409 | 1199 -> 1198 | 2758 -> 2747 | 3985 -> 3961 |
| `ee_sim` | 56 -> 55 | 25 -> 24 | 3 | 93 -> 91 | 9 | 1667 | 413 | 786 | 169 -> 168 | 1283 -> 1278 |

`[world]` unchanged (ee_render 12). Lines: `crates/` +2,758 / -11,794 (`golden_modman.txt` included).

Verification (Windows; A = an `origin/rust` `ad4e68f74` test-profile build, same data: the main checkout's open tree):
- both builds link (`tools/build_game.py`, release and `--test-profile`); `cargo clippy --workspace --all-targets
  -D warnings` clean; `rust_build.py gate` PASS; `RETAIL_GLTF_DIFF: PASS (3 models)` (now over the cache's meshes);
- oracle seed 2 PASS (106 digests, 4 without a golden); `effects` seed 2 PASS (3 digests);
- `gates.sh` GATES PASS: tour; ai-game PT 9936, units [5, 28, 28], `alive_computers [2, 3]`, `classic_lua` x2; lan-game
  PT 2913/2914;
- `core` vs `20261208-022505-A`: r45i's figures exactly (all `<= 0.0072%` but `stone-volcano` 1.4385%, the jitter
  mode, and `industrial-home-near` 0.0237%; crater 0% PASS); `core` A/B 0% on every shot but `stone-volcano` 1.4337%
  (the base's own run-to-run mode, r4-step2);
- `extended` vs `20261208-024233-A`: all `<= 0.0100%` (`world2d-labels` 0.0100%, `world2d-placement` 0.0071%);
- `procmodels` A/B 0% on every shot; `two-games` PASS (static share 0.5 in both games);
- an EE-SIM headless game (seed 2, 1,200 game seconds, release `EE-SIM.exe`): exit 0, both computers at 49 units.

### R4 step 5 (part 1): what the 3D world and its glue no longer need (2026-12-10, branch `r4del`)

Audited `dx7/`, `gx/`, `ge/`, `geval/`, the `Raster` trait, the render glue in `ee_game/src/gamecpp` and `rts/` against
their readers under the wgpu renderer. Almost nothing was dead by name (a one-reference scan found only test helpers):
what could go was what still had a writer but no reader.

Deleted (one commit each):
- `dx7/digest2d.rs` and `EE_DRAW2D_DIGEST` (the HUD 2D lane's check; nothing runs it).
- The classic sky: the sky, star and cloud *models* `ro_terrain` still built and refilled every frame for a
  `Raster::draw_sky` that drew nothing (the sky pass builds its meshes from the frame's facts, `sky_meshes`);
  `Raster::draw_sky`, `Raster::rear_clipping` (it bracketed the sky draw alone) and `ee_gamecpp_ro_rear_clipping`;
  the terrain scene's highlight, grid, grid-run and line hooks (no-ops since `TerrainPass` draws them) and the scene
  facts only they read. The sky and area-effect textures are loaded and released as before. The sky meshes' test now
  pins them against the frame's facts (`sky_frame`, `cloud_layer`) instead of the classic models.
- The scene's lights off DX7 and GX: `renderer::lights::SceneLights` (eight slots: add to the first free, update one
  in use, clear; the light as the device stored it) replaces DX7's `gLightsInUse` + `AddLight`/`UpdateLight`/
  `RemoveLight`/`RemoveAllLights` (and their 13 golden cases in `golden_raster.txt`), the `Gx` trait's
  `device_set_light`/`device_light_enable`, the GX device's light table and switches, and `device_light{,_specular}`.
  `ge_model_state` and `ee_dx7r_light_terrain` read the renderer's slots. Also deleted: the GX device's material
  (`SetShadingColorSource`'s white material: written, never read), `GxLight`, `GxMaterial`, `GxColorValue`,
  `GxVector`. The scene light's record is a `Mutex` (was an `UnsafeCell` with an `unsafe impl Sync`).
- `RTSGraphics::Render`'s test-only save-under pointer branch (production draws the sprite, `renderer::pointer`) with
  its `GraphicsCpp` shims (`mouse_begin_frame`, `mouse_save_under`, `mouse_draw`, `mouse_restore_under`,
  `mouse_end_frame`, `u38`) and `ge_direct`'s three origin-less wrappers.
- `Raster::model_prepare` (GE's `PrepareTransforms`, a no-op since R4.5b step 1) and its 43 calls.
- `ee_dx7r_clear` (no caller since the classic 3D clears went).

Left, and who deletes it:
- **Still live for the 3D world (the next R4 steps, each a port, not a deletion):**
  - *The 3D draw state.* `ge_model_state` reads GE's per-screen render state (blend, depth, depth range, alpha test,
    fog, the lighting flag, colour source, culling, specular, colour key) and GE's ambient; the `Raster` setters, the
    lighting set-ups (`gfx/lighting.rs`) and the render objects write it through `gamecpp/rast.rs` and the DX7 `Set*`
    filters into the GX device's render states. The old UI's 2D draws use the same records, so moving the 3D state into
    a renderer-owned draw state (written by the setters, read by the recorders) is its own step; after it, DX7's state
    filtering and GE's screen records serve 2D only.
  - *The `Raster` trait* is the effects' and units' draw API (two impls: the production table and the tests'
    `LogRaster`, which pins every effect's call sequence). It goes when the effects emit typed draw lists.
  - *The render glue* (`gamecpp/render_object.rs`, `ro_views.rs`, `ro_models.rs`, `ro_lists.rs`, `ro_units.rs`,
    `ro_raster.rs`, `rast.rs`, `effect_host.rs`, `gfxops_direct.rs`, `render_to.rs`): every function has a caller;
    they are the render objects' scene bodies that fill the frame description, the recorders, the GE state access
    and the screenshot / post-game map capture over GX surfaces. They shrink as the two items above land.
  - *GX as the device owner.* The `Renderer` gets its colour and depth targets from GX (`gx::ffi::draw_into_frame`,
    `with_renderer`); the swap chain, present, adapter selection and the `EE_WGPU_*` switches are GX's. The renderer
    can own them once nothing draws through GX surfaces (after iced Phase 3).
  - `ge/physical.rs` (the volumes' visibility tests), `ge/model_geom.rs` (the built models' bounds and normals),
    `geval/` (the viewport, the value codecs, `vertarr`'s 2D and effect-batch arrays), `ge/light.rs` (the light's
    record), the DX7 water clock (`ee_dx7r_transform_to_camera`).
- **Old UI 2D, deleted by iced Phase 3 with `ee_ui`:** `dx7/` (screens, surfaces, `draw2d`, text, filters, the
  rasterizer's activation, scene and 2D/3D transforms, `scrobj_replay`, `surfstore`), `gx/` (surfaces, blits, the 2D
  pipeline and its keys, present, `EE_GX_STATS`, `EE_GX_CHECK_PRESENT`, `EE_GX_RENDER_SCALE`, `EE_GX_LOG`,
  `EE_GX_STDERR`, `EE_GX_NOVSYNC`), `ge/`'s texture manager, textures, bitmaps, fonts, windows, primitives, `list2d`,
  `game_hosts`, `cppobj`, the GE rasterizer object, `render_lobby`, the `GraphicsCpp` `cpp_shims!` (RTSGraphics' loop,
  the lobby's), `screens/cu_direct.rs`, the editor's terrain previews, the epoch backgrounds, and the pointer thread
  (`rts/mouse_pointer.rs`, `gfx/mouse_frame.rs`: it draws on the primary while the old UI waits; the sprite needs a
  frame, winit's hardware cursor is MODERNIZATION_PLAN E2).
- **Found:** `EE_GX_NULL3D` (`--no-render`) only skips GX's draws, which are now the old UI's 2D: the wgpu passes
  ignore it, so `--no-render` games draw the whole 3D world. A successor (the renderer skipping its passes between
  key scenes) is a test-speed change for the gates' AI games; not made here.

Census (origin/rust `05b3b3a04` -> `r4del`; ratchet PASS, nothing rose; `[world]` unchanged):

| Crate | `unsafe_blocks` | `unsafe_fn` | `unsafe_impl` | `repr_c` | `unsafe_total` | `raw_ptr_fns` | `c_named_fns` | `ptr_casts` | `c_types` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `ee_render` | 432 -> 428 | 500 -> 493 | | 34 -> 30 | 936 -> 925 | 681 -> 670 | 368 -> 366 | 294 -> 293 | 1169 -> 1158 |
| `ee_game` | 1988 -> 1987 | 399 | 9 -> 8 | 201 | 2401 -> 2399 | 1409 -> 1405 | 1198 -> 1197 | 2747 -> 2746 | 3961 -> 3957 |

Lines: `crates/` +285 / -1,235.

Verification (Windows; A = an `origin/rust` `05b3b3a04` test-profile build, same data: the main checkout's open tree):
- both builds link (`tools/build_game.py`, release and `--test-profile`); `cargo clippy --workspace --all-targets
  -D warnings` clean; `rust_build.py gate` PASS; `RETAIL_GLTF_DIFF: PASS (3 models)`;
- oracle seed 2 PASS (106 digests, 4 without a golden); `effects` seed 2 PASS (3 digests);
- `gates.sh` GATES PASS: tour; ai-game PT 10082, units [5, 28, 28], `alive_computers [2, 3]`, `classic_lua` x2;
  lan-game PT 2962/2965;
- `core` vs `20261208-022505-A`: r45j's figures exactly (all `<= 0.0072%` but `stone-volcano` 1.4385%, the jitter mode,
  and `industrial-home-near` 0.0237% unsteady; crater 0% PASS); `core` A/B 0% on every shot but `industrial-home-near`
  0.0002% (unsteady in both runs);
- `extended` vs `20261208-024233-A`: all `<= 0.0100%` (`world2d-labels` 0.0100%, `world2d-placement` 0.0071%);
- `procmodels` A/B 0% on every shot; `two-games` PASS (static share 0.5 in both games, 0 rebuilds);
- an EE-SIM headless game (seed 2, 1,200 game seconds, release `EE-SIM.exe`): exit 0, both computers at 49 units.

### R4 step 5 (part 2): the 3D scene's draw state in the renderer; `--no-render` in the renderer (2026-12-10, branch `r4ds`)

Done (one commit each):
1. **The 3D scene's draw state is the renderer's** (`renderer::scene_state::SceneState`, a field of `Renderer`): the
   lighting flag, the ambient colour and intensity (and their product), the fog (state, kind, colour, range and
   scale), the blend pair, depth mode and compare, the alpha test (on, compare, reference), the shading colour source,
   culling, specular, colour keying, the 3D viewport's view rectangle and depth range, and the water's ripple and
   clock. Each field holds the last value set, as GE's record did.
   - Writers: the lighting set-ups (`render_object::apply_lighting`), the effects' and units' raster table (its
     setters, `raster_direct::scene`), the water scene, the picker's `GetFogFactor`, the depth range, the camera's
     viewport, the command units' arrow (`cu_direct`), the start-up states and the render objects' alpha reset.
   - Readers: `Renderer::model_state` (the models', effects' and shadows' recorders; was `ge_model_state` over GE's
     record), `Renderer::gather_terrain_lights` (was `ee_dx7r_light_terrain`), `SceneState::transform_to_camera`
     (was `ee_dx7r_transform_to_camera` with DX7's `WATER_TIME` static), the raster table's getters, the 3D goal
     text's clip.
   - Both: the UI's polygons scene (its 2D polygons, and the command units' arrow, a 3D model drawn among them) and
     the start-up states write the rasterizer and the scene state. The 3D scenes keep setting the viewport on the
     rasterizer too: the old UI reads it (the minimap, the pointer's view test).
   - The effects' screen lines (`Raster::screen_line`: the marching order lines) are still drawn by DX7's 2D lines
     inside the effects' scene: they set the scene's states on the rasterizer first (`Rast::set_scene_states`).
   - Deleted: `ge_model_state`, `ee_dx7r_light_terrain`, `ee_dx7r_transform_to_camera`, DX7's water clock static,
     GE's water ripple, DX7's unread debug colour, the forwarders the raster table used (`ee_dx7r_set`,
     `ee_dx7r_set_float`, `ee_dx7r_set_color`, `ee_dx7r_set_culling`, `ee_dx7r_set_fog_range`, `EeDx7RastSet`,
     `EeDx7RastColor`), `raster_direct::Rast`, the gamecpp `Rast` getters and setters only the 3D world used, and
     the raster table's rasterizer/screen entries (one `can_modulate_alpha` entry: a card capability, not a state).
   - **Proof:** a throw-away diagnostic build kept a third record written by every writer, as the shared one was,
     and compared it at each 3D read with the scene state and at each DX7 2D draw with GE's record, over `core`,
     `extended` and the orders exercise. No 3D read differed. The 2D bitmaps differed only in fog attributes and
     ambient, which GX's 2D pipeline never reads (its uniform takes the alpha test, colour key and stage states; its
     pipeline key the blend, cull, depth and shade mode). The marching lines differed in blend, depth and alpha test:
     hence `set_scene_states`. PORT_LEARNINGS "R4 step 5, part 2".
2. **`EE_GX_NULL3D` (`--no-render`) in the renderer.** GX still decides the key scenes at `BeginScene` and tells the
   renderer (`Renderer::set_world_drawn`); between key scenes the renderer skips its world passes
   (`Pass::draws_world`: sky, terrain, water, shadows, models, effects) and drops their recorded draws. The in-world
   2D and the pointer still draw; a key scene draws everything, as before.
3. **`ge/golden_model_geom`'s three functions deleted** (`scale_removal`, `tag_point_order`, `frame_is_sound`; their
   class `GEModel` went in r45j) with their golden cases: the golden lines keep the C++'s first three digests (the
   volumes, the normals, the graphics transform; the four printed lines' columns are the C++'s, the header digest
   recomputed over the 500 truncated lines).

Left, and who deletes it:
- **The `Raster` trait and typed draw lists (not started here).** The effects (~30 `gfx/effect_*.rs` kinds), the
  units' scene (`gfx/ro_units.rs`), the ground shadows and the terrain's scene still draw through the trait's 88
  methods; `LogRaster` pins each effect's call sequence. The next step (a lane of its own): an effect draw list type
  (model draws with their `ModelDrawState`, quad batches, sprites, screen lines, labels, the state changes as
  values) that the effects push into and the renderer's recorders consume; first a test helper turning such a list
  into today's `LogRaster` lines, so the pins carry over unchanged; then the effects kind by kind; then the trait.
- **The render glue** shrinks with that: `rast.rs` keeps the 2D rasterizer calls and the scene accessor,
  `ro_models.rs` the recorders, `ro_raster.rs` the table.
- **DX7's state filters, GE's screen records and the GX device's render states** serve the old UI's 2D only: iced
  Phase 3 deletes them with `ee_ui`; `set_scene_states` goes when the marching lines move to `Pass::World2d` (a port
  with its own captures).
- `ge/rastobj.rs` keeps the base's ambient and culling (DX7's filters read them), `geval::vertarr::float_to_long`
  (the ambient's byte rounding) and `ge/light.rs` (the light record).

Census (origin/rust `2eac7ab39` -> `r4ds`; ratchet PASS, nothing rose; `[world]` unchanged):

| Crate | `unsafe_blocks` | `unsafe_fn` | `unsafe_total` | `raw_ptr_fns` | `c_named_fns` | `int_dispatch` | `untyped_fns` | `c_types` |
|---|---:|---:|---:|---:|---:|---:|---:|---:|
| `ee_render` | 428 -> 415 | 493 -> 476 | 925 -> 895 | 670 -> 653 | 366 -> 350 | 101 -> 100 | 189 -> 188 | 1158 -> 1156 |
| `ee_game` | 1987 -> 1983 | 399 | 2399 -> 2395 | 1405 -> 1404 | 1197 | | | 3957 -> 3954 |

Verification (Windows; A = an `origin/rust` `2eac7ab39` test-profile build, same data: the main checkout's open tree):
- both builds link (`tools/build_game.py`, release and `--test-profile`); `rust_build.py gate` PASS (workspace tests,
  `clippy --workspace --all-targets -D warnings`, rustfmt); `RETAIL_GLTF_DIFF: PASS (3 models)`;
- oracle seed 2 PASS (106 digests, 4 without a golden); `effects` seed 2 PASS (3 digests);
- `gates.sh` GATES PASS: tour; ai-game PT 9765, units [5, 28, 27], `alive_computers [2, 3]`, `classic_lua` x2 (the
  first `--no-render` game with the world passes skipped between key scenes; the log's `GX: null 3D device, one
  scene every 1000 ms`); lan-game PT 3016/3017. The ai-game alone on A and B the same evening: A PT 9713, units
  [5, 28, 27]; B PT 9936, units [5, 28, 28] (r4del's B: 10082, [5, 28, 28]): the same outcome;
- `core` A/B: 0% on all 27 shots (crater 0% PASS). Against `20261208-022505-A`, A and B give the same figures, which
  are p3a's (`371d5a075` turned every `ui_iced` switch on: the iced HUD differs from the old one the reference shows,
  0.50-17.91%), not this branch's;
- `extended`: with the iced HUD on, `ui-world2d`'s box select does not settle on A either (p3a); with
  `--config ui_iced.hud=false` every session passes. Against `20261208-024233-A`: all `<= 0.0100%` but `editor-grid`
  17.64% (the iced scenario editor's panel, p3a, the same on A) and `ortho` 0.0266%/0.0205% (the strip below). A/B
  (HUD off): 0% on every shot but that strip in B's first `ortho` run; three reruns of `ortho` on B: 0% vs A;
- `procmodels` A/B: 0% on every shot in most runs (the strip below); `two-games` PASS (static share 0.5 in both
  games, 0 rebuilds);
- an EE-SIM headless game (seed 2, 1,200 game seconds, release `EE-SIM.exe`): exit 0, both computers at 49 units.
- On the tip with `origin/rust` `1d6757196` merged (p3-0, p3-5a, p3-6a, p3-6b): both builds link, `rust_build.py
  gate` PASS, the census ratchet PASS, `gates.sh` GATES PASS (ai-game PT 9944, units [5, 28, 28], `alive_computers
  [2, 3]`; lan-game PT 2998/2998). Flakes met on the way, each passing on its rerun: the tour's view-move frame
  byte-identical to the one before (a stale read-back: no null 3D device in its log), the lan-game joiner's time-out
  (twice), `ee_net` `udp_lan_query_collect_datagrams_real_time_window` and `ee_won_net` `golden_asyncop`'s
  "wait time below an hour+1" under load.
- **Open: an intermittent one-row strip** (row 814, x 0..241, and 8 pixels of row 24: the view's edges under the
  HUD's left panel) in some B sessions (`ortho` 1 of 4, `procmodels` 2 of 8); A showed it in none of 12 runs. A
  session has it on every shot or on none, and B's other runs are pixel-identical to A. Making the UI scene start
  from the 3D states (a trial) did not remove it (1 of 4). In the same series one B run lost a camera step (another
  session-level timing slip of the harness under load). Not explained: reported, not hidden.

### R4 step 5 (part 3): typed draw lists for the effects, the shadows and the terrain scene; render_compare pins the iced HUD off (2026-12-11, branch `r4dl`)

Done (one commit each):
1. **`render_compare` pins the in-game iced screens off** (`RENDERER_PINS`: `ui_iced.hud`, `scenario_editor`,
   `editor_subscreens`, `editor_triggers`, `campaign_editor` = false, before the session's and the run's own pins, so
   a later pin wins; `--iced` keeps the game's defaults). The references (`20261208-022505-A` core,
   `20261208-024233-A` extended) show the old HUD and editor; since p3a turned every switch on, renderer runs differed
   there and `ui-world2d`'s box select did not settle. Tests: `render_compare_tests.py` `IcedPinsTest`.
2. **The draw list** (`gfx/draw_list.rs`): `DrawList` holds `DrawItem`s in order: the state changes (alpha
   reference, fog, ambient, z-buffer and compare, blending, shading source, alpha test, culling, a lighting set-up),
   `FogFactor` (its answer the list's; the fog turned off as the call does), the depth range, a model's operation or
   draw (`ModelOp`: opacity, transforms, scale, textures, colour, frame, tween, scrolls, stretch, `Draw`), a texture's
   frame or wrap, and the batches' `Sprite`, `GroundQuad` and `GroundStrip`. What a draw reads is answered from a
   `SceneReads` taken before it (the renderer's `SceneState` as the draw found it, followed through the list's own
   changes, a lighting set-up's included via `lighting::lighting`'s ops; the camera, its inverse, yaw and pitch; the
   standing plane; the lighting inputs; the fog factor computed as `picker::fog_factor` does). Recording touches
   nothing outside the list. `DrawList::replay` hands the items in order to a `Raster`: the raster table (the
   production recorders) or `LogRaster`, whose lines are therefore every pin's as before (`log_lines`, the test
   helper). The bridge while dispatchers still hold a rasterizer: `drawn_into(x, op.draws(), |l| kind(.., l))`
   (reads only for the draw passes: `EeGfxEffect3DOp::draws`). `Raster` gained `scene_reads`, the raster table
   `lighting_inputs`.
3. **Kinds converted** (each takes `&mut DrawList`, no `R: Raster`): 2D: confirmation, shockwave, parts, trail,
   vortex, marching icons, light glow, decal, sprites; 3D: rising, follow, shot, beam, aged, additive, orbit,
   hurricane, blast, multi, energy wall, damage vent, tracer. Then the ground shadows' scene (one list, replayed
   before the effects' draw) and the terrain scene's states (three lists around its two draws).

Left, and who deletes it (the next round of this lane):
- **Kinds still on `Raster`** (they build or query models, or draw screen-space): the effect batches
  (`effect_batch.rs`: the planes, the batch quads and their flush), farm, earthquake, volcano, weather (built
  meshes: `create_model`, `store_mesh`, vertex reads, bounds), icon/goal (`screen_point`, `draw_text`), particles
  (`screen_point`, `screen_line`); the units' scene (`ro_units.rs`: labels, bars, screen lines, the selection rings
  built in Rust); `ro_terrain`'s sky model and texture loads. They need two more list parts: model building as
  values on the renderer's `BuiltModels` (the effect owns the `BuiltModelId` it gets back; the tests' `LogRaster`
  `built` table becomes the list's), and the screen-space reads (`screen_point` from the frame's viewport, as
  `SceneReads` carries the camera).
- **Then the trait**: the dispatchers (`effect2d`, `effect3d`, `ee_gfx_effect_queues_draw`) make the list and hand it
  to the recorders directly (`ro_models`), `LogRaster`'s formatting moves into `log_lines`, and `Raster`,
  `impl Raster for &EeGfxRaster` and most of `EeGfxRaster` go; `rast.rs` keeps the 2D rasterizer calls and the scene
  accessor, `ro_models.rs` the recorders, `ro_raster.rs` the table's remaining entries.

Census (`origin/rust` -> `r4dl`): ratchet PASS; `ee_render` and `ee_game` unchanged in every column (`ee_render`
`unsafe_total` 895, `crust_int_dispatch` 100: a `kind: u32` on the list's `sprite` had raised it to 101, fixed by
`SpriteKind`).

Verification (Windows; A = an `origin/rust` `6b3838013` test-profile build from a clean worktree, B = this branch;
the main checkout's open tree; iced pinned off by `render_compare`):
- every `LogRaster` pin unchanged (`ee_render` lib: 779 passed with `gx::gpu` and `renderer::` skipped; the GPU tests
  ran in `rust_build.py gate`); `rust_build.py gate` PASS (workspace tests, clippy `-D warnings`, rustfmt); both
  builds link (`tools/build_game.py`, release and `--test-profile`);
- oracle seed 2 PASS (106 digests, 4 without a golden); `effects` seed 2 PASS (3 digests);
- `core` A/B: 0% on every shot but the strip (below), `stone-volcano` (1.45%: A in the volcano's jitter mode, B in
  the reference's, 0.0044% from `20261208-022505-A`) and `industrial-home-*` (unsteady in both runs). Against
  `20261208-022505-A`, B's figures are r45j's/r4del's (all `<= 0.0072%`): the pins remove p3a's 0.5-17.9% HUD
  differences;
- `extended` A/B (`labels`, `ortho`, `editor-grid`, `space`, `trilinear`): 0% but the strip; against
  `20261208-024233-A` all `<= 0.0302%` (`world2d-labels`, the same on A). `ui-world2d` fails on A and B alike with
  the HUD pinned off (the box select's selection stays empty): not this branch's;
- `procmodels` A/B: 0% but the strip;
- `gates.sh` GATES PASS (on the tip with `origin/rust` `1bb786e5d` merged): tour; ai-game PT 9814, units [5, 28, 28],
  `alive_computers [2, 3]`, `classic_lua` x2; lan-game PT 3270/3269;
- harness flakes met (each on A as well): "the frame is blank" at a shot's second capture (`pm-quake` on A and B,
  `middle-home-near` and `map-coast` on B), passing on rerun.

**The strip** (row 814, x 0..241) is not B-only: with r4ds in `origin/rust` it shows in A's sessions as well (A: 4
of 10 HUD sessions: `stone`, `revealed`, `nano`, `space`; B: 2 of 10: `industrial`, `procmodels`). It is one HUD image
row in one of two variants (the reference's red/dark/light row or a lighter one), identical on every shot of a
session whatever the camera, so the world (the z mask under the panels, the frame viewport, the scissor) is ruled
out. A throw-away build logging every GX stage-state write and each textured 2D draw's sampler showed a strip
session and a clean one draw every HUD texture clamped with the same filters, and the blits always sample clamped
(`GxCore::blit_draw`): the device's sampler states are ruled out too. Not found: the old UI's composition of the two
HUD images that share that row at session start (their order, or a dirty-rectangle redraw at the first frames). It
goes with the old HUD in iced Phase 3; until then a renderer comparison reads a 0.0202% `0, 814, 241, 814` box as
this strip.

#### render_compare and the iced switches: re-baselining before P3-7

P3-7 deletes the toolkit, after which `RENDERER_PINS` cannot draw the old HUD and editor. Before it, the references
are taken again with the iced screens on, and the new ones are proved equal to the old ones outside the UI:
1. On one `rust` tip, run `core`, `extended` and `procmodels` twice with the pins (`render_compare.py run --set S`)
   and twice with `--iced`; each pair must compare 0% (the build is steady both ways).
2. Compare a pinned run with an `--iced` run of the same build. Every difference must lie inside the UI regions: the
   top bar, the bottom panel and the minimap, the editor's side panel (measured from the two HUDs' layouts at the
   capture size and recorded as named boxes in `render_compare.py`, as the crater region is). A new `--mask` option
   of `compare` reports the share outside the boxes; it must be 0% on every shot (the world under a transparent part
   of a panel included: a strip there is a renderer difference, not the UI's).
3. Shots whose world differs (the box select of `ui-world2d`, which does not settle under the iced HUD) are fixed in
   the scene script (the iced HUD's drag) before the re-baseline, not masked.
4. The `--iced` runs become the references (`build/render_compare/runs/<date>-A-iced`), named in this document with
   the build they came from; `RENDERER_PINS` and `--iced` go with the toolkit in P3-7 (iced on is then the only way).

### R4 step 5 (part 4): screen-space reads, icon/goal and particles, the units' scene on draw lists (2026-12-11, branch `r4dl2`)

Done (one commit each):
1. **The list's screen-space reads and the units' scene parts.** `SceneReads` gains `screen` (`ScreenAnswer`: the
   main viewport and the orthographic flag, projected by `units::screen_point` as `GetScreenPoint` does),
   `can_modulate_alpha` and `models` (`ModelAnswer`: a loaded model's sub-model offset read from the cache). New items:
   `ScreenPoint` (kept for the log), `ScreenLine`, `Text`, `Label`, `BarSet`/`BarDraw`, `ScreenLines`, `GroupColor`,
   `SubModelOffset`, `StoreMesh` (a built mesh stored in the list's order, the units' rings), the fog type, colour and
   range and the ambient intensity; `ModelOp::FrameTextures`. Bars are named by `BarSlot`, the fog's attributes set back
   as one value (`set_fog_attributes`). The raster table's `screen_point` (raw pointers) became
   `frame_view` (the viewport by value); `ee_gamecpp_ro_screen_point` went.
2. **Icon/goal and particles** draw into lists (`effect3d` replays them).
3. **The units' scene** (`ro_units::render_scene`): three lists around its two hosts' calls (the models' recording
   begun and ended, the effects' pass 5), and the labels (`draw_labels`) one list. `load_media`/`release_media` stay
   on `Raster` (model building).

Left on `Raster` (next round): model building as list values on `BuiltModels` for the effect batches' planes, farm,
earthquake, volcano and weather, `ro_units`' media and `ro_terrain`'s sky model and texture loads; then the
dispatchers hand lists straight to `ro_models`, `LogRaster`'s formatting moves into `log_lines`, and the trait goes.

Census: ratchet PASS; `ee_render` unchanged in every column (`crust_int_dispatch` 100, `crust_raw_ptr_fns` 653: the
table's raw-pointer `screen_point` went, the list's typed `frame_view` came).

Verification (A = `origin/rust` `a7c598447`, B = this branch with `origin/rust` merged; iced pinned off):
- `ee_render` lib 779 passed (`gx::gpu`/`renderer::` skipped; the GPU tests in the gate); `rust_build.py gate` PASS;
  both builds link;
- `core` A/B: 0% but the strip (`middle`), `stone-volcano` (the jitter mode, 1.43%) and `industrial-home-near`
  (unsteady in both runs, 1 pixel); `procmodels` and `extended` (`labels`, `ortho`, `editor-grid`, `space`,
  `trilinear`) A/B: 0% but the strip. A's `ortho` and `space` met "the frame is blank" once each and passed on rerun;
- `gates.sh` GATES PASS: tour; ai-game PT 9944, units [5, 28, 28], `alive_computers [2, 3]`, `classic_lua` x2;
  lan-game PT 3005/3006;
- oracle and `effects` seed 2 **did not run**: EE-SIM stops at "timed out waiting for the lobby's combos (top form 26
  none)" on A's EE-SIM as well: p3-2b (`7fa6b0aad`) made the random map form model-backed and the headless lobby
  driver still waits for the toolkit's combos. Not the renderer's; reported to the iced lane.

### R4 step 5 (part 5): model building and texture loads in the draw list (2026-12-11, branch `r4dl3`)

Done (one commit each):
1. **One test table.** The tests' `LogRaster` builds its models in the test thread's built-model table
   (`raster_direct`'s), which the draw lists use too; its own `BuiltModels` went.
2. **Model building and texture loads in the list.** `DrawList` carries `Resources`: `Live` (the renderer's built
   models through `raster_direct`, `load_texture` and the screen's 32-bit support from the raster table, read only
   when asked) or, in the tests, `Log` (`LogRaster`'s answers: models built in the shared table but neither
   referenced nor bounded, test texture 0x7700, radius 2, a loaded model's vertices the log's). A model made,
   referenced or dereferenced, a vertex moved, vertices copied, a texture loaded happen at once (their answers are
   read) and are kept as `BuildOp` items for the log (`Raster::built`: nothing in production, the line in the
   tests). Material ranges, bounds and normals are list items in order (after the mesh stored before them), so a
   stored mesh and its bounds keep their order. `create_model` takes `ModelCounts`.
3. **Converted:** the terrain's sky and area-effect texture loads (`create_sky_model`, `frame`), earthquake,
   volcano, weather, and the units' media (`load_media`, `release_media`).

Left on `Raster` (next round): the effect batches (`effect_batch.rs`: the planes, the batch quads and their flush,
which the table's `sprite`/`ground_quad`/`ground_strip` run), farm, the C++-side builds in `ee_game`
(`effect_host`'s volcano build); then the dispatchers hand lists straight to `ro_models`, `LogRaster`'s formatting
moves into `log_lines`, and the trait goes.

Census: ratchet PASS; `ee_render` unchanged in every column (a four-`u32` `create_model` had raised
`crust_untyped_fns` to 189: the list's takes `ModelCounts`).

Verification (A = `origin/rust` `5a3dfe52c` built in a clean worktree, B = this branch; iced pinned off):
- `ee_render` lib 779 passed (`gx::gpu`/`renderer::` skipped); both builds link;
- oracle seed 2 PASS (106 digests, 4 without a golden; the game to the 2700 s cap: units 5/105/108) and `effects`
  seed 2 PASS (3 digests), on the tip with `origin/rust` `3e7664e1e` (the EE-SIM lobby fix) merged;
- `core` A/B: 0% but the strip (`middle`, and `industrial`, unsteady in both runs); `stone-volcano` 0% (the volcano
  now builds and draws through lists); `procmodels` A/B: 0% on every shot (earthquake, weather, farm); `extended`
  (`labels`, `ortho`, `editor-grid`, `space`, `trilinear`) A/B: 0% but the strip;
- `gates.sh` GATES PASS: tour; ai-game PT 9906, units [5, 28, 28], `alive_computers [2, 3]`, `classic_lua` x2;
  lan-game PT 3160/3159;
- `rust_build.py gate`: the known flake `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags` (930 passed, 1
  failed); the rerun below.
  The second run met `ee_net`'s `tcp_listen_accept_connect_send_recv_close_with_events` (a socket under the
  machine's load; `ee_net` untouched here); the third run: `rust_build.py gate` PASS.

### R4 step 5 (part 6): every kind's draw and build in lists (2026-12-11, branch `r4dl4`)

Done (one commit each):
1. **A list's model building all at once.** The mesh stored, its material ranges, bounds and normals happen when
   recorded (logged as `BuildOp`), so a reader after them (the volcano build's `bounding_volumes`) sees them; the
   units' area rings, refilled between their draws, use `refill_mesh` (stored on replay, in order with the draws).
2. **Farm** builds and draws into lists.
3. **The shared planes** (`effect_batch::create_planes`/`release_planes`) and **the ground shadows' quad** made and
   released through lists.
4. **The volcano's mesh build** in `ee_game` (`effect_host`) goes through a list.

Every effect kind, scene and media load now records into a `DrawList`. What `Raster` still is:
- **the production replay target**: `replay` hands items to the raster table, and the table's `sprite`,
  `ground_quad`, `ground_strip` and `effect_batch::flush`/`flush_all` turn the list's sprites into batch quads with
  the scene's states (they are the batch recorder);
- **the tests' log**: `LogRaster` answers the reads (`scene_reads`, `resources`) and prints each replayed item;
- the generic parameter of the dispatchers (`effect2d`, `effect3d`) and the scenes' entry points, which make the
  lists and replay them.

Deleting it (next round): `replay` takes the table (and the scene state) concretely; `effect_batch`'s sprite, quad,
strip and flush become a concrete batch recorder over the scene state (its tests pin the batch quads through a test
recorder instead of `LogRaster`); `log_lines` formats each item itself (the `BuildOp` lines already are), and
`LogRaster` shrinks to the tests' answers; the dispatchers take `&mut DrawList` and their callers make it from
`SceneReads`/`Resources`; `EeGfxRaster` keeps only the entries replay needs.

Census: ratchet PASS; `ee_render` and `ee_game` unchanged in every column.

Verification (A = `origin/rust` `9614f9cb1` built in a clean worktree, B = this branch with `origin/rust` `f1a7b50ec`
merged; iced pinned off):
- `ee_render` lib 779 passed (`gx::gpu`/`renderer::` skipped); both builds link; `rust_build.py gate` PASS on its
  second run (the first met `ee_net`'s `tcp_listen_accept_connect_send_recv_close_with_events` again, a socket under
  the machine's load);
- oracle seed 2 PASS (106 digests, 4 without a golden; the 2700 s cap: units 5/105/108); `effects` seed 2 PASS (3);
- `core` A/B: 0% but the strip (`revealed`, `industrial` unsteady in both runs); B's first `nano` lost its far zoom
  step (the near frame taken at the far shot: a harness slip under load) and was 0% on its rerun; `procmodels` A/B:
  0% on every shot (A's first run met "the frame is blank" at `pm-quake.again`, passing on rerun); `extended`
  (`labels`, `ortho`, `editor-grid`, `space`, `trilinear`) A/B: 0% but the strip;
- `gates.sh` GATES PASS: tour; ai-game PT 9936, units [5, 28, 28], `alive_computers [2, 3]`, `classic_lua` x2;
  lan-game PT 2891/2893.

### R4 step 5 (part 7): the `Raster` trait deleted (2026-12-11, branch `r4dl5`)

Done (one commit):
- **Replay takes the table.** `DrawList::replay(self, &EeGfxRaster)`: the state items set the 3D scene's draw state
  (`raster_direct::scene`), the model and texture items go to `raster_direct`, the lighting set-ups, model draws,
  depth range, screen texts, lines, bars, labels to the table's entries; the read-only items (`ScreenPoint`,
  `SubModelOffset`, `Built`) hand nothing on. A `FogFactor` turns the scene's fog off itself (linear fog only), so
  the table's `fog_factor` entry went with `picker::fog_factor` and `ee_gamecpp_ro_fog_factor`.
- **The batch recorder.** `effect_batch::BatchRecorder` (concrete; `new(&EeGfxRaster)`): the list's sprites, ground
  quads and strips into batch quads, a full or ended batch flushed with its states, over the scene state as replay
  left it; the lighting set-ups, camera and batch draw are the table's. Its pins use a test target
  (`BatchRecorder::log`: a line per state change, lighting set-up, `batch quad`, `batch draw`) over the test thread's
  scene state.
- **`log_lines` formats every item** (`DrawItem::log`, the lines `LogRaster`'s trait methods printed) and keeps what
  the log kept (the models made, a loaded model's vertices, a refilled mesh stored). `LogRaster` is the tests'
  answers: `scene_reads`, `resources`, `list(draws)`, `drawn(draws, f)` (the old `drawn_into`).
- **The dispatchers take `&mut DrawList`** (`effect2d`, `effect3d`); their callers make it with the table's
  `list(op.draws())` / `drawn(op.draws(), f)`. The scenes' entry points (`ro_terrain`, `shadows`, `ro_units`
  `render_scene`) take a `drawn: FnMut(bool, &mut dyn FnMut(&mut DrawList))`, the table's `drawn` in the game and
  `LogRaster::drawn` in the tests, so the hosts' calls between the lists stay in order; `draw_labels` records into a
  list. ee_game's direct trait calls (the command units' arrow model, the volcano build) go through lists.

`EeGfxRaster` keeps what replay hands on (`lighting`, `model_draw`, `depth_range`, `draw_text`, `screen_line`,
`bar_set`, `bar_draw`, `screen_lines`, `label`, `batch_draw`) and what a list answers (`camera`, `camera_inverse`,
`camera_yaw`, `camera_pitch`, `frame_view`, `can_modulate_alpha`, `lighting_inputs`, `load_texture`,
`texture_32bit`): every entry is used; only `fog_factor` went.

Left (next round):
- the table's raw-pointer entries typed (`draw_text`/`label` text as `&[u8]`, `bar_set`'s `Option`s with a
  `BarSlot`, `screen_lines` as a slice): ee_game's `ee_gamecpp_ru_bar_set`, `_label`, `_screen_lines` and
  `ee_gamecpp_ro_draw_text` take them as given (only `ro_raster.rs` calls them);
- the glue's split as planned (`rast.rs` the 2D rasterizer calls and the scene accessor, `ro_models.rs` the
  recorders, `ro_raster.rs` the table): not started.

Census (`origin/rust` -> `r4dl5`): ratchet PASS; `ee_render` `crust_int_dispatch` 100 -> 84, `crust_untyped_fns`
188 -> 185 (the trait's `u32` methods); `ee_game` `crust_raw_ptr_fns` 1396 -> 1395, `crust_c_named_fns` 1184 -> 1183
(`ee_gamecpp_ro_fog_factor`); `unsafe_total` unchanged (895, 2360).

Verification (A = `origin/rust` `35d11e447` built in a clean worktree, B = this branch, `origin/rust` unchanged
since; iced pinned off):
- `ee_render` lib 779 passed, as before the change (`gx::gpu`/`renderer::` skipped); clippy `-D warnings` on
  `ee_render` and `ee_game` (all targets) clean; both builds link (`tools/build_game.py`, release and `--test-profile`);
- oracle seed 2 PASS (106 digests, 4 without a golden); `effects` seed 2 PASS (3 digests);
- `core` A/B: 0% on every shot but the strip (17 shots, `stone` and `revealed`). First runs met two harness slips under
  load, each passing on rerun: B's `stone` lost its zoom steps (the near frame at `stone-home-mid`/`-far`/`fog-edge`)
  and A's `revealed` took `map-home-later` at another camera place; `middle-home-near` (a 0.0007% run on row 814) was
  0% on A's rerun;
- `extended` (`labels`, `ortho`, `editor-grid`, `space`, `trilinear`) A/B: 0% but the strip; A's `ui-world2d` failed
  ("halt at PT 1000: the simulation is at PT 1470", known with the HUD pinned off) and stopped A's set, so the other
  five ran again into it;
- `procmodels` A/B: 0% on every shot;
- `rust_build.py gate` PASS on its second run (the first met the known flake
  `device_dropped_bind_groups_stay_bounded_when_the_gpu_lags`: 930 passed, 1 failed);
- `gates.sh` GATES PASS: tour; ai-game PT 9945, units [5, 28, 28], `alive_computers [2, 3]`, `classic_lua` x2;
  lan-game PT 2925/2931.

### R4 step 5, typed replay callbacks (2026-12-12)

The raster table receives byte slices for both kinds of text, references for label clipping, a slice for line
batches and a typed bar slot with optional geometry and colours. The bar and line callbacks now point directly at
the recorders. Replay retains the first-NUL text boundary and avoids allocating a terminated copy of each string.
The glue split and pixel comparison remain open.

### R4 step 5, raster callback consolidation on Linux (2026-12-12)

In `7c7ea3cb6`, the depth, goal text and label callbacks live in `ro_raster.rs`. The table uses the lighting
enum directly, hands batches to the recorder and sends single lines to the screen drawing function. The
unit opacity host moved to `ro_units.rs`. A label borrows one or both clipping rectangles for the duration
of the call, preserving view-before-strip order at both boundaries. The rest of the terrain and viewport
helpers in `rast.rs` remain in place.

Linux release comparison with iced on, `0a5c1fa0b` against `2d038af21`, seed 7 under Xvfb. All ten
`extended:labels` and `core:stone` shots were steady within each run. At tolerance 8, nine shots had no
differing pixels, including the later crater. The rising volcano differed by 1.5811% at PT 1240. Repeating
both runs reproduced that difference on the baseline alone. Its second capture matched both new captures
at tolerance 8. Evidence in `build/p3-render-comparison` and `build/p3-stone-{before,after}-repeat`.
The 10 game render-object tests and 379 graphics tests passed, as did workspace Clippy and the unsafe
ratchet. The other renderer sessions and the Windows gates have not run for this change.
