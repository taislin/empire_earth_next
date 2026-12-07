//! The game's plain global pointers and scalars, stored by Rust (were EEGlobals.cpp's definitions; the C++ headers
//! keep declaring them `extern`, so every C++ user reads the same symbol as before): the subsystem, manager, font
//! pointers, the TEST ONLY hooks, the campaigns' network checksums, the install checksum, the
//! space units' heights, the collision period and its unit (were EEPhysicsModel.cpp's), gFreeCamera, sIconsLoaded, gEmptyString, gLocalPlayerOut (was EEMessage.cpp's), the default player colours (EEServer.cpp's) and the render flags, the grid phase and the letterbox zoom (were EERenderObject.cpp's),
//! and the game's UI table (gEEGameUI: ee/EEGameUI.h; its members are function
//! pointers, so the storage is the C++ struct's on every platform; the UI's units fill it at static initialization). Each is exported under the C++ symbol: MSVC's
//! mangled name on Windows (from the link map), the plain name elsewhere (Itanium does not mangle a global's name).
//! Rust reads and writes them through `get!`, `have!` and `set!` where a host case only did that, and passes a
//! few pointers on to a Rust export (gDataPath, gGraphics, gPhysics, gDataPreLoading: reads on the thread that
//! owns the object). Types: a pointer is `*mut c_void` (the C++'s typed
//! pointer has the same size and alignment), `long` is `c_long` (32 bits on Windows, 64 on LP64), `bool` is `bool`.
#![allow(non_upper_case_globals)]

use core::ffi::{c_char, c_void};
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, Ordering::Relaxed};

type RawPtr = *mut c_void;
type PtrSlot = AtomicPtr<c_void>;
type EmptyBuf = [c_char; 4];

/// Atomic `f32` backed by `AtomicU32` bit-patterns.
pub struct AtomicF32(AtomicU32);

impl AtomicF32 {
    pub const fn new(v: f32) -> Self {
        Self(AtomicU32::new(v.to_bits()))
    }
    pub fn load(&self) -> f32 {
        f32::from_bits(self.0.load(Relaxed))
    }
    pub fn store(&self, v: f32) {
        self.0.store(v.to_bits(), Relaxed);
    }
}

pub trait GlobalLoad {
    type Value;
    fn load(&self) -> Self::Value;
}

pub trait GlobalStore: GlobalLoad {
    fn store(&self, v: Self::Value);
}

impl GlobalLoad for PtrSlot {
    type Value = RawPtr;
    fn load(&self) -> RawPtr {
        self.load(Relaxed)
    }
}
impl GlobalStore for PtrSlot {
    fn store(&self, v: RawPtr) {
        self.store(v, Relaxed);
    }
}

impl GlobalLoad for AtomicI32 {
    type Value = i32;
    fn load(&self) -> i32 {
        self.load(Relaxed)
    }
}
impl GlobalStore for AtomicI32 {
    fn store(&self, v: i32) {
        self.store(v, Relaxed);
    }
}

impl GlobalLoad for AtomicU32 {
    type Value = u32;
    fn load(&self) -> u32 {
        self.load(Relaxed)
    }
}
impl GlobalStore for AtomicU32 {
    fn store(&self, v: u32) {
        self.store(v, Relaxed);
    }
}

impl GlobalLoad for AtomicBool {
    type Value = bool;
    fn load(&self) -> bool {
        self.load(Relaxed)
    }
}
impl GlobalStore for AtomicBool {
    fn store(&self, v: bool) {
        self.store(v, Relaxed);
    }
}

impl GlobalLoad for AtomicF32 {
    type Value = f32;
    fn load(&self) -> f32 {
        AtomicF32::load(self)
    }
}
impl GlobalStore for AtomicF32 {
    fn store(&self, v: f32) {
        AtomicF32::store(self, v);
    }
}

impl GlobalLoad for EmptyBuf {
    type Value = EmptyBuf;
    fn load(&self) -> EmptyBuf {
        *self
    }
}

