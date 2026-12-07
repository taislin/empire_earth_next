//! The game's own bodies in Rust over the C++ objects (game core lane, round 7): each C++ call or member a body makes
//! is one host operation ([`EeGameCpp`]), answered by a one-statement case of `ee_gamecpp` / `ee_gamecpp_f`
//! (`src/Empire Earth/Empire Earth/Empire Earth.cpp`; EEGameOps.cpp until game core round 25, whose cases
//! went to Rust: gameops_direct.rs). The pattern of the EE-SIM driver's hosts (`sim_driver::sim_ops`):
//! `p` the object, `a` the integer (and pointer) arguments, `f` the float arguments; a pointer is answered as an
//! integer, a float by `ee_gamecpp_f`.
//!
//! Plain members are read and written in place through the C++ classes' Rust records (`EeUnitsUnitFields`,
//! `EeCalamityFields`, ...: one case answers the base's address). The GE value types cross as their Rust mirrors
//! (`Ge3DPoint`, `GeTransformation`: the C++ casts the pointer back), and their algorithms are ee_base's, the ones the
//! C++ inlines forward to.
//!
//! Every C++ call that writes a capture record is made from Rust in the order the C++ made it.

// the C++'s own casts (`long` and `unsigned long` are 32-bit here, 64-bit on LP64), literals, products and
// loops, kept as written
#![allow(
    clippy::unnecessary_cast,
    clippy::excessive_precision,
    clippy::approx_constant,
    clippy::neg_multiply,
    clippy::assign_op_pattern,
    clippy::needless_range_loop,
    clippy::too_many_arguments
)]

pub mod calamity;
pub mod calamity_capture;
pub mod calamity_objects;
pub mod editor_actions_host;
pub mod game_actions_cpp_host;
pub(crate) mod gameops_direct;
mod gfxops_direct;
pub mod graphics;
pub mod message;
pub mod startup;
pub mod state;
pub mod unit_ai_host;
pub mod unit_class_host;
pub mod unit_complex_host;
pub mod world;

// ---- round 9, lane A: the render objects (EERenderObject.cpp, the Graphics Thread's units)
pub mod picker;
pub mod render_object;
//
//

// ---- round 9, lane B: the effects' host and the map (EEEffectHost.cpp, Map)
pub mod calamity_hosts;
pub mod effect_host;
pub mod map;
pub mod minimap;
pub mod pm_host;
pub mod tile;
//
//

// ---- round 9, lane C: the persistent helpers (Persistent)
pub mod persist_parts;
pub mod persist_save;
pub mod persist_world;
pub mod persistent;
pub mod player_alloc;
pub mod player_hosts;
pub mod records;
//
//

// ---- round 9, lane D: the session, the civilization builder and the tech tree (Communications, Civ Builder, Tech Tree)
pub mod server;
pub mod sim_calls;
//
//

// ---- round 9, lane E: the entry points, the start screen, the fixture's host (Empire Earth)
pub mod entry;
pub(crate) mod unit_objs;
//
//

// ---- round 10, lane A: the Graphics Thread (EEGraphics.cpp's RenderTo, EEROUnits.cpp and the other draw units)
pub mod render_to;
pub mod ro_units;
pub mod ro_views;
//

// ---- round 10, lane B: the Database, the Tech Tree's loads and copies, Persistent
pub mod db_media;
pub mod db_text;
pub mod tech_capture;
//
//

// ---- round 10, lane C: Communications, the Civilization Builder's area effects and captures, Calamities, Map
pub mod mrecord;
pub mod msg_capture;
//
//

// ---- round 10, lane D: the Empire Earth directory's managers and utilities
pub mod camera_host;
pub mod cheats;
pub(crate) mod rmap_host;
/// cbindgen:ignore
#[cfg(not(test))]
pub(crate) mod scenario_host;
#[cfg(not(test))]
pub(crate) mod scenario_world;
pub mod utilities;
pub mod weather;
//
//

// ---- round 10, lane E: the entry, the start screen, the test drivers
/// cbindgen:ignore
pub mod saved_games;
/// cbindgen:ignore
pub mod start_screen;
/// cbindgen:ignore
pub mod world_stats;
//
//

// ---- round 11, lane A: the Graphics Thread and the Map
pub mod fx_world;
pub mod map_more;
pub mod ro_lists;
pub mod ro_misc;
pub mod ro_raster;
pub mod unit_gfx;
pub mod unit_map;
pub mod unit_media;
//
//

// ---- round 11, lane B: the Empire Earth directory's managers, the camera, the app captures
pub mod ambient_io;
pub(crate) mod app_direct;
#[cfg(not(test))]
pub(crate) mod app_direct_ops;
pub mod camera_io;
pub mod music_io;
pub mod options;
pub mod preferences;
pub mod stats_capture;
pub mod stats_history;
//
//

// ---- round 11, lane C: Communications, Calamities, Database, Tech Tree, Persistent
pub mod calamity_io;
pub mod msg_host;
pub mod msg_objs;
pub mod net;
pub mod persist_text;
pub mod session_objs;
// ---- game core round 24: the messages' strings and chat lines (were EEMessage.cpp's cases)
pub mod msg_direct;
pub mod server_direct;
pub mod wstr;
//
//

