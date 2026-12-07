//! The RTS Engine's bodies in Rust (LLE round 8: `src/RTS Engine`): the C++ classes stay the types the game holds
//! and subclasses (`ee/EEPhysics.h`, `ee/EEGraphics.h`, ...), their members forward here, and the C++ calls the
//! bodies make are one-statement shims in the classes' own units (`ee_base::cpp_shims!`).

// `c_long`/`c_ulong` are the build's `long`: 32 bits on Windows, 64 on LP64, so their casts are needed on one of
// them; the platform objects' trait implementations hand raw pointers to the C ABI
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref)]

pub mod frame;
#[cfg(not(test))]
pub(crate) mod ge_direct;
pub mod graphics;
pub mod map;
pub mod minimap;
pub mod mouse;
pub mod mouse_pointer;
pub mod physics;
pub mod render_objects;
pub mod tile;
pub mod units;
pub mod world;

// The C++ classes the RTS Engine's records point to (opaque; `class TSThread`, `class GESurface`, ... in the
// generated header: rust/cbindgen.toml's renames; excluded there, so no `struct X;` is emitted). C-layout with no
// field: FFI-safe behind a pointer (the records' `fields` shims return records that hold them).
/// `TSThread` (a Rust thread object, ee_base ts).
#[repr(C)]
pub struct EeCxxTsThread {
    _opaque: [u8; 0],
}
/// `TSEvent` (a Rust event, ee_base ts).
#[repr(C)]
pub struct EeCxxTsEvent {
    _opaque: [u8; 0],
}
/// `TSCriticalSection` (a Rust section, ee_base ts).
#[repr(C)]
pub struct EeCxxTsSection {
    _opaque: [u8; 0],
}
/// `GESurface` (a reference-counted C++ object over its Rust surface).
#[repr(C)]
pub struct EeCxxGeSurface {
    _opaque: [u8; 0],
}
/// `GETexture` (a reference-counted C++ object over its Rust texture).
#[repr(C)]
pub struct EeCxxGeTexture {
    _opaque: [u8; 0],
}
/// `GEWindow` (a C++ object that is its Rust window alone).
#[repr(C)]
pub struct EeCxxGeWindow {
    _opaque: [u8; 0],
}
/// `EEMouse` (was `RTSMouse`).
#[repr(C)]
pub struct EeCxxRtsMouse {
    _opaque: [u8; 0],
}
/// `EEGraphics` (the graphics thread object: its record is rts graphics.rs' `EeRtsGraphicsFields`).
#[repr(C)]
pub struct EeCxxRtsGraphics {
    _opaque: [u8; 0],
}
/// `GERasterizer`.
#[repr(C)]
pub struct EeCxxGeRasterizer {
    _opaque: [u8; 0],
}
/// `UIManager`.
#[repr(C)]
pub struct EeCxxUiManager {
    _opaque: [u8; 0],
}
/// ee_render gfx mouse_frame.rs' `EeGfxMouseFrame` (not C-layout: its own crate's object), as the mouse's record
/// holds it (renamed `struct EeGfxMouseFrame`).
#[repr(C)]
pub struct EeCxxGfxMouseFrame {
    _opaque: [u8; 0],
}
/// ee_base time's `EeTimeTimer` (not C-layout), as the physics' record holds it (renamed `struct EeTimeTimer`).
#[repr(C)]
pub struct EeCxxTimeTimer {
    _opaque: [u8; 0],
}
