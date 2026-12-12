//! Empire Earth lobby session setup, game options, saved games and network adapter selection.
//! The game driver owns the platform window and pumps the launch and return flows.

use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::eegame::{game_call, game_call4, EeWonEeGameCall as GC};
use crate::eeresource::EE_RESOURCES;

/// A text's kind (the `value` it goes with).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeGlueText {
    /// `EELobbyResource_GetString(value)`
    Resource = 1,
    /// `EELobbyToGUIString(EERMGetGeneratorDisplayName(value))`
    MapType = 3,
}

/// A field of `EEGameOptions` or of an `EEGameOptionsPlayer` the glue reads or writes.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeGlueField {
    LoadType = 0,
    MapSize,
    Resources,
    EpochStart,
    EpochEnd,
    Variant,
    Difficulty,
    GameSpeed,
    UnitLimit,
    WondersForVictory,
    RevealMap,
    AllowCustomCivs,
    LockTeams,
    LockSpeed,
    Victory,
    /// read: `EERMFindGenerator(mMapType, index)`'s index (0 when not found)
    MapTypeIndex,
    // a player's
    Type,
    LoadedType,
    Slot,
    Color,
    Team,
    StartingCitizens,
    IsLocal,
    IsReady,
    B36,
    /// read: `mName == ""` (0 or 1)
    NameEmpty,
}

