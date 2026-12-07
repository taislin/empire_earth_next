# R5a.3 the renderer reads a snapshot

The lane's state, moved from RUST_PLAN's Progress table. Each round rewrites this file to the
current state; the round's story goes in PORT_LEARNINGS.md.

**Done for units, players, the map and the camera** (branch `rust-r5a-snap`; PORT_LEARNINGS "R5a.3", with the measured read table): FrameStarting under the existing read lock is the capture (`ee/EERenderSnapshot.h`, the render lists, the effects' `Queue`); after it the render phase reads no unit, player or physics state, and the unit picker holds ids, so the graphics thread takes no unit references. Left: the effects' own state (stepped by the tick while drawn), the terrain mesh's heights, the see-through flags written in the capture, the UI's CopyData. Sim oracle identical; no tour run

**R0 (2026-12-07):** the terrain mesh's heights and tiles are `ee_sim::terrain::TerrainField` on the map; the
snapshot holds the frame's map (`Snapshot::terrain()`), and every terrain draw, the fog of war and the frame plan take
the field as a parameter. It is still read in place, not copied: the open item is now a copy (or a generation-checked
copy) of the field's rows into the snapshot.
