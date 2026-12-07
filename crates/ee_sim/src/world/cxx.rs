//! The C++ classes the game core's records (ee_sim records.rs) point to: opaque, each renamed to its C++ class
//! (rust/cbindgen.toml); kept out of records.rs, whose definitions and uses the records header split lists.

/// `class EEPlayer` (a world's player; C++ only).
pub struct EeCxxWorldPlayer {
    _opaque: [u8; 0],
}
/// `class EEMap` (the world's map; C++ only).
pub struct EeCxxMap {
    _opaque: [u8; 0],
}
/// `class GETerrainMesh` (the map's terrain mesh: the C++ handle of its Rust object, ee_render ge tmobj.rs; no
/// vtable, so the object is that one pointer).
pub struct EeCxxTerrainMesh {
    _opaque: [u8; 0],
}
/// `class TSReadWriteLock` (the world's lock).
pub struct EeCxxReadWriteLock {
    _opaque: [u8; 0],
}
/// `class TSCriticalSection` (the ghost units' lock).
pub struct EeCxxCriticalSection {
    _opaque: [u8; 0],
}
/// `class EEEffectManager`.
pub struct EeCxxEffectManager {
    _opaque: [u8; 0],
}
/// `class EEInfluenceTable`.
pub struct EeCxxInfluenceTable {
    _opaque: [u8; 0],
}
/// `class EEScenarioManager`.
pub struct EeCxxScenarioManager {
    _opaque: [u8; 0],
}
/// `class EEEnvironmentManager`.
pub struct EeCxxEnvironmentManager {
    _opaque: [u8; 0],
}
/// `class EEPCalamityHelper` (the game state's saved calamities).
pub struct EeCxxCalamityHelper {
    _opaque: [u8; 0],
}