/// The host's ops (`a`..`f` as documented).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeGlueOp {
    /// `GetMyLobbyGame()`.
    MyGame = 1,
    /// `((EELobbyGame*)a)->mRust`.
    GameRust,
    /// `((LobbyGame*)a)->GetIsHost()` (0 or 1).
    GameIsHost,
    /// `((RefCount*)a)->AddRef()`.
    AddRef = 6,
    /// `((RefCount*)a)->Release()`.
    Release,
    /// `GUIStringData* a`'s length (`mLength`); `b` non-NULL: its units copied to the `uint32_t*` `b`.
    StringUnits = 15,
    // ---- EELobbyInit
    /// Load session resources before initializing game option lists.
    AddResources = 18,
    /// `LobbyAddGameOption(a ? "MapType" : "Epoch", text, true)`.
    AddGameOption,
    /// `EERMGetNumberOfGenerators()`.
    NumMapTypes,
    /// `EEGetPlayerColor(a)`'s red, green and blue into the `float[3]` `b`.
    PlayerColor,
    /// `LobbySetProductName(L"EEAOC", NULL)`.
    SetProductName,
    /// `EELobbyClose()`.
    LobbyClose = 26,
    /// `EELobbyResource_Destroy()`.
    ResourceDestroy,
    /// `GetLobbyConfig()`.
    Config,
    /// `((LobbyConfig*)a)->mFileTransferPort`.
    ConfigPort,
    /// `LobbySetGameInProgress(a)`.
    SetGameInProgress,
    /// `LobbyLeaveGame(a != 0)`.
    LeaveGame,
    /// `LobbyIAmCaptain()` (0 or 1).
    IAmCaptain,
    // ---- EELobbyMisc: saved games
    /// A saved game's record (an `EEPSaveGameHeader`, an `EEGameOptions`, an `FSFileSpec` set to the file `a`).
    SaveNew = 35,
    /// `spec.Open(1) == keseOK` (0 or 1).
    SaveOpen,
    /// `spec.GetLength(length)` (from 0).
    SaveLength,
    /// `spec.Close()`.
    SaveClose,
    /// The header's save versions set and `LoadFromFile(spec) == keseOK` (0 or 1).
    SaveLoadHeader,
    /// `header.mChecksum`.
    SaveChecksum,
    /// `options = header.mGameOptions`; the options' address.
    SaveOptions,
    /// The record freed.
    SaveFree,
    /// `LobbyMessageBox(gEELobbyInterface_LoadGameError, gEELobbyInterface_ErrorReadingFile)`.
    BoxReadError,
    /// `LobbyMessageBox(gEELobbyInterface_LoadGameError, LobbyFormatString(gEELobbyInterface_PlayerNotInGame,
    /// GUIString(a)))`.
    BoxNotInGame,
    /// `((const EEGameOptions*)a)->` field `b` (an `EeWonEeGlueField`).
    OptionsField,
    /// `((const EEGameOptions*)a)->mPlayers[b].` field `c`.
    OptionsPlayer,
    /// `EELobbyToGUIString(((const EEGameOptions*)a)->mPlayers[b].mName)`'s data with a reference added.
    OptionsPlayerName,
    /// `WONFile(a).GetFileName()`'s data with a reference added.
    FileName,
    /// `WONFile(a).GetSize()`.
    FileSize,
    /// `((LobbyClient*)a)->GetPlayer().mPtr`.
    ClientPlayer,
    /// `&gGamePreferences.GetSettings().mGameOptions`.
    DefaultOptions,
    // ---- EELobbyInterface
    /// `gGameOptions.mLock->WriteLock(); gGameOptions = gLobbyGameOptions; mIsMultiplayer = true; mCheatCodes =
    /// false`.
    OptionsBegin,
    /// `gGameOptions.` field `a` `= b`.
    OptionSet,
    /// `gGameOptions.mMapType = EELobbyToWideString(GUIString(a))`.
    OptionMapTypeName,
    /// `gGameOptions.mMapType = EERMGetGeneratorName(a)`.
    OptionMapTypeGenerator,
    /// `gGameOptions.mLock->WriteUnlock()`.
    OptionsEnd,
    /// The player being made: a new `EEGameOptionsPlayer`.
    PlayerNew,
    /// Its field `a` `= b`.
    PlayerSet,
    /// Its `mType`.
    PlayerType,
    /// Its `mName = EELobbyToWideString(GUIString(a))`.
    PlayerSetName,
    /// `gGameOptions.mPlayers[a] = ` it.
    PlayerCommit,
    /// `*(EEGameOptionsPlayer*)a = ` it.
    PlayerCopyTo,
    /// `WONAPI::IPAddr::GetLocalHost()`.
    LocalHost,
    /// `LobbyGetNetAddresses(list, false)` into a new vector.
    AddressesGet,
    /// Its size.
    AddressesCount,
    /// Its entry `b`'s `mHandle`.
    AddressHandle,
    /// The vector freed.
    AddressesFree,
    /// `gNetworkAdapter = a`.
    SetNetworkAdapter,
    /// `EEIsLobbyOpen()` (0 or 1).
    IsLobbyOpen = 70,
    /// `EELobbyIsShown()` (0 or 1).
    IsShown,
    /// The UI manager's copy lock and the world's write lock released (`EELobbyActionLocksReleased`).
    LocksRelease = 73,
    /// ... and taken back.
    LocksRetake,
    /// `LobbyRun()`.
    #[cfg(test)]
    LobbyRun,
    /// `EELobbyPostAction(EELobbyStartHostedGame)`.
    PostStartHostedGame = 76,
    /// `LobbySuspend()`.
    LobbySuspend = 78,
    /// `EELobbyHide()`.
    Hide,
    /// `EELobbyJoinGame()`.
    JoinGame,
    /// `EELobbyRunSierraUpdate()`.
    SierraUpdate,
    /// `delete gCommunications; gCommunications = NULL`.
    DeleteCommunications,
    /// `EELobbyShow(true)`.
    Show,
    /// `LobbyResume()`.
    LobbyResume = 87,
    /// `LobbyMessageBox(RoutingLogic_GameDissolvedTitle_String, RoutingLogic_GameDissolvedDetails_String)`.
    BoxDissolved,
    // R6 WONLobby round 29: the statements of the lobby window's functions (eewindow.rs)
    /// `gEELobbyOpen = true`.
    SetOpenTrue = 300,
    /// `gEELobbyOpen = false`.
    SetOpenFalse,
    /// `gEELobbyWindowManager = new WONAPICoreEx`.
    CoreNew,
    /// `gEELobbyWindowManager->SetDoPumpThread(true)`.
    CoreSetPumpThread,
    /// `gEELobbyWindowManager->Startup()`.
    CoreStartup,
    /// Install the sound decoder before loading the localized lobby resources.
    RootSoundDecoder = 309,
    /// `gRasterizer->GetSecondarySurface(gScreenIndex)`.
    SecondarySurface,
    /// `EELobbyInit()`.
    GlueInit = 318,
    /// `LobbyStart()`.
    LobbyStart = 322,
    /// `gGameWindow->GetOSRepresentation()`.
    GameOsWindow = 324,
    /// `gMouse != NULL`.
    MouseExists,
    /// `((float*)a)[0], [1] = gMouse->mPosition.mX, mY`.
    MousePosition,
    /// `gMouse->mPointer = a`.
    MouseSetPointer,
    /// `(long)((GESurface*)a)->GetWidth()`.
    SurfaceWidth,
    /// `(long)((GESurface*)a)->GetHeight()`.
    SurfaceHeight,
    /// `EELobbyLock()`.
    LobbyLock = 331,
    /// `EELobbyUnlock()`.
    LobbyUnlock,
    /// `gEELobbyShown = a != 0`.
    SetShown,
    /// `gISKeyboard != NULL`.
    KeyboardExists,
    /// `gISKeyboard->Suspend()`.
    KeyboardSuspend,
    /// `gISKeyboard->Resume()`.
    KeyboardResume,
    /// `gISMouse != NULL`.
    MouseInputExists,
    /// `gISMouse->Suspend()`.
    MouseInputSuspend,
    /// `gISMouse->Resume()`.
    MouseInputResume,
    /// `PlatTextInputStart((PlatWindow*)a, 0, 0, 0, 0)`.
    TextInputStart,
    /// `PlatCursorShow(a)`.
    CursorShow,
    /// `PlatCursorSet(NULL)`.
    CursorSetDefault,
    /// `PlatWindowGetClientSize((PlatWindow*)a, &((int32_t*)b)[0], &((int32_t*)b)[1])`.
    ClientSize,
    /// `PlatMouseWarp((PlatWindow*)a, b, c)`.
    MouseWarp,
    /// `PlatMouseGetState((PlatWindow*)a, &((int32_t*)b)[0], &((int32_t*)b)[1])`.
    MouseGetState,
    /// `gUIManager->RedrawAll()`.
    RedrawAll = 347,
    /// `gMouse->SetPosition(GE2DPoint(((const float*)a)[0], ((const float*)a)[1]))`.
    MouseSetPosition,
    /// `LobbyShutdown()`.
    GlueLobbyShutdown = 350,
    /// `gEELobbyWindowManager->Shutdown()`.
    CoreShutdown,
    /// `delete gEELobbyWindowManager`.
    CoreDelete,
    /// `gEELobbyWindowManager = NULL`.
    CoreClear,
    /// Menu music is available when the sound manager is live.
    HasSoundManager = 356,
    /// Restore the configured volume when leaving the lobby.
    MusicVolumeRestore,
    // R6 WONLobby round 30: the statements of the network game functions (eegamefn.rs)
    /// `sEELobbyHostMe = EEGameOptionsPlayer()` (EELobbyHostGame's player).
    HostMeNew = 400,
    /// `&sEELobbyHostMe`.
    HostMe,
    /// `gPlayerName = EELobbyToWideString(GetMyLobbyClient()->GetName())`.
    SetPlayerNameFromClient,
    /// `LobbyIsBehindFirewall()`.
    BehindFirewall,
    /// `gCommunications != NULL`.
    CommExists,
    /// `delete gCommunications`.
    CommDelete,
    /// `gCommunications = NULL`.
    CommClear,
    /// `gCommunications->IsServer() == true`.
    CommIsServer,
    /// `gCommunications = new EEServer(UWideString("TestGame"), the network adapter, 0, 0, false, false)`.
    ServerNew,
    /// `static_cast<EEServer*>(gCommunications)->StartThreads()`.
    ServerStartThreads,
    /// `static_cast<EEServer*>(gCommunications)->GetGameWasPublished()`.
    ServerPublished,
    /// `sEELobbyHostMe.mIsReady = true`.
    HostMeReady,
    /// `sEELobbyHostMe.mType = 1`.
    HostMeHuman,
    /// `gCommunications->ProcessLocalUserInput(new NEMRecord(kNetMessageClientConnectionRequest, {a != 0,
    /// gBinaryChecksum}, {gGameVersion, sEELobbyHostMe.mName}), 0xff)`.
    HostRequest,
    /// `gCommunications = new EEClient`.
    ClientNew,
    /// `static_cast<EEClient*>(gCommunications)->StartThreads()`.
    ClientStartThreads,
    /// `dynamic_cast<EEClient*>(gCommunications)->StartThreads()`.
    ClientStartThreadsDynamic,
    /// `sEELobbyJoinService = "EEService"`.
    JoinSetService,
    /// `sEELobbyJoinGameName = gEmptyString`.
    JoinSetGameName,
    /// `sEELobbyJoinAddress = GetMyLobbyGame()->GetAddress().GetHostString(true).c_str()`.
    JoinSetAddress,
    /// `sEELobbyJoinName = EELobbyToWideString(GetMyLobbyClient()->GetName())`.
    JoinSetName,
    /// `static_cast<NESynchronousClient*>(gCommunications)->Connect(address, service, game name) == 0`.
    JoinConnect,
    /// `sEELobbyJoinRequest = new NEMRecord(kNetMessageClientConnectionRequest, {a != 0, gBinaryChecksum},
    /// {gGameVersion, sEELobbyJoinName})`.
    JoinRequestNew,
    /// `static_cast<NESynchronousClient*>(gCommunications)->SendStartConnectMessage(sEELobbyJoinRequest)`.
    JoinSendStart,
    /// `gCommunications->ProcessLocalUserInput(sEELobbyJoinRequest, 0xff)`.
    JoinProcessRequest,
    /// `gGameOptions.mLock->ReadLock()`.
    OptionsReadLock,
    /// `sEELobbyStartTime = TMGetTime()`.
    StartTimeSet,
    /// `static_cast<EEServer*>(gCommunications)->AllowNewPlayers(false)`.
    ServerAllowNewPlayersOff,
    /// `static_cast<EEServer*>(gCommunications)->SetGameState(2)`.
    ServerSetLoadingState,
    /// `static_cast<EEServer*>(gCommunications)->mNumLoadResponses = false`.
    ServerClearLoadResponses,
    /// `sEELobbyStartPlayer = gWorld.GetLobbyOptions().mPlayers[a]`.
    StartPlayerCopy,
    /// `sEELobbyStartPlayer.mType`.
    StartPlayerType,
    /// `static_cast<EEServer*>(gCommunications)->StopPing()`.
    ServerStopPing,
    /// `static_cast<EEServer*>(gCommunications)->ResetXfer()`.
    ServerResetXfer,
    /// `static_cast<EEServer*>(gCommunications)->mLoadState = true`.
    ServerSetLoadState,
    /// `srand(TMGetTime())`.
    SeedRandom,
    /// `gCommunications->ProcessGuaranteedLocalUserInput(new EEMRecord(kMessageStartLoading, {(unsigned char)a,
    /// rand()}), 0xff)`.
    StartLoading,
    /// `gGamePreferences.SetLastGameOptions(gGameOptions)`.
    SetLastGameOptions,
    /// `gGameOptions.mLock->ReadUnlock()`.
    OptionsReadUnlock,
    /// `new FSFileSpec` (EELobbyRunSierraUpdate's file).
    SierraFileNew,
    /// `new UWideString` (its message).
    MessageNew,
    /// `((FSFileSpec*)a)->SetVolume(gStartupVolume)`.
    SierraSetVolume,
    /// `((FSFileSpec*)a)->SetDirectory(gStartupDirectory + UString("Sierra Update\\"))`.
    SierraSetDirectory,
    /// `((FSFileSpec*)a)->SetFile("SierraUp.exe")`.
    SierraSetFile,
    /// `((FSFileSpec*)a)->Open(1) == keseOK`.
    SierraOpen,
    /// `((FSFileSpec*)a)->Close()`.
    SierraClose,
    /// `(INT_PTR)ShellExecuteA(GetDesktopWindow(), "open", the file's path, NULL, its directory, SW_SHOWNORMAL) > 32`.
    SierraLaunch,
    /// `gUserInterface != NULL`.
    HasUserInterface,
    /// `gUserInterface->GetThread()->Post(0x12, NULL, NULL, false)` (PostQuitMessage).
    PostQuit,
    /// `gResource->GetString(IDS_UNABLE_TO_LAUNCH_UPDATE_UTILITY, *(UWideString*)a)`.
    SierraFailMessage,
    /// `gUIManager->DisplayMessage(*(UWideString*)a, true, NULL, 0, true)`.
    MessageShow,
    /// `delete (UWideString*)a`.
    MessageFree,
    /// `delete (FSFileSpec*)a`.
    SierraFileFree,
    /// `EEIsMultiplayerGame(true)`.
    IsMultiplayerGame,
    /// `&((NEProtocol*)a)->GetLocalAddress(b)`.
    ProtocolLocalAddress,
    /// `sEELocalAddress = ((LobbyGame*)a)->GetAddress().GetHostString(true).c_str()`.
    GameAddressSet,
    /// `&sEELocalAddress`.
    GameAddressRef,
    // ---- the statements of the multi-statement cases gluesplit.rs answers in the game (R6 WON round 32)
    /// `sEELobbyColor = EEGetPlayerColor(a)`.
    PlayerColorGet = 511,
    /// `*(float*)a = sEELobbyColor.GetRed()`.
    PlayerColorRed,
    /// `*(float*)a = sEELobbyColor.GetGreen()`.
    PlayerColorGreen,
    /// `*(float*)a = sEELobbyColor.GetBlue()`.
    PlayerColorBlue,
    /// `new EELobbySavedGame`.
    SaveAlloc = 517,
    /// `((EELobbySavedGame*)a)->mSpec.SetFile((const char*)b)`.
    SaveSetFile,
    /// `sEELobbySaveLength = 0`.
    SaveLengthClear,
    /// `a->mSpec.GetLength(sEELobbySaveLength)`.
    SaveGetLength,
    /// `sEELobbySaveLength`.
    SaveLengthValue,
    /// `a->mHeader.SetMajorVersion(kSaveGameMajorVersion)`.
    SaveSetMajor,
    /// `a->mHeader.SetMinorVersion(kSaveGameMinorVersion)`.
    SaveSetMinor,
    /// `a->mHeader.LoadFromFile(a->mSpec) == keseOK`.
    SaveLoadFile,
    /// `gGameOptions.mLock->WriteLock()`.
    OptionsWriteLock,
    /// `gGameOptions = gLobbyGameOptions`.
    OptionsCopyLobby,
    /// `gGameOptions.mIsMultiplayer = true`.
    OptionsSetMultiplayer,
    /// `gGameOptions.mCheatCodes = false`.
    OptionsClearCheats,
    /// `LobbyGetNetAddresses(sEELobbyAddressList, false)`.
    AddressListFill,
    /// `new std::vector<LobbyNetAddress>(sEELobbyAddressList.begin(), sEELobbyAddressList.end())`.
    AddressVectorNew,
    /// `sEELobbyAddressList.clear()` (the original's local going out of scope).
    AddressListClear,
    /// `gWorld.mLock->WriteUnlock()`.
    WorldWriteUnlock,
    /// `gUIManager->UnlockUIForCopyData()`.
    UiUnlockCopy,
    /// `gUIManager->LockUIForCopyData()`.
    UiLockCopy,
    /// `gWorld.mLock->WriteLock()`.
    WorldWriteLock,
    /// `new EEALobbyAction((void (*)())a)` (EELobbyPostAction's action; R6 WON round 35).
    ActionNew = 650,
    /// `gUserInterface->PostAction((EEALobbyAction*)a)`.
    UiPostAction,
    /// `((EEALobbyAction*)a)->Dereference()`.
    ActionDereference,
    // ---- R6 WON round 35: the fields of OptionsField, OptionSet, OptionsPlayer and PlayerSet, one op each
    /// `(long)((const EEGameOptions*)a)->mMapSize`.
    OptGetMapSize = 700,
    /// `(long)((const EEGameOptions*)a)->mResources`.
    OptGetResources,
    /// `(long)((const EEGameOptions*)a)->mEpochStart`.
    OptGetEpochStart,
    /// `(long)((const EEGameOptions*)a)->mEpochEnd`.
    OptGetEpochEnd,
    /// `(long)((const EEGameOptions*)a)->mVariant`.
    OptGetVariant,
    /// `(long)((const EEGameOptions*)a)->mDifficulty`.
    OptGetDifficulty,
    /// `(long)((const EEGameOptions*)a)->mGameSpeed`.
    OptGetGameSpeed,
    /// `(long)((const EEGameOptions*)a)->mUnitLimit`.
    OptGetUnitLimit,
    /// `(long)((const EEGameOptions*)a)->mWondersForVictory`.
    OptGetWondersForVictory,
    /// `(long)((const EEGameOptions*)a)->mRevealMap`.
    OptGetRevealMap,
    /// `(long)((const EEGameOptions*)a)->mAllowCustomCivs`.
    OptGetAllowCustomCivs,
    /// `(long)((const EEGameOptions*)a)->mLockTeams`.
    OptGetLockTeams,
    /// `(long)((const EEGameOptions*)a)->mLockSpeed`.
    OptGetLockSpeed,
    /// `(long)((const EEGameOptions*)a)->mVictory`.
    OptGetVictory,
    /// `sEELobbyMapIndex = 0` (EERMFindGenerator's index, before the find).
    MapIndexClear,
    /// `EERMFindGenerator(((const EEGameOptions*)a)->mMapType, sEELobbyMapIndex)`, then `(long)sEELobbyMapIndex`.
    OptGetMapTypeIndex,
    /// `gGameOptions.mLoadType = a`.
    OptSetLoadType,
    /// `gGameOptions.mMapSize = a`.
    OptSetMapSize,
    /// `gGameOptions.mResources = a`.
    OptSetResources,
    /// `gGameOptions.mEpochStart = a`.
    OptSetEpochStart,
    /// `gGameOptions.mEpochEnd = a`.
    OptSetEpochEnd,
    /// `gGameOptions.mVariant = a`.
    OptSetVariant,
    /// `gGameOptions.mDifficulty = a`.
    OptSetDifficulty,
    /// `gGameOptions.mGameSpeed = a`.
    OptSetGameSpeed,
    /// `gGameOptions.mUnitLimit = a`.
    OptSetUnitLimit,
    /// `gGameOptions.mWondersForVictory = a`.
    OptSetWondersForVictory,
    /// `gGameOptions.mRevealMap = a != 0`.
    OptSetRevealMap,
    /// `gGameOptions.mAllowCustomCivs = a != 0`.
    OptSetAllowCustomCivs,
    /// `gGameOptions.mLockTeams = a != 0`.
    OptSetLockTeams,
    /// `gGameOptions.mLockSpeed = a != 0`.
    OptSetLockSpeed,
    /// `gGameOptions.mVictory = a != 0`.
    OptSetVictory,
    /// `&((EEGameOptions*)a)->mPlayers[b]`.
    OptionsPlayerAt,
    /// `(long)((EEGameOptionsPlayer*)a)->mType`.
    PlayerGetType,
    /// `(long)((EEGameOptionsPlayer*)a)->mLoadedType`.
    PlayerGetLoadedType,
    /// `(long)((EEGameOptionsPlayer*)a)->mSlot`.
    PlayerGetSlot,
    /// `(long)((EEGameOptionsPlayer*)a)->mColor`.
    PlayerGetColor,
    /// `(long)((EEGameOptionsPlayer*)a)->mTeam`.
    PlayerGetTeam,
    /// `(long)((EEGameOptionsPlayer*)a)->mStartingCitizens`.
    PlayerGetStartingCitizens,
    /// `(long)((EEGameOptionsPlayer*)a)->mIsLocal`.
    PlayerGetIsLocal,
    /// `(long)((EEGameOptionsPlayer*)a)->mIsReady`.
    PlayerGetIsReady,
    /// `(long)((EEGameOptionsPlayer*)a)->mB36`.
    PlayerGetB36,
    /// `((EEGameOptionsPlayer*)a)->mName == ""` (0 or 1).
    PlayerGetNameEmpty,
    /// `sEELobbyPlayer.mType = a` (the player being made).
    PlayerSetType,
    /// `sEELobbyPlayer.mLoadedType = a` (the player being made).
    PlayerSetLoadedType,
    /// `sEELobbyPlayer.mSlot = a` (the player being made).
    PlayerSetSlot,
    /// `sEELobbyPlayer.mColor = a` (the player being made).
    PlayerSetColor,
    /// `sEELobbyPlayer.mTeam = a` (the player being made).
    PlayerSetTeam,
    /// `sEELobbyPlayer.mStartingCitizens = a` (the player being made).
    PlayerSetStartingCitizens,
    /// `sEELobbyPlayer.mIsLocal = a != 0` (the player being made).
    PlayerSetIsLocal,
    /// `sEELobbyPlayer.mIsReady = a != 0` (the player being made).
    PlayerSetIsReady,
    /// `sEELobbyPlayer.mB36 = a != 0` (the player being made).
    PlayerSetB36,
    /// `EELobbyToGUIString(EERMGetGeneratorDisplayName(a))` held (a map type's text: the game's texts of the other
    /// kinds are gluesplit.rs's since R6 WON GUI round 40).
    MapTypeTextHeld,
    // ---- R6 WON lobby and network round 41: the field ops above answered on the records (ee_game won_glue.rs)
    /// `static_cast<EeAppOptionsPlayerFields*>(&sEELobbyPlayer)` (the player being made's record).
    PlayerRecord = 760,
}