// ---- round 11, lane E: the test drivers, the entry, the world
//
//

// ---- round 12, fork A: the Graphics Thread and the Map (EECore11OpA)
#[cfg(test)]
mod cpp_consts_tests;
//
//

// ---- round 12, fork B: Player, Physics Thread, Data Pre-Loading, Campaign, Random Map (EECore11OpE)
//
//

// ---- round 12, fork C: Communications, Calamities, Database, Tech Tree, Persistent (EECore11OpC)
//
//

// ---- round 12, fork D: the Empire Earth directory (EECore11OpB)
//
/// cbindgen:ignore
pub mod globals;
pub mod posix_main;
pub mod teams;
/// cbindgen:ignore
pub mod window_pump;
//

// ---- round 13, fork A: the Empire Earth directory's start-up, globals and managers (EEStartupOp)
//
pub mod global_objects;
//

// ---- round 13, fork B: the world, the game state, Physics Thread, Player, Random Map, Campaign, Data Pre-Loading (EECore11OpE)
//
//

// ---- round 13, fork C: the test drivers, the actions, the Graphics Thread and the Map (EECore9OpA)
//
pub mod rast;
//

// ---- round 13, fork D: Communications, Persistent, Database, Tech Tree, Calamities, Civilization Builder (EECore11OpC2)
//
//

use ee_base::math::types::{Ge3DPoint, GeTransformation};