impl GlobalLoad for [i32; 16] {
    type Value = [i32; 16];
    fn load(&self) -> [i32; 16] {
        *self
    }
}

macro_rules! atomic_val {
    (i32, $init:expr) => {
        AtomicI32::new($init)
    };
    (u32, $init:expr) => {
        AtomicU32::new($init)
    };
    (bool, $init:expr) => {
        AtomicBool::new($init)
    };
    (f32, $init:expr) => {
        AtomicF32::new($init)
    };
}

macro_rules! atomic_ty {
    (i32) => {
        AtomicI32
    };
    (u32) => {
        AtomicU32
    };
    (bool) => {
        AtomicBool
    };
    (f32) => {
        AtomicF32
    };
}

/// Atomic global storage for subsystem pointers and scalars.
macro_rules! ee_globals {
    (
        $(ptr $name:ident = $msvc:literal;)*
        $(val $vname:ident: $ty:ident = $init:expr => $vmsvc:literal;)*
        $(ro $rname:ident: $rty:ty = $rinit:expr => $rmsvc:literal;)*
    ) => {
        $(
            pub static $name: PtrSlot = AtomicPtr::new(core::ptr::null_mut());
        )*
        $(
            pub static $vname: atomic_ty!($ty) = atomic_val!($ty, $init);
        )*
        $(
            pub static $rname: $rty = $rinit;
        )*
        /// The globals' names and their Windows symbols, for the tests.
        #[cfg(test)]
        pub(crate) const NAMES: &[(&str, &str)] = &[
            $((stringify!($name), $msvc),)*
            $((stringify!($vname), $vmsvc),)*
            $((stringify!($rname), $rmsvc),)*
        ];
    };
}