/// The inward calls (`a`.. as documented).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeGlueCall {
    /// `EELobbyInit()`.
    Init = 1,
    /// `EELobbyShutdown()`.
    Shutdown = 11,
    /// `EELobbyGetFileTransferPort()`.
    FileTransferPort,
    /// `EELobbySetSlotConnected(a, b != 0)`.
    SetSlotConnected = 16,
    /// `EELobbyCancelConnectDialog()`.
    CancelConnectDialog,
    /// `EELobbyPostConnectStatus(a != 0)`.
    PostConnectStatus,
    /// The posted send of the connect status `a`.
    SendConnectStatus,
    /// `EELobbyIsConnectDialogRunning()` (0 or 1).
    IsConnectDialogRunning,
    /// `EELobbyGetSavedGameInfo((const char*)a, *(uint32_t*)b, *(uint32_t*)c)` (0 or 1).
    SavedGameInfo,
    /// `EELobbyLoadSavedGame((const char*)a)` (0 or 1).
    LoadSavedGame,
    /// `EELobbySetDefaultGameOptions((EELobbyGame*)a)`.
    SetDefaultGameOptions = 24,
    /// `EELobbyFillGameOptions(*(EEGameOptionsPlayer*)a)`.
    FillGameOptions,
    /// `EELobbySyncNetworkAdapter()`.
    SyncNetworkAdapter,
    /// `EELobbyRunLoop()`.
    RunLoop = 28,
    /// `EELobbyReturnFromGame()`.
    ReturnFromGame,
    /// `EESetQuitFlag()`.
    SetQuitFlag,
    /// a member: 2 the closing flag, 3 the game-done flag.
    Field,
    /// The state forgotten without releases (the goldens' fresh start; the game never calls it).
    Reset,
    /// `EELobbyOpen()` (R6 WONLobby round 29: eewindow.rs).
    Open,
    /// `EELobbyShow(a)`.
    Show,
    /// `EELobbyHide()`.
    Hide,
    /// `EELobbyClose()`.
    Close,
    /// `EELobbyHostGame()` (R6 WONLobby round 30: eegamefn.rs; 0 or 1).
    HostGame = 38,
    /// `EELobbyJoinGame()`.
    JoinGame,
    /// `EELobbyStartHostedGame()`.
    StartHostedGame,
    /// `EELobbyRunSierraUpdate()`.
    RunSierraUpdate,
    /// `EEGetLocalAddress((NEProtocol*)a, b)`: the `UWideString&` as an address.
    LocalAddress,
    /// `EELobbyPostAction((void (*)())a)`: a new action calling `a`, posted to the user interface (R6 WON round 35).
    PostAction,
}