/// The host operations. Each names the C++ it runs (see Empire Earth.cpp for the exact call).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeGameCpp {
    // ---- the units (p: an EEUnit*, or an EEComplexUnit* for the Cx ops)
    UnGetComplex = 1,
    CxU0DC,
    // the C++ chains' end markers (EEPlayer.cpp, EEContagionManager.cpp ESVERIFY_AT: no operation reaches them; UnGetComplex
    // the first variant)
    CxEffectHeight,
    // ---- the unit classes (p: an EEUnitClass*)
    // ---- the players (p: an EEPlayer*)
    // ---- the world, the map, the physics
    // ---- the effects (p: an EEGraphicEffect* where one is passed) and the sounds
    // ---- the calamities (p: an EECalamity*, an EECalamityClass* for the Kl ops, the host for the Host ops)
    // ---- the world's bodies (world.rs): EEWorld (p the world), the game state (St: p the EEGameState), the
    // players, the units, the managers and globals they call
    CampaignProgressDelete,
    CampaignProgressNew,
    CampaignRestoreCivilization,
    DumpBlankLines,
    DumpLeakTitle,
    GfxEffectLoad,
    GfxEffectUnload,
    GhostDelete,
    GraphicsInitialiseScene,
    GraphicsReleaseScene,
    HumanGetName,
    HumanSetName,
    LobbyCampaignNameLength,
    LogAfterGone,
    LogSkipRemoved,
    MemFileDelete,
    MemFileNew,
    MemFileRewind,
    MiniMapDelete,
    MusicSetIntensity,
    MusicStart,
    OptionsPlayerDelete,
    OptionsPlayerNew,
    PickerLock,
    PickerUnlock,
    PlAddPendingUnits,
    PlCivSetName,
    PlColorIsPlayerColor,
    PlLoadButtons,
    PlSetPlayerColor,
    PlUnloadClassButtons,
    PlUnloadClassMedia,
    PlUpgradeLoadMedia,
    PlUpgradeUnloadMedia,
    // the player's C++ callees (player_hosts.rs; player/tech round 13)
    PlEffectMedia,
    PlNewPatrolGoal,
    PlHotKeyRemove,
    PlHotKeyAdd,
    PlHerdsPush,
    PlClassName,
    PlDumpCount,
    ReportGameLoaded,
    SightRevealScopeNew,
    SightScopeDelete,
    SoundObjectLoad,
    SoundObjectUnload,
    SoundSetMuted,
    StPlayerIsLocalName,
    StrComputerName,
    StrFree,
    StrNew,
    TechApplySaved,
    UiEditorClearSelection,
    UiEditorForm,
    UiPostPauseInformation,
    UiPostUpdateBackground,
    UnIsFoundation,
    WCampaignNameLength,
    WCopyGameOptions,
    WCreateInfluenceTable,
    WCreateMiniMap,
    WDeleteEnvironment,
    WDeleteInfluence,
    WDeleteScenario,
    WOptionsPlayerColorFix,
    WOptionsPlayerGet,
    WOptionsPlayerSet,
    WSetEffectManager,
    WSetMap,
    // ---- the calamity objects' bodies (calamity_objects.rs): EECalamity, EECalamityManager (Mgr), EECalamityClass,
    // the contagion functors (Fn), the cast tests' host
    // ---- the calamity capture's (calamity_capture.rs, TEST ONLY)
    // ---- the game state's bodies (state.rs; EEGameState.cpp's EEGameStateOp): St the state, Opt an
    // EEGameOptions*, OptPlayer an EEGameOptionsPlayer*
    StChecksumReset,
    StDeleteMap,
    StDeleteScenario,
    StDeleteEffects,
    StDeleteEnvironment,
    StNewMap,
    StNewEmptyMap,
    StNewScenarioManager,
    StNewEffectManager,
    StNewEnvironmentManager,
    OptPlayer,
    OptPlayerAssign,
    OptMapType,
    OptCampaignNameLength,
    OptCopyCampaignName,
    OptCopyScenarioName,
    OptSetMapName,
    OptAssign,
    ResString,
    ResStringVerify,
    StrFormatFileError,
    StrAssignEmpty,
    ArchiveNew,
    ArchiveDelete,
    ArchiveSet,
    DataPathAddArchive,
    DataPathFindFile,
    UiSetLoadingText,
    FileSpecNew,
    FileSpecSetVolumeStartup,
    FileSpecSetStartupData,
    FileSpecSetFileW,
    CampaignNew,
    CampaignDelete,
    CampaignFileName,
    CampaignLoad,
    ValidateSaveGameFile,
    PlSetNameFromSlot,
    PlSetCivilizationPoints,
    RulesSpeedFactor,
    LobbyMapTypeScenDefault,
    // ---- the message bodies (message.rs; Empire Earth.cpp EEGameStateOp: were EEMessage.cpp EEMessageOp)
    NewChatAction,

    // ---- the start-up and shutdown (startup.rs; Empire Earth.cpp's EEStartupOp)
    WindowHide,
    MessageShowError,
    NewUserInterface,
    UStrNew,
    UStrFree,
    NewTextureManager,
    NewModelManager,
    WindowResize,
    RastActivateScreen,
    UStrFromW,
    FontCreate,
    PersistRegister,
    RegisterShutdownPersistents,
    NewFsPath,
    FileSpecSetArchiveName,
    DataArchivePresent,
    FsPathAddArchive,
    FsPathAddDirectory,
    FileSpecSetCivilizationDir,
    DataPathDereference,
    CivPathDereference,
    SetCivPath,
    SetDataPath,
    RectRoundToNearest,
    ViewportSetViewRectangle,
    NewMusicManager,
    NewGraphics,
    NewDataPreLoading,
    ScreenModeCount,
    ScreenCurrentMode,
    DebugVideoModeActive,
    ScreenMode,
    ScreenSetMode,
    WindowClientOrigin,
    WindowHeight,
    RastPrimaryPresent,
    RastPrimaryClear,
    RastSecondaryPresent,
    RastSecondaryClear,
    DebugVideoModeChanged,
    MusicStop,
    SoundStopOneShots,
    CommDeleteDetached,
    WindowRaise,
    IsMouseResume,
    IsKeyboardResume,
    IsMouseSuspend,
    IsKeyboardSuspend,
    ModelsRemoveAll,
    TexturesRemoveAll,
    ScreenReleaseWindow,
    FontDereference,
    DeleteGameWindow,
    DeleteTextureManager,
    DeleteModelManager,
    CommDelete,
    PreloadShutdown,
    PreloadDelete,
    GfxShutdown,
    GfxDelete,
    MusicManagerDelete,
    UserInterfaceDelete,
    MouseRelease,
    ScreenCapture,
    GfxSetSecondarySurface,
    MouseSetWindowBounds,
    MouseLoad,
    TexturesRefreshAll,
    MousePointerPostSurface,
    GeInitialize,
    RasterizerIsPreferred,
    PrefSetRasterizerName,
    Screen32BitDevice,
    Screen32BitTexture,
    GameSizeFromPreferences,
    ScreenDesktopRect,
    PrefFullScreen,
    DisplayLogicalSize,
    CreateGameWindow,
    WindowSetFixedSize,
    WindowTextInputStart,
    ScreenCurrentModeIndex,
    SeInitialize,
    ConductorSetChannelGroups,
    ConductorSetState,
    ConductorSetReverb,
    ConductorSetVolumePref,
    ConductorSetIntensity0,
    StrFormatMusicFolder,
    ConductorSetMusicFolder,
    NewSoundManager,
    SoundMaxChannels,
    SoundSetMaxChannels,
    SoundSetMasterVolumePref,
    SoundSetCategoryPriority,
    SoundSetCategoryPercentage,
    SoundSetLatency,
    SoundManagerDestroy,
    SoundPoolDump,
    DbLoadStartingResources,
    DbLoadUnitBehavior,
    DbLoadGfxEffects,
    DbLoadWorld,
    DbLoadFamily,
    DbLoadTechTree,
    DbLoadColorTable,
    DbLoadAIUnitTargeting,
    DbLoadTerrainType,
    DbLoadWeaponToHit,
    DbLoadCalamity,
    DbLoadUnitSet,
    DbLoadAreaEffect,
    DbLoadUpgrade,
    DbLoadCPBehavior,
    DbLoadGameVariant,
    DbLoadPremadeCivs,
    FileSpecIsDirectory,
    FileSpecCreateDirectory,
    FileSpecSetUserCivilizationsDir,
    GfxEffectsSortMedia,
    TileSetUnitListPool,
    SoundsPoolInit,
    DoppelgangerSetPool,
    DoppelgangerSetComplexPool,
    NewMouse,
    MouseSetPositionXY,
    MouseSetSensitivityPref,
    NewUIManager,
    UiSetLeftHandedPref,
    UiSetBorderColors,
    NewArtificialIntelligence,
    NewCheatCodes,
    DeleteCheatCodes,
    DeleteArtificialIntelligence,
    DeleteUIManager,
    DeleteMouse,
    TileReleaseUnitListPool,
    MusicObjectsClear,
    TerrainTypesUnload,
    WorldTableClear,
    CalamityManagerDestroy,
    DeleteResource,
    NodePoolDumpStats,
    UStrHasSoundExtension,
    SoundLoad,
    SoundPlaySample,
    SoundRegisterOneShot,
    UStrWithExtension,
    // ---- the graphics thread object (graphics.rs)
    UiCurrentFormPresent,
    UiRedrawAll,
    UiLockForCopy,
    WorldReadLock,
    WorldWriteLock,
    WorldReadUnlock,
    UiUnlockForCopy,
    WorldWriteUnlock,
    FileSpecCreate,
    //
    // ---- round 9, lane A (EECore9OpA's cases)
    // the unit picker (picker.rs; EEUnitPicker.cpp's EEPickerOp)
    PkCapacity,
    PkCount,
    PkEntry,
    PkEntryAssignPhysical,
    PkEntryId,
    PkEntryReleaseModel,
    PkEntrySetFrame0,
    PkEntrySetId,
    PkEntrySetLocation,
    PkEntrySetModel,
    PkEntrySetScale,
    PkEntryUnit,
    PkFogAttributes,
    PkLock,
    PkMainCameraInverse,
    PkPixelSize,
    PkTakeView,
    PkUnlock,
    // the render objects (render_object.rs; EERenderObject.cpp)
    RoPlayerId,
    RoViewedUnitId,
    RoSelectedViewedUnitId,
    RoCxFrame,
    GobjLoadMedia,
    GobjUnloadMedia,
    RoAmbientColor,
    RoBitmapDereference,
    RoClassF170,
    RoClassShadowScale,
    RoClassUnitType,
    RoCollisionSphereMode,
    RoComplexIsFoundation,
    RoComplexLocation,
    RoEditorDrawText,
    RoEditorSelectUnits,
    RoFogColor,
    RoGeLineDelete,
    RoGeLineDraw,
    RoGeLineEnd,
    RoGeLineNew,
    RoGeLineOpacity,
    RoGeLineStart,
    RoGhostClass,
    RoGhostLock,
    RoGhostUnlock,
    RoGobjFrameCount,
    RoGobjModel,
    RoGobjShadowTexture,
    RoGobjTexture,
    RoHiddenUnitsMode,
    RoHideAllBackgrounds,
    RoLightAttenuation0,
    RoLightAttenuation1,
    RoLightAttenuation2,
    RoLightColor,
    RoLightDirection,
    RoLightIntensity,
    RoLightStyle,
    RoLoadTexture,
    RoMainGameDrawText,
    RoMeshWaterTile,
    RoNewBitmap,
    RoNodeNext,
    RoNodeUnit,
    RoNodeUnitIsTree,
    RoOrthographic,
    RoSelectionRectangle,
    RoRastAddLight,
    RoRastUpdateLight,
    RoSceneFade,
    RoSelectionIsDrawn,
    RoShowAllBackgrounds,
    RoSpaceStationHeight,
    RoSpaceTurretHeight,
    RoSunDirection,
    RoTextDelete,
    RoTextNew,
    RoTextSetCentred,
    RoTextSetColor,
    RoTextSetLocation,
    RoTextSetText,
    RoTextSetTransparent,
    RoUnitAreaEffectCount,
    RoUnitComplexIsFoundation,
    RoUnitHitPoints,
    RoUnitHitPointsIsOne,
    RoUnitId,
    RoUnitIsObstacle,
    RoUnitIsTree,
    RoUnitLighting,
    RoStatsName,
    RoUnitNextPart,
    RoUnitPhysicalFrame,
    RoUnitPhysicalScale,
    RoUnitTileSize,
    RoUnitTint,
    RoWorldUnit,
    RoZoomLock,
    //
    //
    //
    // ---- round 9, lane B (EECore9OpB's cases)
    FxTileTerrainType,
    FxLandRipple,
    FxWorldPlacedEffect,
    FxTerrainColor,
    FxVertexNormal,
    FxComputeSound,
    FxPlayAnimationSound,
    FxPlayNodeNamed,
    FxSoundStop,
    FxSoundObjectUnload,
    FxSoundObjectLoad,
    FxCxGetClass,
    FxGatePart,
    FxDynComplex,
    FxIsFoundation,
    FxCxTileX,
    FxCxTileY,
    FxUnitTile,
    FxDoppelgangerGet,
    FxHasDoppelganger,
    FxGeffObject,
    FxGeffLinked2,
    FxGeffLinked1TagKind,
    FxQueueGoalCount,
    FxQueueGoalAt,
    FxQueueGoalGetAt,
    FxLocationGoalCast,
    FxLoadGarrisonCast,
    FxAttackUnitCast,
    FxGoalForcedMove,
    FxGoalAutoWaypoint,
    FxGoalLocation,
    FxGoalLoadContainer,
    FxGoalAttackTarget,
    FxCxGetAnimation,
    FxCxIsCloaked,
    FxCxGetPlayer,
    FxUnGetHitPoints,
    FxUnMaxHitPoints,
    FxTileVisibleTo,
    FxTileSeenBy,
    FxPlIsAlly,
    FxGroupUnit,
    FxVisibleBottomLeft,
    FxVisibleDimensions,
    FxTagPoints,
    FxModelTagList,
    FxTagCount,
    FxWeaponPoint,
    FxCreateSurface,
    FxFindTexture,
    FxSurfaceLoadPng,
    FxFileSpecDelete,
    FxSurfaceLock,
    FxSurfaceMemory,
    FxSurfaceBytesPerRow,
    FxSurfaceUnlock,
    FxSurfaceDereference,
    FxCreateVolcanoModel,
    FxModelReference,
    FxMaterialPolygonStart,
    FxMaterialPolygonLength,
    FxMaterialVertexStart,
    FxMaterialVertexLength,
    FxStoreMesh,
    FxModelComputeNormals,
    FxModelComputeBounds,
    FxModelSetPostTransform,
    FxModelPrepare,
    FxModelCenter,
    FxModelSetTexture,
    FxMemoryLength,
    FxMemoryData,
    FxPolygonSetIndices,
    MpDeleteTiles,
    MpNewTiles,
    MpTileVecNew,
    MpTileVecDelete,
    MpFileReadUlong,
    MpDumpTitle,
    MpDumpTileTitle,
    MpDumpNewLine,
    MpTerrainTextureSet,
    MpTerrainTextureSetOf,
    MpTerrainAttach,
    MpTerrainSetTextureSet,
    MpNewTextureSet,
    MpTypeCount,
    MpTypeGet,
    MpTypeColorSet,
    /// `*(GEColor*)a1 = EETerrainColorTable::Get(a0)->mColor`
    MpColorAt,

    MpTileVecClear,
    MpTileVecData,
    MpTileVecSize,
    MpOrthographic,
    MpDenormalizePerspective,
    MpDenormalizeOrthographic,
    MpLineDefine,
    MpLineSolveForZ,
    MpViewHalfWidth,
    MpViewXCenter,
    MpViewYCenter,
    MpViewFrontClip,
    MpViewRearClip,
    MmUnitLock,
    MmUnitUnlock,
    MmUnitMemory,
    MmUnitBytesPerRow,
    MmUnitCopyToWorld,
    MmUnitClear,
    MmTerrainLock,
    MmTerrainUnlock,
    MmTerrainMemory,
    MmTerrainBytesPerRow,
    MmUiUpdate,
    MmPackDark,
    MmPackColor2,
    MmPackShade,
    MmPackPlayerColor,
    MmTileDoppCount,
    MmTileDopp,
    MmTerrainColor,
    TlLoadImage,
    TlImageSetTile,
    TlEraseImage,
    TlDumpImage,
    TlWriteUlong,
    FxGeffParam2,
    //
    //
    //
    // ---- round 9, lane C (EECore9OpC's cases: all Rust's since player/tech round 13, EESaveLoad.cpp gone)
    PwUnitCreate,
    //
    //
    //
    // ---- round 9, lane D (EECore9OpD's cases)
    // the session host's C++ objects (server.rs; Empire Earth.cpp's EEGameStateOp since EEServer.cpp went)
    //
    //
    // the client's bodies (server.rs; EEClient.cpp's EECore9OpD3)
    // the tech tree's host (tech_tree host.rs; EETechTree.cpp's EECore9OpD6, EETechTreeNode.cpp's EECore9OpD7)
    //
    // ---- round 9, lane E (were EECore9OpE's cases; now EEStartupOp's)
    // the entry wiring (entry.rs; Empire Earth.cpp's EEStartupOp, EECommandLine.cpp's EECommandLineOp)
    RunFsInitialize,
    RunNewResource,
    RunUserInterface,
    EntrySpecFirstFile,
    EntrySpecNextFile,
    EntrySpecFileIsNot,
    EntrySpecVecNew,
    EntrySpecVecDelete,
    EntrySpecVecPush,
    EntrySpecVecSort,
    EntrySpecVecSize,
    EntrySpecVecGet,
    EntrySpecFullPath,
    EntryUStrData,
    EntryUStrSet,
    EntryNeInitialize,
    EntryRegisterNeMessages,
    EntryRegisterEeMessages,
    EntryArchiveCount,
    EntryArchiveTimestamp,
    EntryStrData,
    EntryVersionTrim,
    EntryVersionAppend,
    EntryNewClient,
    EntryClientSetTries,
    EntryClientStartThreads,
    EntryDeleteCommunicationsKeep,
    EntrySetPlayerName,
    EntrySetHostGameName,
    EntryPushMainMenu,
    EntryProcessOnMainMenu,
    EntryDereferenceEvent,
    EntryNewJoinOrHost,
    EntryPostAction,
    EntryDereferenceAction,
    EntryOpenSavedGame,
    EntryOptionsWriteLock,
    EntryOptionsWriteUnlock,
    EntryOptionsMapTypeOf,
    EntryNewServer,
    EntryServerStartThreads,
    EntryServerStopPing,
    //
    // ---- round 10, lane A (EECore10OpA's cases)
    // EEGraphics.cpp (render_to.rs), EEROUnits.cpp (ro_units.rs), EERenderSnapshot.cpp and EEMouse.cpp (ro_views.rs)
    GsShadowModel,
    GsShadowTexture,
    GuCurrentViewedUnit,
    GuGroupFirstUnit,
    GuMainUiState,
    GuSelectedGroup,
    GuTargetHeight,
    GuTargetWidth,
    RtCreateSurface,
    RtMeshFrontPlane,
    RtMeshLeftPlane,
    RtSetViewportOrthoRectangle,
    RtTargetPixelDepth,
    RtTargetPixelFormat,
    RtViewportOrthoRectangle,
    RtViewportViewRectangle,
    RtViewportYClipping,
    RuBarDelete,
    RuBarNew,
    RuBarPresent,
    RuBarSetColors,
    RuBarSetRect,
    RuLineColor,
    RuLineCoordinates,
    RuLineEnd,
    RuLineInitColor,
    RuLineInitCoordinates,
    RuLineInitTexture,
    RuLineStart,
    RuLinesDelete,
    RuLinesDraw,
    RuLinesNew,
    RuTextFont12,
    RuTextFont16,
    RuTextHeight,
    RuTextNew,
    RuWindowHeight,
    RuWindowWidth,
    SnBrushHighlightShown,
    SnBrushRectangle,
    SnEditorPresent,
    // ---- round 10, lane B (EECore10OpB's cases)
    //
    // ---- round 10, lane C (EECore10OpC's cases)
    // the captures' C++ reads (civ_capture.rs, msg_capture.rs; EECivCapture.cpp, EEMessageCapture.cpp)
    // and the messages' records (mrecord.rs; EEMessageCapture.cpp)
    //
    // ---- round 10, lane D (EECore10OpD's cases)
    // EEGameUtilities.cpp (utilities.rs)
    DuPlaySound,
    DuNewChecksum,
    DuWorldChecksum,
    DuChecksumTotal,
    DuErrorsNew,
    DuErrorsDelete,
    DuChecksumCompare,
    DuChecksumVerbose,
    DuErrorCount,
    DuErrorAt,
    DuChecksumDelete,
    DuSetErrorString,
    DuDebugOut,
    DuSound1Frame,
    DuSound1,
    DuSound2Frame,
    DuSound2,
    DuNodeSample,
    DuNodeLooping,
    DuNodeSetParameters,
    DuNodeStop,
    DuCameraInverseApply,
    DuCameraNormalize,
    DuIsClient,
    DuClientConnected,
    DuNotifyDisconnect,
    DuServerState,
    // EEEMStorm.cpp (weather.rs)
    DsLargestLand,
    DsLargestAny,
    DsLargestWater,
    DsRandomCliff,
    DsRandomHill,
    DsPointsNew,
    DsPointsDelete,
    DsFindPath,
    DsCreateWeather,
    DsEffectReference,
    DsCancelRequest,
    DsRequestPath,
    DsEffectRelease,
    DsRectLoad,
    DsPointLoad,
    DsRectSave,
    DsPointSave,
    DsEffectHandle,
    DsTileCount,
    // EEEnvironmentManager.cpp (weather.rs)
    // EECheatCodes.cpp (cheats.rs)
    // EECivilization.cpp (civilization.rs)
    // EEVCWonder.cpp (civilization.rs)
    // EECameraControl.cpp (camera_host.rs)
    DkModelCenter,
    DkModelHeight,
    //
    // ---- round 10, lane E (were EECore10OpE's and EECore10OpE2's)
    // the start screen (start_screen.rs; PrefFullScreen)
    // update_saved_games (saved_games.rs; EECommandLine.cpp's EECommandLineOp)
    UsgSetDirectory,
    UsgDelete,
    UsgCreate,
    UsgFOpenWrite,
    UsgPuts,
    UsgFlush,
    UsgFirstFile,
    UsgFileName,
    // EEWorld::RecordStatistics (world_stats.rs; EEWorld.cpp's EECore10OpE3)
    WsPlayer,
    WsStatsSet,
    //
    // ---- round 11, lane A (EECore11OpA's cases)
    FwGeffRef,
    FwGeffDeref,
    FwGeffLoad,
    FwGeffUnload,
    FwGeffMedia,
    FwGeffGet,
    FwGeffCount,
    FwModelDeref,
    FwMediaLoad,
    FwMediaUnload,
    FwViewport,
    FwScreen,
    FwDoppelgangerAny,
    FwTileBlocked,
    FwAreaEffect,
    FwGlowRows,
    FwManagerRust,
    FwMemoryNew,
    FwMemoryRewind,
    FwMemoryDelete,
    FwReadU32,
    FwReadI32,
    FwWriteU32,
    FwWriteI32,
    FwTickSeconds,
    FwTickTime,
    FwGameClock,
    FwMeshGetZ,
    PzViewport,
    PzOrthographic,
    PzShowHidden,
    PzWindowWidth,
    PzEntries,
    PzPlanesNew,
    PzPlanesDelete,
    PzPlanesData,
    PzFrustumPlanes,
    PzCreateLock,
    PzDestroyLock,
    PzSetCapacity,
    PzNewEntries,
    PzDeleteEntries,
    PzSetOrthographic,
    PzSetShowHidden,
    RrModelDraw,
    RrCreateModel,
    RrCreateSubModel,
    RrDrawSky,
    RrTexture32,
    RrPhysicalFrame,
    RrPhysicalScale,
    RrBarDraw,
    OvSetSpeed,
    OvSetModel,
    OvModelName,
    //
    // ---- round 11, lane B (EECore11OpB's cases)
    // EEPreferences.cpp (preferences.rs)
    // EEGameOptions.cpp (options.rs)
    // EECameraControl.cpp (camera_io.rs; the cases in EECore10OpD7)
    // EEAmbientSoundManager.cpp (ambient_io.rs)
    // EEMusicManager.cpp (music_io.rs)
    // EEGameLog.cpp (game_log.rs)
    // EEEnvironmentManager.cpp (weather.rs' ee_gamecpp_env_init; the cases in EECore10OpD3)
    // EEAppCaptureWorld.cpp (stats_capture.rs)
    //
    // ---- round 11, lane C (EECore11OpC's cases)
    C11ScenarioExtension,
    //
    // ---- round 11, lane E (EECore11OpE's cases)
    //
    // ---- round 12, fork A (EECore11OpA's cases)
    //
    // ---- round 12, fork B (EECore11OpE's cases)
    //
    // ---- round 12, fork C (EECore11OpC's cases)
    //
    // ---- round 12, fork D (EECore11OpB's cases)
    //
    C12GameWindowSize,
    //
    // ---- round 13, fork A (EEStartupOp's cases)
    //
    // ---- round 13, fork B (EECore11OpE's cases)
    //
    // ---- round 13, fork C (EECore9OpA's cases)
    //
    // ---- round 13, fork D (EECore11OpC2's cases)
    //
    // ---- round 14, fork B (EEStartupOp's cases)
    SoundSetPath,
    // ---- round 14, fork C (EERoViewsOp's cases)
}

