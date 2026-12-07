//! `RTSMiniMap`'s bodies (LLE round 8, from `src/RTS Engine/Map/RTSMiniMap.cpp`): the mini map's textures, unit
//! layer, locks and battle-flag grid, their release, and `Ping`.
//!
//! The class stays C++ (`ee/EEMiniMap.h`: EEMiniMap, RTSMiniMap folded in with no vtable, is the record and its
//! constructors); its members are the record [`EeRtsMiniMapFields`], the class's only base at offset 0, which Rust reads and writes directly (the bodies are handed the
//! record; RTSMiniMap.cpp is gone). The surfaces, textures and the screen's texture manager are Rust objects
//! (ee_render dx7, ge: [`MiniMapGe`]), the locks too (ee_base ts); the one C++ call left is a surface's release
//! (`EEGraphics`' shim: `UReferenceCounter::Dereference`'s `delete this`).

use core::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, GeTransformation};

use ee_sim::units::obj_fields::EeCxxPlayer;
use ee_sim::world::cxx::EeCxxMap;

use crate::app::minimap::EeAppMiniMap;

use super::{EeCxxGeSurface, EeCxxGeTexture, EeCxxTsSection};

/// `RTSMiniMap`'s members (`ee/EEMiniMap.h`), in the class's order: a base of the class.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeRtsMiniMapFields {
    /// the view trapezoid's corners (bottom left, bottom right, top left, top right; EEMiniMap::Refresh)
    pub mCorner0: Ge2DPoint,
    pub mCorner1: Ge2DPoint,
    pub mCorner2: Ge2DPoint,
    pub mCorner3: Ge2DPoint,
    pub mMapToPixel: GeTransformation,
    pub mPixelToMap: GeTransformation,
    pub mMapToCell: GeTransformation,
    pub mCellToMap: GeTransformation,
    /// the viewing player (`RTSPlayer` is EEPlayer; EEMiniMap's constructor passes gGameState's player)
    pub mViewingPlayer: *mut EeCxxPlayer,
    pub mTerrainTexture: *mut EeCxxGeTexture,
    pub mWorldTexture: *mut EeCxxGeTexture,
    /// the unit layer (system memory)
    pub mUnitSurface: *mut EeCxxGeSurface,
    /// the 0x40 x 0x40 battle-flag grid (Rust's allocation)
    pub mBattleFlags: *mut u8,
    pub mTerrainCriticalSection: *mut EeCxxTsSection,
    pub mUnitCriticalSection: *mut EeCxxTsSection,
    /// the unit layer's locked pixels (EEMiniMap; untouched by the constructor)
    pub mPixels: *mut u16,
    pub mPixelsPerRow: i32,
    /// the battle grid's row length and height (0x40)
    pub mBattleFlagsWidth: i32,
    pub mBattleFlagsHeight: i32,
    // EEMiniMap's own members (scenario/RTS round 5: RTSMiniMap folded in, no vtable; the original's +0x1215c ..)
    /// the cells, their dots and pixels (ee_app minimap.rs)
    pub mRust: *mut EeAppMiniMap,
    pub mU1215C: Ge2DPoint,
    pub mU12164: Ge2DPoint,
    pub mU1216C: Ge2DPoint,
    /// SetMap's map (RefreshView refreshes only with one)
    pub mL12174: *mut EeCxxMap,
    pub mL12178: i32,
    pub mL1217C: i32,
    pub mL12180: i32,
    /// the terrain texture changed
    pub mB12184: bool,
    pub mB12185: bool,
}