/// The host: `(op, a, b, c, d, e, f) -> result`.
pub type EeWonEeGlueHostFn = Option<
    unsafe extern "C" fn(op: EeWonEeGlueOp, a: isize, b: isize, c: isize, d: isize, e: isize, f: isize) -> isize,
>;

/// The glue's state (the original's globals; the lobby runs on one thread, re-entered by its calls out).
pub struct EeWonEeGlue {
    host: AtomicUsize,
    /// The host is the game's (`ee_won_eeglue_set_game_host`): gluesplit.rs answers the multi-statement ops.
    game: AtomicBool,
    /// `gEELobbyClosing` (the run loop is running), `gEELobbyGameDone` (the lobby game dissolved while a game ran)
    closing: AtomicBool,
    game_done: AtomicBool,
    /// TEST ONLY: the connect dialog's held lines (`hold_connect_status`): while `Some`, each slot's connected or
    /// failed status waits here instead of reaching the dialog.
    #[cfg(feature = "test_profile")]
    connect_hold: std::sync::Mutex<Option<Vec<(u8, bool)>>>,
}

impl EeWonEeGlue {
    pub const fn new() -> Self {
        Self {
            host: AtomicUsize::new(0),
            game: AtomicBool::new(false),
            closing: AtomicBool::new(false),
            game_done: AtomicBool::new(false),
            #[cfg(feature = "test_profile")]
            connect_hold: std::sync::Mutex::new(None),
        }
    }
}

impl Default for EeWonEeGlue {
    fn default() -> Self {
        Self::new()
    }
}

static GLUE: EeWonEeGlue = EeWonEeGlue::new();

/// TEST ONLY (the UI fixture's `wonhold`): `true` holds every player's connection status the launch's connect dialog
/// is told (its lines stay as listed: the host ready, the others searching), so two runs show the same dialog;
/// `false` lets the held statuses reach the dialog in their order (the launch goes on).
#[cfg(feature = "test_profile")]
pub fn hold_connect_status(hold: bool) {
    let held = {
        let mut slot = GLUE.connect_hold.lock().unwrap_or_else(|e| e.into_inner());
        if hold {
            slot.get_or_insert_with(Vec::new);
            return;
        }
        slot.take()
    };
    for (slot, connected) in held.unwrap_or_default() {
        GLUE.call(EeWonEeGlueCall::SetSlotConnected, slot as isize, connected as isize, 0);
    }
}