pub use EeGameCpp as O;

/// An object as the host passes it (a C++ pointer; 0 is NULL).
pub type P = usize;

/// Player `pl`'s `mColor` (red, green, blue; its `EeUnitsPlayerObjects` record).
pub fn pcolor(pl: P) -> [f32; 3] {
    let c = pobj(pl).mColor;
    [c.red, c.green, c.blue]
}

/// Player `pl`'s pointer members in place (`EeUnitsPlayerObjects`, a base of `EEPlayer`: ee_sim player_objects.rs).
pub fn pobj<'a>(pl: P) -> &'a mut ee_sim::units::player_objects::EeUnitsPlayerObjects {
    // SAFETY: a live player (an `EEPlayer*` the caller holds), read or written in place on the thread that owns it
    unsafe { &mut *ee_sim::world::player_fields::objects_of(pl as u64) }
}

/// Computer player `cp`'s record (`EeCpFields`), read or written in place (`cp` a live `EEComputerPlayer*`).
pub fn cpf<'a>(cp: P) -> &'a mut ee_sim::cp::fields::EeCpFields {
    // SAFETY: a live computer player the caller holds, on the thread that owns it
    unsafe { &mut *records::cp_fields(cp) }
}

/// Computer player `cp`'s pointer members and engine (`EeCpObjects`), read or written in place.
pub fn cpo<'a>(cp: P) -> &'a mut ee_sim::cp::objects::EeCpObjects {
    // SAFETY: as `cpf`
    unsafe { &mut *ee_sim::cp::objects::objects_of(cp as u64) }
}

