# Renderer: follow-up brief (2026-12-07 — historical / superseded)

> **Historical note:** R3 and R4.1–R4.5a are complete; the classic 3D renderer and `render.engine` switching were
> deleted in R4.4a (all 3D rendering runs unconditionally on `wgpu`). See
> [renderer-simplification-plan.md](renderer-simplification-plan.md) for current status and per-merge checks.

The brief for the next agent on the renderer simplification. The spec is
[renderer-simplification-plan.md](renderer-simplification-plan.md): read its "Owner decisions", "Checks per merge",
"Don't" and the **Hand-off** section (written by the last lane: how the module is organised, the playbook for a
pass, the reference scenes, the pitfalls, notes on R3.5 to R3.9). This brief adds the review findings and the order.

## State on `rust` (efc44a3ad and later)

- Under `render.engine: wgpu` the new renderer draws the sky (R3.1), the terrain (R3.2), the water (R3.3) and the
  units' scene's models (R3.4, first part). Everything else is the classic path in the same frame.
- `render.engine: classic` is the default and draws as before. The oracle (seed 2) is identical either way.
- The reference tools: `tools/render_compare.py` over `tools/harness/render_scenes.py` (set `core`, 27 shots).
  Classic-vs-classic noise is near zero (see the plan's Hand-off for the floor).
- The tour now checks that the game view follows the camera (`view_moves`); the old render check passed a blank
  3D view for a day (H1b wave 4, 59b022549, fixed in b74a06659).

## Review findings: fix these first

1. **Trees are drawn wrong under wgpu (R3.4 models).** In `map-overview` (9.08% different) the broadleaf trees'
   canopies lose their texture and draw as dark, ragged silhouettes; conifers are patchy. The editor shots
   (`editor-far` 3.54%, `editor-brush` 2.67%, `editor-mid` 0.57%) differ at the left edge, probably the same cause.
   `map-coast` (0.31%) and `map-island` (0.80%) were not looked at. Suspects, from the lane's own notes: colour keying
   is not done (GX discards a keyed texel; the trees' textures likely use it), the alpha test, the texture stage
   assumed modulate, the address mode assumed wrap, `Textures-4x` not searched. Start from
   `build/render_compare/r4-classic-vs-wgpu/` in the worktree that made it, or retake: classic vs wgpu, set `core`.
   This must reach the noise floor before anything else in R3.
2. **The census ratchet rose in ee_render** with R3.4a: `crust_int_dispatch` +1, `crust_raw_ptr_fns` +2,
   `crust_ptr_casts` +2 (the model reads in `dx7/draw_ffi.rs`). Bring them back down (typed reads instead of the
   integer-dispatched `ee_ge_mod_get` / raw handles) or move the reads to where they can be safe.
3. **Windows clippy** failed on the lane's code at merge (fixed in the merge: an allow with its reason on
   `GeModels::facts`, a `PathedPiece` type alias, test-module allows). Run `cargo clippy --workspace --all-targets
   -- -D warnings` on Windows before every report: the lane ran it only partly.
4. **The rest of R3.4**: selection and area rings (the ring mesh is stored again per unit with that unit's colours:
   `MeshKey` needs the content for small meshes), placements; then the models' recorder can open before the rings.
5. **Model gaps** (not seen in the scenes, still required): specular, colour key, the texture pack, the mesh table
   forgetting meshes between games (a new game keeps the last game's meshes on the GPU).
6. **Terrain gaps**: tile layers resident per chunk (polygons are still rebuilt each frame); the editor's grid mode
   and the map's grid runs are still classic.
7. **Not covered by any scene**: the star boxes (add a `space` session), the trilinear path (add a config run), the
   orthographic view.

## Then the rest of R3, in order

R3.5 ground shadows, R3.6 effects (by draw primitive, not by kind; pin the volcano's particles first), R3.7
in-world 2D (bars, labels, placement lines, selection box), R3.8 the minimap as a texture (the iced HUD needs it: see
[iced-followup.md](iced-followup.md)), R3.9 the pointer as a sprite. Notes for each are in the plan's Hand-off.
When R3 is complete: `render.engine: wgpu` becomes the default, the classic path stays one main merge, then R4.

## Rules (unchanged)

- Keep the original look. Every difference above the noise floor is explained; an intended improvement is a
  request for the owner's direct approval, never merged by the lane.
- Don't port UI drawing (iced replaces it). In-world 2D and the minimap texture are renderer work.
- Same crate (`ee_render/src/renderer/`), feature by feature behind `render.engine`.
- Idiomatic Rust, typed ids, no `repr(C)` for new types, no new global mutable state, no D3D7 emulation under new
  names. Don't burn down unsafe in `ge/`, `dx7/`, `gx/` (R4 deletes them).
- Everything unit tested: frame-description logic without a device; pixel tests on the fallback adapter.

## Checks before each merge

Both builds (`tools/build_game.py`, normal and `--test-profile`); `tools/rust_build.py gate` with Windows clippy;
the census ratchet against `origin/rust`; `gates.sh`; a tour with `render.engine=wgpu`, **looking at
`gameplay.bmp`**; the full `core` reference report classic vs wgpu with every difference above the floor explained
and its PNG looked at; oracle seed 2 identical to a base built from `origin/rust` (not the stale shared reference).
Copy the test exe aside for reference runs.