use EeWonEeGlueField as F;
use EeWonEeGlueOp as Op;
use EeWonEeGlueText as T;

/// A resource string's row by its global's name (the table's order is the original's index table's).
pub fn res(name: &str) -> isize {
    EE_RESOURCES.iter().position(|r| r.name.to_bytes() == name.as_bytes()).expect("an EE lobby string") as isize
}

/// x86's `cvttss2si` of a float: the truncated value, `i32::MIN` for NaN and out of range.
fn trunc_f32(v: f32) -> i32 {
    if v.is_nan() || v >= 2147483648.0 || v < -2147483648.0 {
        i32::MIN
    } else {
        v as i32
    }
}

/// One player colour as 0x00rrggbb from its channels (EELobbyGetPlayerColors' rule).
pub(crate) fn pack_color(rgb: [f32; 3]) -> u32 {
    let c = |v: f32| trunc_f32(v * 255.0f32).clamp(0, 255) as u32;
    (c(rgb[0]) << 8 | c(rgb[1])) << 8 | c(rgb[2])
}

impl EeWonEeGlue {
    #[allow(clippy::too_many_arguments)]
    fn op(&self, op: Op, a: isize, b: isize, c: isize, d: isize, e: isize, f: isize) -> isize {
        let h = self.host.load(Ordering::Relaxed);
        if h == 0 {
            return 0;
        }
        // SAFETY: the host set by `ee_won_eeglue_set_host` (a function of that type)
        let h: unsafe extern "C" fn(Op, isize, isize, isize, isize, isize, isize) -> isize =
            unsafe { std::mem::transmute(h) };
        // SAFETY: the C++ host's ops
        let out =
            |op: Op, a: isize, b: isize, c: isize, d: isize, e: isize, f: isize| unsafe { h(op, a, b, c, d, e, f) };
        if self.game.load(Ordering::Relaxed) {
            match op {
                // the references (ee_won_net rc.rs, R6 WON lobby and network round 44)
                Op::AddRef | Op::Release => return crate::hostops::rc(op == Op::AddRef, a).unwrap_or(0),
                Op::Config => return crate::lobbyconf::ee_won_lobbyconf_current() as isize,
                Op::BehindFirewall => return crate::lobbyprv::firewall_flag(true),
                // `((LobbyClient*)a)->GetPlayer().mPtr` (the shell's member)
                // SAFETY: the glue passes a live client
                Op::ClientPlayer => {
                    return crate::modelobj::shell_get(a, crate::modelobj::EeWonModelField::ClientPlayer)
                }
                // the staging logic's (LobbySetGameInProgress, LobbyLeaveGame, LobbyIAmCaptain; R6 WON lobby/net 41)
                Op::SetGameInProgress | Op::LeaveGame | Op::IAmCaptain => {
                    use crate::stagingobj::EeWonStagingCall as SC;
                    let (call, x) = match op {
                        Op::SetGameInProgress => (SC::SetGameInProgress, (a as i32 != 0) as isize),
                        Op::LeaveGame => (SC::LeaveGame, (a != 0) as isize),
                        _ => (SC::IAmCaptain, 0),
                    };
                    if let Some(r) = crate::lobbyprv::staging_call(call, 0, 0, x) {
                        return if op == Op::IAmCaptain { (r != 0) as isize } else { 0 };
                    }
                }
                Op::ConfigPort => {
                    return crate::lobbyconf::num_of(a, crate::lobbyconf::EeWonLobbyConfNum::FileTransferPort)
                }
                // `GetMyLobbyGame()` (the staging logic's slot)
                Op::MyGame => {
                    if let Some(r) = crate::lobbyprv::my_game() {
                        return r;
                    }
                }
                _ => {}
            }
            if let Some(r) = crate::gluesplit::game_op(op, [a, b, c, d, e, f], &out) {
                return r;
            }
        }
        out(op, a, b, c, d, e, f)
    }

    fn op1(&self, op: Op, a: isize) -> isize {
        self.op(op, a, 0, 0, 0, 0, 0)
    }

    fn op2(&self, op: Op, a: isize, b: isize) -> isize {
        self.op(op, a, b, 0, 0, 0, 0)
    }

    /// A call on the C++ game's Rust object.
    fn game(&self, game: isize, call: GC, a: isize, b: isize) -> isize {
        game_call(self.op1(Op::GameRust, game), call, a, b, 0)
    }

    fn option(&self, game: isize, option: isize) -> i32 {
        self.game(game, GC::GetOption, option, 0) as i32
    }

    /// A `GUIStringData`'s units (`StringUnits`), for the name comparisons (`GUIStringData::Compare`).
    fn units(&self, data: isize) -> Vec<u32> {
        if data == 0 {
            return Vec::new();
        }
        let n = self.op2(Op::StringUnits, data, 0).max(0) as usize;
        let mut v = vec![0u32; n];
        if n != 0 {
            self.op2(Op::StringUnits, data, v.as_mut_ptr() as isize);
        }
        v
    }

    // ---- EELobbyInit

    fn init(&self) {
        self.op1(Op::AddResources, 0);
        for i in 0..16 {
            self.op(Op::AddGameOption, 0, T::Resource as isize, i, 0, 0, 0);
        }
        // EELobbyAddMapTypeOptions
        let n = self.op1(Op::NumMapTypes, 0) as i32;
        for i in 0..n {
            self.op(Op::AddGameOption, 1, T::MapType as isize, i as isize, 0, 0, 0);
        }
        // EELobbyGetPlayerColors(gEELobbyColors, 16): the palette
        let mut colors = [0u32; 16];
        for (i, c) in colors.iter_mut().enumerate() {
            let mut rgb = [0f32; 3];
            self.op2(Op::PlayerColor, i as isize, rgb.as_mut_ptr() as isize);
            *c = pack_color(rgb);
        }
        crate::player_colors::set_palette(&colors);
        self.op(Op::AddGameOption, 1, T::Resource as isize, res("gEELobbyGameOptionsCtrl_GameType2"), 0, 0, 0);
        self.op1(Op::SetProductName, 0);
    }

    fn shutdown(&self) {
        self.op1(Op::LobbyClose, 0);
        self.op1(Op::ResourceDestroy, 0);
    }

    fn file_transfer_port(&self) -> isize {
        let config = self.op1(Op::Config, 0);
        if config == 0 {
            return 8889;
        }
        self.op1(Op::ConfigPort, config) as u16 as isize
    }

    /// The game pump drives a separate run while the seated clients connect.
    fn begin_connect_dialog(&self, then: Box<dyn FnOnce(bool) + Send>) {
        use crate::lanview::connect::{self, Launch};
        #[cfg(test)]
        if !self.game.load(Ordering::Relaxed) {
            return then(tests::recorded_connection());
        }
        let game = self.op1(Op::MyGame, 0);
        if game == 0 {
            return then(false);
        }
        let host = self.op1(Op::GameIsHost, game) != 0;
        connect::begin(host, move |result| {
            then(GLUE.connect_ended(host, result == Launch::Ready, || result == Launch::HostAborted));
        });
    }

    /// EELobbyRunConnectDialog after the dialog's `result`: no launch without the game; a failed wait cancels the
    /// host's launch, or reports the client's and leaves (unless the dialog was ended for it). The launch's go-ahead.
    fn connect_ended(&self, host: bool, result: bool, host_aborted: impl FnOnce() -> bool) -> bool {
        let game = self.op1(Op::MyGame, 0);
        if game == 0 {
            return false;
        }
        if !result {
            if host {
                self.op1(Op::SetGameInProgress, 0);
                self.game(game, GC::SendCancelConnect, 0, 0);
            } else if !host_aborted() {
                self.game(game, GC::SendConnectStatus, 0, 0);
                self.op1(Op::LeaveGame, 0);
            }
        }
        result
    }

