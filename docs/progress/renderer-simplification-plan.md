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

- `dx7/`, `gx/` (but for what the new renderer reuses: adapter selection, `EE_WGPU_*` switches), `ge/`'s objects,
  `geval/` where unused, the `Raster` trait, the 12 host-op enums, `ge/game_hosts.rs`, the render `cpp_shims!`
  (`GraphicsCpp` and friends), the render glue in `ee_game/src/gamecpp` (`rast.rs`, `ro_*.rs`, `gfxops_direct.rs`,
  `render_to.rs`, `effect_host.rs`, ...) and `rts/ge_direct.rs`, `render_lobby` (with the old lobby), the
  surface-based text, `mouse_frame.rs` and the pointer thread, `EE_GX_*` switches without a successor,
  `EE_DRAW2D_DIGEST`, the retired goldens.
- `openformats/` loads straight into GPU-ready meshes and textures.
- The census should show ee_render's unsafe near zero (the wgpu API is safe).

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
- `gates.sh` (the tour's rendering checks run on whichever engine is the default; add a tour with
  `render.engine: wgpu` from R2 on).
- The scene references (R1) with the report attached to the merge notes; every difference explained.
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