fn args(a: &[i64], f: &[f32]) -> ([i64; 8], [f32; 8]) {
    let mut ai = [0i64; 8];
    ai[..a.len()].copy_from_slice(a);
    let mut fi = [0f32; 8];
    fi[..f.len()].copy_from_slice(f);
    (ai, fi)
}

/// An operation with integer arguments.
/// `EEUnit::Reference()` on a unit (its head's counter; were EEContagionManager.cpp's `CgUnitReference`).
pub(crate) fn unit_reference(u: P) {
    // SAFETY: the callers hand live units
    ee_sim::units::cu_fwd_view::unit_reference(u as u64)
}

/// `EEUnit::Dereference()` on a unit (the count down, or its `LastDereference`; were `CgUnitDereference`).
pub(crate) fn unit_dereference(u: P) {
    // SAFETY: as `unit_reference`
    ee_sim::units::cu_fwd_view::unit_dereference(u as u64)
}

/// `fputs(text, file)` on a C stream of the dumps (were `C11CgText`).
pub(crate) fn crt_fputs(file: P, text: *const std::ffi::c_char) {
    extern "C" {
        fn fputs(text: *const std::ffi::c_char, file: *mut std::ffi::c_void) -> std::ffi::c_int;
    }
    // SAFETY: a NUL-terminated text and the caller's open `FILE*`
    unsafe { fputs(text, file as *mut std::ffi::c_void) };
}