    // ---- EELobbyMisc

    /// EELobbyLoadSavedGame: the room set up from the saved game, refused (with a box) when the file cannot be read
    /// or a seated player was not in it.
    fn load_saved_game(&self, file: isize) -> bool {
        let s = self.op1(Op::SaveNew, file);
        let ok = self.load_saved_game_of(s, file);
        self.op1(Op::SaveFree, s);
        ok
    }

    fn load_saved_game_of(&self, s: isize, file: isize) -> bool {
        if self.op1(Op::SaveOpen, s) == 0 {
            self.op1(Op::BoxReadError, 0);
            return false;
        }
        self.op1(Op::SaveClose, s);
        if self.op1(Op::SaveLoadHeader, s) == 0 {
            self.op1(Op::BoxReadError, 0);
            return false;
        }
        let options = self.op1(Op::SaveOptions, s);
        let game = self.op1(Op::MyGame, 0);
        if game == 0 {
            return false;
        }
        // std::set<GUIString> of the saved humans' and observers' names
        let mut names: Vec<Vec<u32>> = Vec::new();
        for i in 0..8 {
            let t = self.op(Op::OptionsPlayer, options, i, F::Type as isize, 0, 0, 0);
            if t == 1 || t == 2 {
                let data = self.op2(Op::OptionsPlayerName, options, i);
                let name = self.units(data);
                self.op1(Op::Release, data);
                if !names.iter().any(|n| ee_won_core::guistring::compare(n, &name) == 0) {
                    names.push(name);
                }
            }
        }
        for i in 0..8 {
            if self.game(game, GC::SlotRawOption, i, 0) == 3 {
                let name = self.units(self.game(game, GC::SlotGetName, i, 0));
                if !names.iter().any(|n| ee_won_core::guistring::compare(n, &name) == 0) {
                    let data = self.game(game, GC::SlotGetName, i, 0);
                    self.op1(Op::BoxNotInGame, data);
                    return false;
                }
            }
        }
        let checksum = self.op1(Op::SaveChecksum, s);
        self.setup_saved_game(options, file, checksum);
        true
    }

    /// EELobbySetupSavedGame: the file, the options, the seated players matched to their saved entries by name, the
    /// other saved players spread over the free slots.
    fn setup_saved_game(&self, options: isize, file: isize, checksum: isize) {
        let game = self.op1(Op::MyGame, 0);
        if game == 0 {
            return;
        }
        self.game(game, GC::SetOption, 0, 1);
        let name = self.op1(Op::FileName, file);
        let size = self.op1(Op::FileSize, file);
        game_call4(self.op1(Op::GameRust, game), GC::SetGameFile, name, size, checksum, 1);
        self.op1(Op::Release, name);
        self.set_game_options(options, game);
        let mut free_options: std::collections::BTreeSet<isize> = (0..8).collect();
        let mut free_slots: std::collections::BTreeSet<isize> = (0..8).collect();
        // std::map<GUIString, long>: a later equal name overwrites; a missing one reads (and inserts) 0
        let mut names: Vec<(Vec<u32>, isize)> = Vec::new();
        for i in 0..8 {
            let t = self.op(Op::OptionsPlayer, options, i, F::Type as isize, 0, 0, 0);
            if t == 1 || t == 2 {
                let data = self.op2(Op::OptionsPlayerName, options, i);
                let name = self.units(data);
                self.op1(Op::Release, data);
                match names.iter_mut().find(|(n, _)| ee_won_core::guistring::compare(n, &name) == 0) {
                    Some(e) => e.1 = i,
                    None => names.push((name, i)),
                }
            }
        }
        for i in 0..8 {
            if self.game(game, GC::SlotRawOption, i, 0) == 3 {
                let name = self.units(self.game(game, GC::SlotGetName, i, 0));
                let index = match names.iter().find(|(n, _)| ee_won_core::guistring::compare(n, &name) == 0) {
                    Some(e) => e.1,
                    None => {
                        names.push((name, 0));
                        0
                    }
                };
                self.set_slot(game, i, options, index);
                free_options.remove(&index);
                free_slots.remove(&i);
            }
        }
        while let (Some(&slot), Some(&option)) = (free_slots.first(), free_options.first()) {
            self.set_slot(game, slot, options, option);
            free_slots.remove(&slot);
            free_options.remove(&option);
        }
    }

    /// EELobbySetSlot: a slot from a saved player (computer, human, observer, open, closed), then its colour
    /// (humans), team and citizens (all but observers).
    fn set_slot(&self, game: isize, slot: isize, options: isize, player: isize) {
        let field = |f: F| self.op(Op::OptionsPlayer, options, player, f as isize, 0, 0, 0);
        let set_raw = |o: isize, v: isize| game_call(self.op1(Op::GameRust, game), GC::SlotSetRawOption, slot, o, v);
        let t = field(F::Type);
        match t {
            0 => {
                self.game(game, GC::SlotSetComputer, slot, 0);
            }
            1 | 2 => {
                let client = self.game(game, GC::SlotClient, slot, 0);
                if client != 0 && self.op1(Op::ClientPlayer, client) != 0 {
                    set_raw(4, (t == 2) as isize);
                    let client = self.game(game, GC::SlotClient, slot, 0);
                    let player = self.op1(Op::ClientPlayer, self.game(game, GC::SlotClient, slot, 0));
                    game_call(self.op1(Op::GameRust, game), GC::SlotSetPlayer, slot, client, player);
                } else if field(F::NameEmpty) != 0 {
                    self.game(game, GC::SlotSetClosed, slot, 0);
                } else {
                    let name = self.op2(Op::OptionsPlayerName, options, player);
                    self.game(game, GC::SlotSetName, slot, name);
                    self.op1(Op::Release, name);
                    set_raw(4, (t == 2) as isize);
                }
            }
            3 => {
                self.game(game, GC::SlotSetOpen, slot, 0);
                return;
            }
            4 => {
                self.game(game, GC::SlotSetClosed, slot, 0);
                return;
            }
            _ => {}
        }
        if field(F::Type) == 1 {
            set_raw(2, field(F::Color) as u8 as isize);
        }
        if field(F::Type) != 2 {
            set_raw(1, field(F::Team) as u8 as isize);
            set_raw(3, field(F::StartingCitizens) as u8 as isize);
        }
    }

    /// EELobbySetGameOptions: the game's options (map, size, resources, epochs, variant, difficulty, speed, limits,
    /// flags) to the room.
    fn set_game_options(&self, options: isize, game: isize) {
        let field = |f: F| self.op2(Op::OptionsField, options, f as isize);
        let set = |o: isize, v: isize| {
            self.game(game, GC::SetOption, o, v as u32 as isize);
        };
        set(2, field(F::MapTypeIndex));
        set(1, field(F::MapSize));
        set(3, field(F::Resources));
        set(4, field(F::EpochStart));
        set(5, field(F::EpochEnd));
        set(6, field(F::Variant).wrapping_sub(1));
        set(7, field(F::Difficulty));
        let speed = field(F::GameSpeed) as i32;
        if (0..=3).contains(&speed) {
            set(8, speed as isize);
        }
        set(9, field(F::UnitLimit));
        set(10, field(F::WondersForVictory));
        set(11, (field(F::RevealMap) != 0) as isize);
        set(12, (field(F::AllowCustomCivs) != 0) as isize);
        set(13, (field(F::LockTeams) != 0) as isize);
        set(14, (field(F::LockSpeed) != 0) as isize);
        set(15, (field(F::Victory) != 0) as isize);
    }