ee_globals! {
    ptr gTextureManager = "?gTextureManager@@3PEAVGETextureManager@@EA";
    ptr gModelManager = "?gModelManager@@3PEAVGEModelManager@@EA";
    ptr gFontArial8 = "?gFontArial8@@3PEAVGEFont@@EA";
    ptr gFontArial9 = "?gFontArial9@@3PEAVGEFont@@EA";
    ptr gU531930 = "?gU531930@@3PEAVGEFont@@EA";
    ptr gU531934 = "?gU531934@@3PEAVGEFont@@EA";
    ptr gU531938 = "?gU531938@@3PEAVGEFont@@EA";
    ptr gFontArial16 = "?gFontArial16@@3PEAVGEFont@@EA";
    ptr gFontArial18 = "?gFontArial18@@3PEAVGEFont@@EA";
    ptr gFontArial20 = "?gFontArial20@@3PEAVGEFont@@EA";
    ptr gFontArial24 = "?gFontArial24@@3PEAVGEFont@@EA";
    ptr gFontArial36 = "?gFontArial36@@3PEAVGEFont@@EA";
    ptr gFontArial48 = "?gFontArial48@@3PEAVGEFont@@EA";
    ptr gFontArial72 = "?gFontArial72@@3PEAVGEFont@@EA";
    ptr gFontArialBold8 = "?gFontArialBold8@@3PEAVGEFont@@EA";
    ptr gFontArialBold9 = "?gFontArialBold9@@3PEAVGEFont@@EA";
    ptr gFontArialBold10 = "?gFontArialBold10@@3PEAVGEFont@@EA";
    ptr gFontArialBold12 = "?gFontArialBold12@@3PEAVGEFont@@EA";
    ptr gFontArialBold14 = "?gFontArialBold14@@3PEAVGEFont@@EA";
    ptr gFontArialBold16 = "?gFontArialBold16@@3PEAVGEFont@@EA";
    ptr gFontTimesNewRoman9 = "?gFontTimesNewRoman9@@3PEAVGEFont@@EA";
    ptr gFontTimesNewRoman10 = "?gFontTimesNewRoman10@@3PEAVGEFont@@EA";
    ptr gFontTimesNewRoman12 = "?gFontTimesNewRoman12@@3PEAVGEFont@@EA";
    ptr gFontTimesNewRoman14 = "?gFontTimesNewRoman14@@3PEAVGEFont@@EA";
    ptr gFontCourier8 = "?gFontCourier8@@3PEAVGEFont@@EA";
    ptr gFontCourier10 = "?gFontCourier10@@3PEAVGEFont@@EA";
    ptr gFontCourier12 = "?gFontCourier12@@3PEAVGEFont@@EA";
    ptr gFontCourier14 = "?gFontCourier14@@3PEAVGEFont@@EA";
    ptr gFontTahoma8 = "?gFontTahoma8@@3PEAVGEFont@@EA";
    ptr gU531994 = "?gU531994@@3PEAVGEFont@@EA";
    ptr gFontTahoma10 = "?gFontTahoma10@@3PEAVGEFont@@EA";
    ptr gFontTahoma12 = "?gFontTahoma12@@3PEAVGEFont@@EA";
    ptr gFontTahoma14 = "?gFontTahoma14@@3PEAVGEFont@@EA";
    ptr gFontTahoma16 = "?gFontTahoma16@@3PEAVGEFont@@EA";
    ptr gFontTahoma18 = "?gFontTahoma18@@3PEAVGEFont@@EA";
    ptr gFontTahoma20 = "?gFontTahoma20@@3PEAVGEFont@@EA";
    ptr gFontTahoma24 = "?gFontTahoma24@@3PEAVGEFont@@EA";
    ptr gFontTahoma36 = "?gFontTahoma36@@3PEAVGEFont@@EA";
    ptr gFontTahoma48 = "?gFontTahoma48@@3PEAVGEFont@@EA";
    ptr gFontTahoma72 = "?gFontTahoma72@@3PEAVGEFont@@EA";
    ptr gSeplScreenFont = "?gSeplScreenFont@@3PEAVGEFont@@EA";
    ptr gConductor = "?gConductor@@3PEAVSEMixer@@EA";
    ptr gSoundManager = "?gSoundManager@@3PEAVSESoundManager@@EA";
    ptr gCommunications = "?gCommunications@@3PEAVNESynchronousCommunications@@EA";
    ptr gWonNet = "?gWonNet@@3PEAUEeWonNet@@EA";
    ptr gArtificialIntelligence = "?gArtificialIntelligence@@3PEAVEEArtificialIntelligence@@EA";
    ptr gCheatCodes = "?gCheatCodes@@3PEAVEECheatCodes@@EA";
    ptr gUIManager = "?gUIManager@@3PEAVUIManager@@EA";
    ptr gMouse = "?gMouse@@3PEAVEEMouse@@EA";
    ptr gMiniMap = "?gMiniMap@@3PEAVEEMiniMap@@EA";
    ptr gUserInterface = "?gUserInterface@@3PEAVEEUserInterface@@EA";
    ptr gMusicManager = "?gMusicManager@@3PEAVEEMusicManager@@EA";
    ptr gMousePointer = "?gMousePointer@@3PEAVRTSMousePointer@@EA";
    ptr gGraphics = "?gGraphics@@3PEAVEEGraphics@@EA";
    ptr gDataPreLoading = "?gDataPreLoading@@3PEAVEEDataPreLoading@@EA";
    ptr gPhysics = "?gPhysics@@3PEAVEEPhysics@@EA";
    ptr gDataPath = "?gDataPath@@3PEAVFSPath@@EA";
    ptr gCivilizationDataPath = "?gCivilizationDataPath@@3PEAVFSPath@@EA";
    ptr gRasterizer = "?gRasterizer@@3PEAVGERasterizer@@EA";
    ptr gInstance = "?gInstance@@3PEAUHINSTANCE__@@EA";
    ptr gGameWindow = "?gGameWindow@@3PEAVGEWindow@@EA";
    ptr gResource = "?gResource@@3PEAVUResourceFile@@EA";
    ptr gPhysicsSteppingUnit = "?gPhysicsSteppingUnit@@3PEAVEEComplexUnit@@EA";
    ptr gEETestFixtureConfigure = "?gEETestFixtureConfigure@@3P6AXXZEA";
    ptr gPhysicsAfterTickHook = "?gPhysicsAfterTickHook@@3P6AXXZEA";
    ptr gEEMessageExecutedTestHook = "?gEEMessageExecutedTestHook@@3P6AXPEAVNEMessage@@H@ZEA";
    ptr gEERenderCaptureFill = "?gEERenderCaptureFill@@3P6AXAEBUEERenderFrameInfo@@IM@ZEA";
    val gAOCRomanChecksum: i32 = 1 => "?gAOCRomanChecksum@@3JA";
    val gAOCPacificChecksum: i32 = 1 => "?gAOCPacificChecksum@@3JA";
    val gAOCAsianChecksum: i32 = 1 => "?gAOCAsianChecksum@@3JA";
    val gEEDemoChecksum: i32 = 1 => "?gEEDemoChecksum@@3JA";
    val gEELearningChecksum: i32 = 1 => "?gEELearningChecksum@@3JA";
    val gBinaryChecksum: u32 = 0 => "?gBinaryChecksum@@3IA";
    val gSpaceTurretHeight: f32 = 0.7 => "?gSpaceTurretHeight@@3MA";
    val gSpaceStationHeight: f32 = 1.5 => "?gSpaceStationHeight@@3MA";
    val gCollisionDetectionUnit: u32 = 2000 => "?gCollisionDetectionUnit@@3KA";
    val gCollisionPeriod: u32 = 1 => "?gCollisionPeriod@@3KA";
    val gFreeCamera: bool = false => "?gFreeCamera@@3_NA";
    val gGhostUnitsChanged: bool = false => "?gGhostUnitsChanged@@3_NA";
    val sIconsLoaded: bool = false => "?sIconsLoaded@@3_NA";
    // port: the farthest zoom (1.0 in the original; the camera's distance grows linearly past it, its pitch stays at
    // the farthest), from config.yaml's camera: maximum_zoom_out (EEPreferences; was EECameraControl.cpp's)
    val gCameraMaxZoom: f32 = 2.0 => "?gCameraMaxZoom@@3MA";
    // UI globals (mangled names match C++ declarations)
    val gLocalPlayerOut: bool = false => "?gLocalPlayerOut@@3_NA";
    // TEST ONLY: EE-SIM shows the scenario dialogs (the fixture sets it; was EEScenarioManager.cpp's)
    val gScenarioSimDialogs: bool = false => "?gScenarioSimDialogs@@3_NA";
    val gB529065: bool = false => "?gB529065@@3_NA";
    val gB529066: bool = false => "?gB529066@@3_NA";
    val gB529068: bool = false => "?gB529068@@3_NA";
    val gCameraFollowing: bool = false => "?gCameraFollowing@@3_NA";
    // the trigger tab's storing flag (.data = 1; was EEUIFScenarioEditor.cpp's: EE_SCREENS_SETS_OP_STORING)
    val gB4C3220: bool = true => "?gB4C3220@@3_NA";
    // the sight's switch (was EEComplexUnit.cpp's; .data = 1), the herds' unread value (EEHerd.cpp's) and the
    // computer players' deferred restore (EEComputerPlayer.cpp's)
    val gSightUpdatesEnabled: bool = true => "?gSightUpdatesEnabled@@3_NA";
    val gHerdUnreadValue: i32 = 0 => "?gHerdUnreadValue@@3JA";
    val gDeferComputerPlayerRestore: bool = false => "?gDeferComputerPlayerRestore@@3_NA";
    val gU4E9330: f32 = 0.0 => "?gU4E9330@@3MA";
    // the collision spheres' debug mode (was EEROUnits.cpp's; read-only: the render passes, EEMessage)
    val gCollisionSphereMode: i32 = 0 => "?gCollisionSphereMode@@3JA";
    val gF4BE374: f32 = 1.0 => "?gF4BE374@@3MA";
    // the default and first cliff terrains (were EETerrainTable.cpp's; the terrain table's load sets them)
    val gDefaultTerrain: i32 = 0 => "?gDefaultTerrain@@3JA";
    val gFirstCliffTerrain: i32 = 0 => "?gFirstCliffTerrain@@3JA";
    ro gEmptyString: [c_char; 4] = [0; 4] => "?gEmptyString@@3PADA";
    ro gDefaultPlayerColors: [i32; 16] = [0, 1, 4, 9, 2, 15, 5, 6, 8, 9, 10, 11, 12, 13, 14, 15]
        => "?gDefaultPlayerColors@@3PAJA";
}