/// `gPhysics->mRandom.Generate()` (were `C11CgRandom`): the physics' generator at the layout's offset.
pub(crate) fn physics_random() -> f32 {
    let at = core::mem::offset_of!(crate::physics::EePhysicsObject, random);
    // SAFETY: the live physics (the callers run on the physics thread or under the world) and its URandom member
    unsafe {
        ee_base::random::ee_urandom_generate((globals::get!(gPhysics) as usize + at) as *mut ee_base::random::EeURandom)
    }
}

pub fn h(op: O, p: P, a: &[i64]) -> i64 {
    hf(op, p, a, &[])
}

/// An operation with integer and float arguments.
pub fn hf(op: O, p: P, a: &[i64], f: &[f32]) -> i64 {
    let (ai, fi) = args(a, f);
    if let Some(v) = gameops_direct::counted(op, p) {
        return v;
    }
    if let Some(v) = gfxops_direct::int(op, p, &ai, &fi) {
        return v;
    }
    #[cfg(not(test))]
    if let Some(v) = app_direct_ops::int(op, p, &ai, &fi) {
        return v;
    }
    #[cfg(test)]
    panic!("no C++ in the tests ({op:?})");
    #[cfg(not(test))]
    panic!("unhandled EeGameCpp op {op:?}")
}