    // ---- EELobbyInterface

    /// EELobbyFillGameOptions: the game's options from the lobby defaults and the room's settings, then the players.
    fn fill_game_options(&self, my_player: isize) {
        let game = self.op1(Op::MyGame, 0);
        if game == 0 {
            return;
        }
        self.op1(Op::OptionsBegin, 0);
        let set = |f: F, v: isize| {
            self.op2(Op::OptionSet, f as isize, v);
        };
        match self.option(game, 0) {
            0 => set(F::LoadType, 0),
            1 => set(F::LoadType, 2),
            2 => set(F::LoadType, 1),
            _ => {}
        }
        let size = self.option(game, 1);
        if (0..=5).contains(&size) {
            set(F::MapSize, size as isize);
        }
        if self.game(game, GC::HasGameFile, 0, 0) != 0 {
            let name = self.game(game, GC::GetGameFileName, 0, 0);
            self.op1(Op::OptionMapTypeName, name);
        } else {
            self.op1(Op::OptionMapTypeGenerator, self.option(game, 2) as isize);
        }
        set(F::Resources, self.option(game, 3) as isize);
        set(F::EpochStart, self.option(game, 4) as isize);
        set(F::EpochEnd, self.option(game, 5) as isize);
        set(F::Variant, self.option(game, 6).wrapping_add(1) as isize);
        set(F::Difficulty, self.option(game, 7) as isize);
        let speed = self.option(game, 8);
        if (0..=3).contains(&speed) {
            set(F::GameSpeed, speed as isize);
        }
        set(F::UnitLimit, self.option(game, 9) as isize);
        set(F::WondersForVictory, self.option(game, 10) as isize);
        set(F::RevealMap, (self.option(game, 11) != 0) as isize);
        set(F::AllowCustomCivs, (self.option(game, 12) != 0) as isize);
        set(F::LockTeams, (self.option(game, 13) != 0) as isize);
        set(F::LockSpeed, (self.option(game, 14) != 0) as isize);
        set(F::Victory, (self.option(game, 15) != 0) as isize);
        self.fill_players(my_player);
        self.op1(Op::OptionsEnd, 0);
    }

    /// EELobbyFillPlayers: the sixteen game players from the room's slots; the local one copied out.
    fn fill_players(&self, my_player: isize) {
        let game = self.op1(Op::MyGame, 0);
        if game == 0 {
            return;
        }
        let random = self.game(game, GC::HasGameFile, 0, 0) != 0;
        for i in 0..16 {
            self.op1(Op::PlayerNew, 0);
            // GetPlayerSlot: NULL past the eight slots
            self.slot_to_player(game, if i < 8 { Some(i) } else { None });
            self.op2(Op::PlayerSet, F::Slot as isize, i);
            let local = self.game(game, GC::GetMySlot, 0, 0) as i32 == i as i32;
            self.op2(Op::PlayerSet, F::IsLocal as isize, local as isize);
            if local {
                self.op1(Op::PlayerCopyTo, my_player);
            }
            if random {
                let t = self.op1(Op::PlayerType, 0);
                self.op2(Op::PlayerSet, F::LoadedType as isize, t);
            }
            self.op1(Op::PlayerCommit, i);
        }
    }

    /// EELobbySlotToPlayer: a slot as a game player (computer, human or observer; open, closed and none type 4).
    fn slot_to_player(&self, game: isize, slot: Option<isize>) {
        let set = |f: F, v: isize| {
            self.op2(Op::PlayerSet, f as isize, v);
        };
        let Some(s) = slot else {
            set(F::Type, 4);
            return;
        };
        let opt = |o: isize| self.game(game, GC::SlotRawOption, s, o);
        match opt(0) {
            0 | 2 => {
                set(F::Type, 4);
                return;
            }
            1 => set(F::Type, 0),
            3 => set(F::Type, if opt(4) != 0 { 2 } else { 1 }),
            _ => {}
        }
        if opt(0) == 3 {
            self.op1(Op::PlayerSetName, self.game(game, GC::SlotGetName, s, 0));
        }
        set(F::IsReady, 0);
        set(F::B36, 0);
        if self.op1(Op::PlayerType, 0) == 1 {
            set(F::Color, opt(2));
        }
        if self.op1(Op::PlayerType, 0) != 2 {
            set(F::Team, opt(1));
            set(F::StartingCitizens, opt(3));
        }
    }

    /// EELobbySyncNetworkAdapter: the adapter is the local host's address's one-based place (0 not found).
    fn sync_network_adapter(&self) {
        let mut index = 0isize;
        let host = self.op1(Op::LocalHost, 0) as i32;
        if host != 0 {
            let list = self.op1(Op::AddressesGet, 0);
            let n = self.op1(Op::AddressesCount, list);
            for k in 0..n {
                if self.op2(Op::AddressHandle, list, k) as i32 == host {
                    index = k + 1;
                    break;
                }
            }
            self.op1(Op::AddressesFree, list);
        }
        self.op1(Op::SetNetworkAdapter, index);
    }

    /// EELobbyRunLoop: the lobby runs until a hosted or joined game connects (the game screen shows) or it is left.
    fn run_loop(&self) {
        self.run_loop_then(Box::new(|| {}));
    }

    /// EELobbyRunLoop, `finished` run once the run is over. In the game the lobby is driven from the game's pump
    /// (P3-6 step 3): this returns at once, the lobby's loop and the launch's connect dialog begun
    /// ([`EeWonEeGlue::drive_run`]); the action that opened the lobby has returned with its locks, so the driven run
    /// neither gives them back nor takes them again. A driver's world runs the loop as it ran.
    fn run_loop_then(&self, finished: Box<dyn FnOnce() + Send>) {
        if self.closing.load(Ordering::Relaxed) {
            return finished();
        }
        self.closing.store(true, Ordering::Relaxed);
        #[cfg(test)]
        if !self.game.load(Ordering::Relaxed) {
            self.op1(Op::LocksRelease, 0);
            return self.drive_run(Box::new(move || {
                GLUE.op1(Op::LocksRetake, 0);
                finished();
            }));
        }
        self.drive_run(finished);
    }

    /// One driven run of the lobby (`LobbyRun` begun: `lobbyrun::begin_game_run`), [`EeWonEeGlue::run_ended`] at
    /// its end.
    fn drive_run(&self, finished: Box<dyn FnOnce() + Send>) {
        // The recorded host supplies the dispatch result immediately. Both paths
        // exercise the same launch, retry, suspend and shutdown continuations.
        #[cfg(test)]
        if !self.game.load(Ordering::Relaxed) {
            return self.run_ended(self.op1(Op::LobbyRun, 0) as i32, finished);
        }
        crate::lobbyrun::begin_game_run(Box::new(move |result| GLUE.run_ended(result as i32, finished)));
    }

    /// EELobbyRunLoop's turn after a driven run's `result`: a hosted (2) or joined (1) game's connect dialog, the
    /// game screen once everyone connected (else the lobby runs again); otherwise the lobby shut down (3: the
    /// update run).
    fn run_ended(&self, result: i32, finished: Box<dyn FnOnce() + Send>) {
        match result {
            2 => self.begin_connect_dialog(Self::launch(true, finished)),
            1 => {
                self.op1(Op::JoinGame, 0);
                self.begin_connect_dialog(Self::launch(false, finished));
            }
            _ => {
                self.shutdown();
                if result == 3 {
                    self.op1(Op::SierraUpdate, 0);
                }
                self.run_over(finished);
            }
        }
    }