/// The Graphics Engine calls the bodies make (Rust objects; the release of a surface is `EEGraphics`' shim).
pub trait MiniMapGe {
    /// `inScreen->CreateSurface(inDescription, outSurface)`
    fn screen_create_surface(
        &mut self,
        screen: usize,
        description: &mut ee_render::ge::texobj::EeGeSurfaceDescription,
        slot: &mut *mut c_void,
    ) -> i32;
    /// `inScreen->GetTextureManager()->MakeTexture(inSurface)`
    fn make_texture(&mut self, screen: usize, surface: usize) -> usize;
    fn texture_reference(&mut self, texture: usize);
    fn texture_dereference(&mut self, texture: usize);
    fn texture_min_filter(&mut self, texture: usize, mode: u32);
    fn texture_mag_filter(&mut self, texture: usize, mode: u32);
    fn texture_mip_filter(&mut self, texture: usize, mode: u32);
    fn texture_addressing(&mut self, texture: usize, mode: u32);
    /// `inSurface->Clear(black, 1.0f)`
    fn surf_clear_black(&mut self, surface: usize);
    fn surf_dereference(&mut self, surface: usize);
    fn verify(&mut self, ok: bool, line: u32, expression: &'static [u8]);
    fn section_new(&mut self) -> *mut c_void;
    fn section_free(&mut self, section: *mut c_void);
}

// `inSurface->Dereference()` (EEGraphics.cpp)
ee_base::cpp_shims! {
    trait MiniMapCpp;
    fn surf_dereference(surface: usize) = crate::screens::obj_direct::ref_release;
}

const OK: i32 = 0;
/// `kSurfaceTexture`, `kSurfaceSystemMemory`.
const SURFACE_TEXTURE: u32 = 5;
const SURFACE_SYSTEM_MEMORY: u32 = 4;
/// `kPixelFormatR5G6B5`, `kPixelFormatA4R4G4B4`.
const FORMAT_R5G6B5: u32 = 7;
const FORMAT_A4R4G4B4: u32 = 2;
/// `kMipFilterNone`, `kAddressingClamp`.
const MIP_NONE: u32 = 0;
const ADDRESSING_CLAMP: u32 = 0;
/// The battle-flag grid's bytes (0x40 x 0x40).
const FLAGS_BYTES: usize = 0x1000;

fn description(
    kind: u32,
    format: u32,
    depth: u32,
    volatility: u32,
    side: u32,
) -> ee_render::ge::texobj::EeGeSurfaceDescription {
    ee_render::ge::texobj::EeGeSurfaceDescription {
        kind,
        pixel_format: format,
        surface_volatility: volatility,
        width: side,
        height: side,
        m14: 0,
        mip_level_count: 0,
        pixel_depth: depth,
        is_3d_renderable: false,
        is_transparency_enabled: false,
        no_alpha: false,
    }
}

/// `RTSMiniMap::RTSMiniMap`: a 128x128 terrain texture (R5G6B5), a 64x64 world texture (A4R4G4B4) and a 64x64 unit
/// layer in system memory, both cleared to black, their locks and an empty 64x64 battle-flag grid.
pub fn construct<G: MiniMapGe>(g: &mut G, m: &mut EeRtsMiniMapFields, player: usize, screen: usize) {
    m.mViewingPlayer = player as *mut EeCxxPlayer;
    m.mTerrainTexture = core::ptr::null_mut();
    m.mWorldTexture = core::ptr::null_mut();
    m.mUnitSurface = core::ptr::null_mut();
    // the terrain texture
    let mut d = description(SURFACE_TEXTURE, FORMAT_R5G6B5, 0x10, 1, 0x80);
    let mut surface: *mut c_void = core::ptr::null_mut();
    let r = g.screen_create_surface(screen, &mut d, &mut surface);
    g.verify(r == OK, 61, b"theResult == keseOK");
    let t = g.make_texture(screen, surface as usize);
    m.mTerrainTexture = t as *mut EeCxxGeTexture;
    g.verify(t != 0, 65, b"this->mTerrainTexture != NULL");
    setup_texture(g, t, 1);
    g.surf_dereference(surface as usize);
    // the world texture (its depth: the previous description's)
    let mut d = description(SURFACE_TEXTURE, FORMAT_A4R4G4B4, 0x10, 0, 0x40);
    let r = g.screen_create_surface(screen, &mut d, &mut surface);
    g.verify(r == OK, 91, b"theResult == keseOK");
    g.surf_clear_black(surface as usize);
    let t = g.make_texture(screen, surface as usize);
    m.mWorldTexture = t as *mut EeCxxGeTexture;
    g.verify(t != 0, 98, b"this->mWorldTexture != NULL");
    setup_texture(g, t, 0);
    g.surf_dereference(surface as usize);
    // the unit layer
    let mut d = description(SURFACE_SYSTEM_MEMORY, FORMAT_A4R4G4B4, 0x10, 0, 0x40);
    let mut unit_surface: *mut c_void = core::ptr::null_mut();
    let r = g.screen_create_surface(screen, &mut d, &mut unit_surface);
    m.mUnitSurface = unit_surface.cast();
    g.verify(r == OK, 124, b"theResult == keseOK");
    g.surf_clear_black(m.mUnitSurface as usize);
    m.mTerrainCriticalSection = g.section_new().cast();
    g.verify(true, 131, b"TSScheduler::CreateCriticalSection(this->mTerrainCriticalSection) == keseOK");
    m.mUnitCriticalSection = g.section_new().cast();
    g.verify(true, 132, b"TSScheduler::CreateCriticalSection(this->mUnitCriticalSection) == keseOK");
    m.mBattleFlagsWidth = 0x40;
    m.mBattleFlagsHeight = 0x40;
    // (zeroed: the original new[]'ed it and cleared it)
    m.mBattleFlags = Box::into_raw(Box::new([0u8; FLAGS_BYTES])).cast();
    g.verify(!m.mBattleFlags.is_null(), 138, b"this->mBattleFlags != NULL");
}

fn setup_texture<G: MiniMapGe>(g: &mut G, t: usize, filter: u32) {
    g.texture_reference(t);
    g.texture_min_filter(t, filter);
    g.texture_mag_filter(t, filter);
    g.texture_mip_filter(t, MIP_NONE);
    g.texture_addressing(t, ADDRESSING_CLAMP);
}

/// `RTSMiniMap::~RTSMiniMap`: the locks, the textures, the unit layer, the battle-flag grid.
pub fn destruct<G: MiniMapGe>(g: &mut G, m: &mut EeRtsMiniMapFields) {
    g.section_free(m.mTerrainCriticalSection.cast());
    g.section_free(m.mUnitCriticalSection.cast());
    g.texture_dereference(m.mTerrainTexture as usize);
    g.texture_dereference(m.mWorldTexture as usize);
    g.surf_dereference(m.mUnitSurface as usize);
    if !m.mBattleFlags.is_null() {
        // SAFETY: the battle-flag grid allocated by `construct`
        drop(unsafe { Box::from_raw(m.mBattleFlags.cast::<[u8; FLAGS_BYTES]>()) });
        m.mBattleFlags = core::ptr::null_mut();
    }
}

/// `GETransformation::Apply(const GE2DPoint&, GE2DPoint&)` (the header's inline arithmetic, in its order).
fn apply(t: &GeTransformation, p: Ge2DPoint) -> Ge2DPoint {
    let m = &t.m;
    Ge2DPoint { x: p.y * m[0][1] + p.x * m[0][0] + m[0][3], y: p.x * m[1][0] + p.y * m[1][1] + m[1][3] }
}

/// `RTSMiniMap::Ping`: the cell under a map point (its centre through the map-to-cell transformation, truncated to
/// bytes) flagged as a fresh battle (8). (The original also queued a newly flagged cell in a list nothing read; the
/// list is gone.)
pub fn ping(m: &mut EeRtsMiniMapFields, point: Ge2DPoint) {
    let center = Ge2DPoint { x: point.x + 0.5, y: point.y + 0.5 };
    let cell = apply(&m.mMapToCell, center);
    // (unsigned char)float: the conversion through int the C++ compiles to
    let x = cell.x as i32 as u8;
    let y = cell.y as i32 as u8;
    let at = m.mBattleFlags.wrapping_offset((y as i32 * m.mBattleFlagsWidth + x as i32) as isize);
    // SAFETY: a cell inside the live battle-flag grid
    unsafe { *at = 8 };
}

#[cfg(not(test))]
pub(crate) mod ffi {
    use super::*;
    use ee_render::ge::cppobj::{self, CppScreen};
    use ee_render::ge::texobj_tex::{ee_ge_tex_dereference, ee_ge_tex_set_stage, EeGeTexStageField, EeGeTexture};