/// An operation answering a pointer.
/// `&player->mName` (its `UWideString` handle in the record `EeUnitsPlayerNames`; 0 for no player).
pub fn player_name(pl: P) -> P {
    if pl == 0 {
        return 0;
    }
    // SAFETY: a live player's record (an address, not a read)
    unsafe { std::ptr::addr_of!((*ee_sim::units::player_objects::names_of(pl as u64)).mName) as P }
}

pub fn hp(op: O, p: P, a: &[i64]) -> P {
    h(op, p, a) as P
}

/// An operation answering a float (a C++ float, widened).
pub fn hd(op: O, p: P, a: &[i64], f: &[f32]) -> f32 {
    let (ai, _) = args(a, f);
    gfxops_direct::float(op, p, &ai).unwrap_or_else(|| panic!("unhandled float op {op:?}")) as f32
}

/// A pointer to a Rust value the C++ reads or writes for the call's duration (as an argument).
pub fn ptr<T>(x: &mut T) -> i64 {
    x as *mut T as usize as i64
}

/// A pointer to a Rust value the C++ only reads.
pub fn cptr<T>(x: &T) -> i64 {
    x as *const T as usize as i64
}

/// A pointer argument.
pub fn pa(p: P) -> i64 {
    p as i64
}

/// A record the C++ object derives from, by the address its cast answers (`op`).
///
/// # Safety
/// `op` answers the address of a live `T` for `p`; the caller reads or writes it before its next C++ call.
pub unsafe fn rec<T>(op: O, p: P) -> *mut T {
    hp(op, p, &[]) as *mut T
}