/// `gGraphics->PostResume()` (rts graphics.rs; its FFI is absent from a test binary).
pub(crate) fn graphics_post_resume() {
    // SAFETY: the game's graphics thread object
    #[cfg(not(test))]
    unsafe {
        crate::rts::graphics::ee_rts_graphics_post_resume(get!(gGraphics))
    };
}

/// `gGraphics->PostPause()`.
pub(crate) fn graphics_post_pause() {
    // SAFETY: the game's graphics thread object
    #[cfg(not(test))]
    unsafe {
        crate::rts::graphics::ee_rts_graphics_post_pause(get!(gGraphics))
    };
}

/// A global's value, read atomically.
macro_rules! get {
    ($g:ident) => {
        $crate::gamecpp::globals::GlobalLoad::load(&$crate::gamecpp::globals::$g)
    };
}
pub(crate) use get;

/// `gX != NULL`: whether a pointer global is set.
macro_rules! have {
    ($g:ident) => {
        !$crate::gamecpp::globals::get!($g).is_null()
    };
}
pub(crate) use have;

/// `gX = value`.
macro_rules! set {
    ($g:ident, $value:expr) => {
        $crate::gamecpp::globals::GlobalStore::store(&$crate::gamecpp::globals::$g, $value)
    };
}
pub(crate) use set;