    /// The launch after the connect dialog: with every player connected the game screen (a hosted game started
    /// first) and the run over; else the lobby runs again.
    fn launch(hosted: bool, finished: Box<dyn FnOnce() + Send>) -> Box<dyn FnOnce(bool) + Send> {
        Box::new(move |connected| {
            if !connected {
                GLUE.op1(Op::DeleteCommunications, 0);
                return GLUE.drive_run(finished);
            }
            if hosted {
                GLUE.op1(Op::PostStartHostedGame, 0);
            }
            crate::gameprv::expect_game_return();
            GLUE.op1(Op::LobbySuspend, 0);
            GLUE.op1(Op::Hide, 0);
            GLUE.run_over(finished);
        })
    }

    /// EELobbyRunLoop's end: the flags cleared, `finished` run.
    fn run_over(&self, finished: Box<dyn FnOnce() + Send>) {
        self.game_done.store(false, Ordering::Relaxed);
        self.closing.store(false, Ordering::Relaxed);
        finished();
    }

    /// EELobbyReturnFromGame: the open lobby back after a game (a dissolved game reported), run again.
    fn return_from_game(&self) {
        if self.op1(Op::IsLobbyOpen, 0) == 0 {
            return;
        }
        self.op1(Op::Show, 0);
        self.op1(Op::LobbyResume, 0);
        if self.game_done.load(Ordering::Relaxed) {
            self.op1(Op::BoxDissolved, 0);
        }
        self.run_loop();
    }

    /// One inward call.
    pub fn call(&self, call: EeWonEeGlueCall, a: isize, b: isize, c: isize) -> isize {
        use EeWonEeGlueCall as C;
        match call {
            C::Init => self.init(),
            C::Shutdown => self.shutdown(),
            C::FileTransferPort => return self.file_transfer_port(),
            C::SetSlotConnected => {
                #[cfg(feature = "test_profile")]
                if let Some(held) = self.connect_hold.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                    held.push((a as u8, b != 0));
                    return 0;
                }
                crate::lanview::connect::set_connected(a as u8, b != 0);
            }
            C::CancelConnectDialog => {
                crate::lanview::connect::host_aborted();
            }
            C::PostConnectStatus => {
                crate::lobbyqueue::post(Box::new(move || {
                    GLUE.call(C::SendConnectStatus, (a != 0) as isize, 0, 0);
                }));
            }
            C::SendConnectStatus => {
                let game = self.op1(Op::MyGame, 0);
                if game != 0 {
                    self.game(game, GC::SendConnectStatus, (a != 0) as isize, 0);
                }
            }
            C::IsConnectDialogRunning => {
                return isize::from(crate::lanview::connect::running());
            }
            C::SavedGameInfo => {
                let s = self.op1(Op::SaveNew, a);
                let ok = self.saved_game_info(s, b as *mut u32, c as *mut u32);
                self.op1(Op::SaveFree, s);
                return ok as isize;
            }
            C::LoadSavedGame => return self.load_saved_game(a) as isize,
            C::SetDefaultGameOptions => {
                let options = self.op1(Op::DefaultOptions, 0);
                self.set_game_options(options, a);
            }
            C::FillGameOptions => self.fill_game_options(a),
            C::SyncNetworkAdapter => self.sync_network_adapter(),
            C::RunLoop => self.run_loop(),
            C::ReturnFromGame => self.return_from_game(),
            // `new EEALobbyAction(a)`, `gUserInterface->PostAction(it)`, `it->Dereference()`
            C::PostAction => {
                let action = self.op1(Op::ActionNew, a);
                self.op1(Op::UiPostAction, action);
                self.op1(Op::ActionDereference, action);
            }
            C::SetQuitFlag => {
                if self.op1(Op::IsShown, 0) == 0 {
                    self.game_done.store(true, Ordering::Relaxed);
                }
            }
            C::Field => {
                return match a {
                    2 => self.closing.load(Ordering::Relaxed) as isize,
                    3 => self.game_done.load(Ordering::Relaxed) as isize,
                    _ => 0,
                }
            }
            C::Open => self.window_open(),
            C::Show => self.window_show(),
            C::Hide => self.window_hide(),
            C::Close => self.window_close(),
            C::HostGame => return self.host_game() as isize,
            C::JoinGame => self.join_game(),
            C::StartHostedGame => self.start_hosted_game(),
            C::RunSierraUpdate => self.run_sierra_update(),
            C::LocalAddress => return self.local_address(a, b),
            C::Reset => {
                window::reset();
                self.closing.store(false, Ordering::Relaxed);
                self.game_done.store(false, Ordering::Relaxed);
            }
        }
        0
    }

    /// EELobbyGetSavedGameInfo: the file's length and its header's checksum, each written where the original
    /// wrote it; false when the file or its header cannot be read.
    fn saved_game_info(&self, s: isize, length: *mut u32, checksum: *mut u32) -> bool {
        if self.op1(Op::SaveOpen, s) == 0 {
            return false;
        }
        let l = self.op1(Op::SaveLength, s) as u32;
        // SAFETY: the caller's outputs (the call's contract)
        unsafe { *length = l };
        self.op1(Op::SaveClose, s);
        if self.op1(Op::SaveLoadHeader, s) == 0 {
            return false;
        }
        let c = self.op1(Op::SaveChecksum, s) as u32;
        // SAFETY: as above
        unsafe { *checksum = c };
        true
    }
}

/// The lobby's timeouts (EELobbyTimeouts.cpp: one global at 0x9659d8, 0x5c bytes, that no code read; its
/// constructor's defaults, its names inferred): three counts and times, a flag set to 1; its two vectors, its name and
/// its other fields started empty or 0.
// no code read the original global either
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct EeLobbyTimeouts {
    /// +0x00
    pub l00: i32,
    /// +0x04
    pub l04: i32,
    /// +0x08
    pub l08: i32,
    /// +0x1c
    pub s1c: i16,
    /// +0x30
    pub l30: i32,
    /// +0x44
    pub b44: bool,
    /// +0x58
    pub l58: i32,
}

/// EELobbyTimeouts' constructor's values (0x69d022).
#[allow(dead_code)]
pub(crate) const TIMEOUTS: EeLobbyTimeouts =
    EeLobbyTimeouts { l00: 3, l04: 2000, l08: 45000, s1c: 1, l30: 0, b44: false, l58: 0 };

/// The LAN picker passes a native path directly to the existing saved game checks.
pub(crate) fn load_saved_game(path: &std::ffi::CStr) -> bool {
    GLUE.load_saved_game(path.as_ptr() as isize)
}

/// Sets the glue's host (tests).
#[cfg(test)]
pub(crate) fn ee_won_eeglue_set_host(host: EeWonEeGlueHostFn) {
    GLUE.host.store(host.map_or(0, |f| f as usize), Ordering::Relaxed);
    GLUE.game.store(false, Ordering::Relaxed);
}

/// Sets the game's host (EELobbyGlueHost.cpp): its multi-statement ops are
/// answered by gluesplit.rs over the host's one-statement ops.
pub fn ee_won_eeglue_set_game_host(host: EeWonEeGlueHostFn) {
    GLUE.host.store(host.map_or(0, |f| f as usize), Ordering::Relaxed);
    GLUE.game.store(true, Ordering::Relaxed);
}

/// One inward call (`EeWonEeGlueCall`).
///
/// # Safety
/// The call's pointer arguments as documented.
pub unsafe fn ee_won_eeglue_call(call: EeWonEeGlueCall, a: isize, b: isize, c: isize) -> isize {
    GLUE.call(call, a, b, c)
}

#[cfg(test)]
#[path = "eeglue_tests.rs"]
mod tests;

#[path = "eewindow.rs"]
mod window;

#[path = "eegamefn.rs"]
mod gamefn;