/// A C++ object the Rust made (its `new` op) and deletes when it goes (its `delete` op, on the object).
pub struct Owned(pub P, O);

impl Owned {
    pub fn new(make: O, delete: O) -> Owned {
        Owned(hp(make, 0, &[]), delete)
    }
}

impl Drop for Owned {
    fn drop(&mut self) {
        h(self.1, self.0, &[]);
    }
}

/// `((FSFileSpec*)spec)->SetFile(name)` (the spec's record, ee_base fs spec.rs).
pub(crate) fn spec_set_file(spec: P, name: *const std::ffi::c_char) {
    // SAFETY: a live file spec; a C string
    unsafe {
        let bytes = if name.is_null() { &[][..] } else { std::ffi::CStr::from_ptr(name).to_bytes() };
        (*(spec as *mut ee_base::fs::spec::EeFsSpec)).file.assign_bytes(bytes);
    }
}

/// A transformation's position.
pub fn position(t: &GeTransformation) -> Ge3DPoint {
    Ge3DPoint::new(t.x(), t.y(), t.z())
}

/// `SetX`, `SetY`, `SetZ` of a transformation.
pub fn set_position(t: &mut GeTransformation, x: f32, y: f32, z: f32) {
    t.m[0][3] = x;
    t.m[1][3] = y;
    t.m[2][3] = z;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_arguments_pad_to_eight_and_the_positions_are_column_three() {
        let (a, f) = args(&[1, 2], &[0.5]);
        assert_eq!(a, [1, 2, 0, 0, 0, 0, 0, 0]);
        assert_eq!(f[0], 0.5);
        let mut t = GeTransformation::IDENTITY;
        set_position(&mut t, 1.0, 2.0, 3.0);
        assert_eq!(position(&t), Ge3DPoint::new(1.0, 2.0, 3.0));
        assert_eq!(t.m[3], [0.0, 0.0, 0.0, 1.0]);
        let mut x = 5i32;
        assert_eq!(ptr(&mut x) as usize, &x as *const i32 as usize);
    }

    #[test]
    #[should_panic(expected = "no C++")]
    fn a_host_call_in_a_test_is_a_bug() {
        crate::gamecpp::gameops_direct::world_addr(0, &[], &[]);
    }
}