    struct Ge;
    impl Ge {
        fn stage(texture: usize, which: EeGeTexStageField, mode: u32) {
            // SAFETY: a live texture over its Rust texture
            unsafe { ee_ge_tex_set_stage(cppobj::counted::<EeGeTexture>(texture), which, mode) }
        }
    }
    impl MiniMapGe for Ge {
        fn screen_create_surface(
            &mut self,
            screen: usize,
            description: &mut ee_render::ge::texobj::EeGeSurfaceDescription,
            slot: &mut *mut c_void,
        ) -> i32 {
            // SAFETY: a live C++ GEScreen (cppobj.rs CppScreen) and a surface description
            unsafe {
                let dx7 = (*(screen as *const CppScreen)).dx7;
                ee_render::dx7::scrobj::ee_dx7sc_create_surface(
                    dx7.cast(),
                    core::ptr::from_mut(description).cast(),
                    slot,
                ) as i32
            }
        }
        fn make_texture(&mut self, screen: usize, surface: usize) -> usize {
            use ee_render::ge::texobj::{ee_ge_texman_make, EeGeTextureManager};
            // SAFETY: a live screen's texture manager (a C++ object that is its Rust manager alone)
            unsafe {
                let manager = (*(screen as *const CppScreen)).texture_manager as usize;
                ee_ge_texman_make(cppobj::plain::<EeGeTextureManager>(manager), surface as *mut c_void) as usize
            }
        }
        fn texture_reference(&mut self, texture: usize) {
            // SAFETY: a live texture
            unsafe { cppobj::reference(texture) }
        }
        fn texture_dereference(&mut self, texture: usize) {
            // SAFETY: a live texture over its Rust texture
            unsafe { ee_ge_tex_dereference(cppobj::counted::<EeGeTexture>(texture)) }
        }
        fn texture_min_filter(&mut self, texture: usize, mode: u32) {
            Self::stage(texture, EeGeTexStageField::MinFilterMode, mode)
        }
        fn texture_mag_filter(&mut self, texture: usize, mode: u32) {
            Self::stage(texture, EeGeTexStageField::MagFilterMode, mode)
        }
        fn texture_mip_filter(&mut self, texture: usize, mode: u32) {
            Self::stage(texture, EeGeTexStageField::MipFilterMode, mode)
        }
        fn texture_addressing(&mut self, texture: usize, mode: u32) {
            Self::stage(texture, EeGeTexStageField::TextureAddressingMode, mode)
        }
        fn surf_clear_black(&mut self, surface: usize) {
            use ee_render::dx7::surfobj::{ee_dx7sf_clear, EeDx7Surface};
            // GEColor(0, 0, 0): red, green, blue
            let black = [0.0f32; 3];
            // SAFETY: a live surface over its Rust surface
            unsafe {
                ee_dx7sf_clear(cppobj::counted::<EeDx7Surface>(surface), core::ptr::null(), black.as_ptr(), 1.0);
            }
        }
        fn surf_dereference(&mut self, surface: usize) {
            ee_base::shim::ShimFfi.surf_dereference(surface)
        }
        fn verify(&mut self, ok: bool, line: u32, expression: &'static [u8]) {
            if !ok {
                ee_base::error::verify_bytes(b"C:\\EEX\\RTS Engine\\Map\\RTSMiniMap.cpp", line, expression);
            }
        }
        fn section_new(&mut self) -> *mut c_void {
            ee_base::ts::ee_ts_section_new().cast()
        }
        fn section_free(&mut self, section: *mut c_void) {
            // SAFETY: a section the constructor made
            unsafe { ee_base::ts::ee_ts_section_free(section.cast()) }
        }
    }