/// Atomically swap a pointer global with `value`, returning the previous pointer.
#[allow(unused_macros)]
macro_rules! swap {
    ($g:ident, $value:expr) => {
        $crate::gamecpp::globals::$g.swap($value, core::sync::atomic::Ordering::Relaxed)
    };
}
#[allow(unused_imports)]
pub(crate) use swap;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_macros_read_and_write_the_storage() {
        assert!(!have!(gFontTahoma72));
        assert!(!get!(gFreeCamera));
        set!(gU531930, 8 as *mut c_void);
        assert!(have!(gU531930));
        set!(gU531930, core::ptr::null_mut());
        assert!(!have!(gU531930));
    }

    #[test]
    fn initial_values() {
        // the original's .data values (EELoadNetworkSettings' defaults, the space heights); the rest zero
        assert_eq!(get!(gAOCRomanChecksum), 1);
        assert_eq!(get!(gEELearningChecksum), 1);
        assert_eq!(get!(gBinaryChecksum), 0);
        assert_eq!(get!(gSpaceTurretHeight), 0.7f32);
        assert_eq!(get!(gSpaceStationHeight), 1.5f32);
        assert!(!get!(gFreeCamera));
        assert_eq!(get!(gEmptyString), [0; 4]);
        assert_eq!(get!(gF4BE374), 1.0f32);
        let colors = get!(gDefaultPlayerColors);
        assert_eq!(colors[..6], [0, 1, 4, 9, 2, 15]);
        assert!(!get!(gCameraFollowing) && !get!(gLocalPlayerOut));
        assert!(get!(gB4C3220));
        assert!(get!(gPhysics).is_null());
        assert!(get!(gFontTahoma72).is_null());
    }

    #[test]
    fn symbols_are_msvc_names() {
        assert_eq!(NAMES.len(), 98);
        for (name, msvc) in NAMES {
            assert!(msvc.starts_with(&format!("?{name}@@3")), "{name}: {msvc}");
        }
        let mut names: Vec<_> = NAMES.iter().map(|n| n.0).collect();
        names.sort_unstable();
        names.dedup();
        assert_eq!(names.len(), NAMES.len());
    }
}