    /// `RTSMiniMap::RTSMiniMap`.
    ///
    /// # Safety
    /// `map` is the C++ object's record under construction, `screen` a live screen.
    pub unsafe fn ee_rts_minimap_construct(map: *mut EeRtsMiniMapFields, player: *mut c_void, screen: *mut c_void) {
        construct(&mut Ge, unsafe { &mut *map }, player as usize, screen as usize)
    }

    /// `RTSMiniMap::~RTSMiniMap`.
    ///
    /// # Safety
    /// `map` is the C++ object's record being destroyed.
    pub unsafe fn ee_rts_minimap_destruct(map: *mut EeRtsMiniMapFields) {
        destruct(&mut Ge, unsafe { &mut *map })
    }

    /// `RTSMiniMap::Ping`.
    ///
    /// # Safety
    /// `map` is the live object's record.
    pub unsafe fn ee_rts_minimap_ping(map: *mut EeRtsMiniMapFields, point: *const Ge2DPoint) {
        let (m, pt) = unsafe { (&mut *map, *point) };
        ping(m, pt)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn identity() -> GeTransformation {
        let mut m = [[0.0f32; 4]; 4];
        for (i, row) in m.iter_mut().enumerate() {
            row[i] = 1.0;
        }
        GeTransformation { m }
    }

    fn record() -> EeRtsMiniMapFields {
        let p = Ge2DPoint { x: 0.0, y: 0.0 };
        EeRtsMiniMapFields {
            mCorner0: p,
            mCorner1: p,
            mCorner2: p,
            mCorner3: p,
            mMapToPixel: identity(),
            mPixelToMap: identity(),
            mMapToCell: identity(),
            mCellToMap: identity(),
            mViewingPlayer: core::ptr::null_mut(),
            mTerrainTexture: core::ptr::null_mut(),
            mWorldTexture: core::ptr::null_mut(),
            mUnitSurface: core::ptr::null_mut(),
            mBattleFlags: core::ptr::null_mut(),
            mTerrainCriticalSection: core::ptr::null_mut(),
            mUnitCriticalSection: core::ptr::null_mut(),
            mPixels: core::ptr::null_mut(),
            mPixelsPerRow: 0,
            mBattleFlagsWidth: 0,
            mBattleFlagsHeight: 0,
            mRust: core::ptr::null_mut(),
            mU1215C: p,
            mU12164: p,
            mU1216C: p,
            mL12174: core::ptr::null_mut(),
            mL12178: 0,
            mL1217C: 0,
            mL12180: 0,
            mB12184: false,
            mB12185: false,
        }
    }

    #[derive(Default)]
    struct Fake {
        calls: Vec<String>,
        lines: Vec<(bool, u32)>,
        textures: Vec<usize>,
    }
    impl MiniMapGe for Fake {
        fn screen_create_surface(
            &mut self,
            _: usize,
            _: &mut ee_render::ge::texobj::EeGeSurfaceDescription,
            slot: &mut *mut c_void,
        ) -> i32 {
            self.calls.push("create".into());
            *slot = 0x70 as *mut c_void;
            0
        }
        fn make_texture(&mut self, _: usize, surface: usize) -> usize {
            self.calls.push(format!("make({surface:#x})"));
            self.textures.remove(0)
        }
        fn texture_reference(&mut self, t: usize) {
            self.calls.push(format!("ref({t:#x})"));
        }
        fn texture_dereference(&mut self, t: usize) {
            self.calls.push(format!("deref({t:#x})"));
        }
        fn texture_min_filter(&mut self, t: usize, mode: u32) {
            self.calls.push(format!("min({t:#x}, {mode})"));
        }
        fn texture_mag_filter(&mut self, t: usize, mode: u32) {
            self.calls.push(format!("mag({t:#x}, {mode})"));
        }
        fn texture_mip_filter(&mut self, _: usize, _: u32) {}
        fn texture_addressing(&mut self, _: usize, _: u32) {}
        fn surf_clear_black(&mut self, s: usize) {
            self.calls.push(format!("clear({s:#x})"));
        }
        fn surf_dereference(&mut self, s: usize) {
            self.calls.push(format!("sderef({s:#x})"));
        }
        fn verify(&mut self, ok: bool, line: u32, _: &'static [u8]) {
            self.lines.push((ok, line));
        }
        fn section_new(&mut self) -> *mut c_void {
            0x99 as *mut c_void
        }
        fn section_free(&mut self, s: *mut c_void) {
            self.calls.push(format!("free({:#x})", s as usize));
        }
    }

    #[test]
    fn construction_makes_three_surfaces_two_textures_and_the_grid_and_destruction_frees_them() {
        let mut r = record();
        let mut g = Fake { textures: vec![0x50, 0x51], ..Fake::default() };
        construct(&mut g, &mut r, 2, 3);
        assert_eq!(g.lines.iter().map(|l| l.1).collect::<Vec<_>>(), [61, 65, 91, 98, 124, 131, 132, 138]);
        assert!(g.lines.iter().all(|l| l.0));
        assert_eq!(g.calls.iter().filter(|c| *c == "create").count(), 3);
        assert_eq!(g.calls.iter().filter(|c| c.starts_with("clear")).count(), 2);
        assert!(g.calls.contains(&"min(0x50, 1)".into()) && g.calls.contains(&"min(0x51, 0)".into()));
        assert_eq!((r.mBattleFlagsWidth, r.mBattleFlagsHeight), (0x40, 0x40));
        assert_eq!((r.mTerrainTexture as usize, r.mWorldTexture as usize), (0x50, 0x51));
        assert_eq!((r.mViewingPlayer as usize, r.mUnitSurface as usize), (2, 0x70));
        // SAFETY: the grid the constructor made
        assert!(unsafe { core::slice::from_raw_parts(r.mBattleFlags, FLAGS_BYTES) }.iter().all(|&b| b == 0));
        g.calls.clear();
        destruct(&mut g, &mut r);
        assert_eq!(g.calls, ["free(0x99)", "free(0x99)", "deref(0x50)", "deref(0x51)", "sderef(0x70)"]);
        assert!(r.mBattleFlags.is_null());
    }

    #[test]
    fn ping_flags_the_cell_under_the_point() {
        let mut r = record();
        let mut flags = vec![0u8; FLAGS_BYTES];
        r.mBattleFlags = flags.as_mut_ptr();
        r.mBattleFlagsWidth = 0x40;
        // the cell transformation halves the map coordinates
        r.mMapToCell.m[0][0] = 0.5;
        r.mMapToCell.m[1][1] = 0.5;
        ping(&mut r, Ge2DPoint { x: 6.0, y: 9.0 });
        // (6.5 / 2, 9.5 / 2) -> (3, 4)
        assert_eq!(flags[4 * 0x40 + 3], 8);
        assert_eq!(flags.iter().filter(|&&b| b != 0).count(), 1);
    }
}
