//! The lobby's private state (WONLobbyPrv.cpp, R6 WON round 33): WONLobbyPrv's constructor, Init (WONLobby.cfg,
//! _LobbyMaster.cfg over the resource table, the logic objects' init, the product ids), Destroy and InitAuth, and
//! the resource table's 46 allocators (GetLobbyResourceConfigTable), in Rust over one-statement C++ ops (`PrvHost`
//! in WONLobbyPrv.cpp), in the original's order. The members stay the C++ object's; Init's locals (the parser, the
//! component config, the resource table, the defines' iterator, the CRC) are the host's statics, made and released
//! where the locals were made and went out of scope (in the original's reverse order).
//!
//! A C++ exception never unwinds through this code: the ops that could throw (the file open and parses, the logic
//! objects' init) run under WONLobbyGuard.h's `WonGuard` and answer `EE_WON_LOBBY_THROWN`; Init then releases its
//! locals as the unwinding did and answers it too, and the C++ entry rethrows the exception (`WonRethrow`).
//!
//! Reach: the LAN game constructs, inits and destroys the lobby and sets its auth; Init's failure branches (a
//! missing or broken WONLobby.cfg or _LobbyMaster.cfg, a logic's config error, an exception) run only in
//! won_lobby33_test's golden cases.

/// The host: `(prv, op, a) -> result`.
pub type EeWonLobbyPrvHostFn = Option<fn(prv: *mut core::ffi::c_void, op: EeWonLobbyPrvOp, a: isize) -> isize>;

/// The host's ops: each one C++ statement.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyPrvOp {
    /// `p->mInitError = GetEmptyGUIStringData()`.
    InitErrorClear = 1,
    /// `sPrvParser = new ConfigParser`.
    ParserNew,
    /// `sPrvParser->SetWarningsAsErrors(true)`.
    ParserWarningsAsErrors,
    /// `return WonGuard([&] { return sPrvParser->OpenFile(WONAPICore::GetDefaultFileDirectory() + LobbyConfig::mDefaultFileName); });`.
    ParserOpenDefault,
    /// `p->mInitError = GUIString("Couldn't find " + LobbyConfig::mDefaultFileName)`.
    ErrorNotFound,
    /// `return WonGuard([&] { return p->mConfig->ParseTopLevel(*sPrvParser, NULL); });`.
    ParseTopLevel,
    /// `p->mInitError = GUIString(LobbyConfig::mDefaultFileName + " error: ")`.
    ErrorParseHead,
    /// `p->mInitError.append(GUIString(sPrvParser->GetAbortReason()))`.
    ErrorParseReason,
    /// `sPrvComponentConfig = new ContainerConfig`.
    ComponentConfigNew,
    /// `p->mLobbyContainer = new LobbyContainer`.
    LobbyContainerNew,
    /// `ComponentConfig::SetResourceFolder(WONAPICore::GetDefaultFileDirectory() + PrvText(a))` (the config's resource
    /// directory: `a` its bytes and length).
    SetResourceFolder,
    /// `sPrvParser->AddDefine(PrvText(a), PrvText(a + 2 words), false)` (a config define: its name's and value's
    /// bytes and lengths).
    DefineAdd,
    /// `return WonGuard([&] { return sPrvComponentConfig->ReadConfig_Unsafe(p->mLobbyContainer.get(), "_LobbyMaster.cfg", sPrvTable.get(), sPrvParser); });`.
    ReadMaster,
    /// `p->mInitError = sPrvComponentConfig->mConfigError`.
    ErrorFromConfig,
    /// `return WonGuard([&] { p->mLogicMgr.Init(sPrvComponentConfig.get()); return 1; });` (a config error the
    /// init error: [`config_try`]).
    LogicMgrInit,
    /// `return WonGuard([&] { reinterpret_cast<void (*)(ComponentConfig*)>(a)(sPrvComponentConfig.get()); return 1; });`.
    InitFuncRun,
    /// `p->mChatCommandParser->InitCommands()`.
    ChatParserInitCommands,
    /// `sPrvTable = NULL`.
    ResDone,
    /// `sPrvComponentConfig = NULL`.
    ComponentConfigDone,
    /// `delete sPrvParser`.
    ParserFree,
    /// `p->mLogicMgr.Kill()`.
    LogicMgrKill,
    /// `p->mUDPManager.get() != NULL`.
    UdpIs,
    /// `p->mUDPManager->Close()`.
    UdpClose,
    /// `p->mUDPManager = NULL`.
    UdpClear,
    /// `p->mAuthContext.get() != NULL`.
    AuthIs,
    /// `p->mAuthContext->Kill()`.
    AuthKill,
    /// `p->mAuthContext = NULL`.
    AuthClear,
    /// `p->mLoginCommunity = *reinterpret_cast<const std::wstring*>(a)`.
    CommunitySet,
    /// `p->mAuthContext->SetCommunity(p->mLoginCommunity)`.
    AuthSetCommunity,
    /// `p->mCDKey.SetProductString(PrvText(a))` (the config's product name: `a` its bytes and length).
    CdKeySetProduct,
    /// `p->mCDKey.LoadFromRegistry()`.
    CdKeyLoad,
    /// `p->mAuthContext->SetCDKey(p->mLoginCommunity, p->mCDKey)`.
    AuthSetCdKey,
    /// `p->mCurGameType = (LobbyGameType)0`.
    CurGameTypeClear,
    /// `p->mSysTOUPath = WONAPICore::GetDefaultFileDirectory() + "_wonsystou_m.txt"`.
    SysTouPath,
    /// `p->mGameTOUPath = WONAPICore::GetDefaultFileDirectory() + "_wongametou_m.txt"`.
    GameTouPath,
    /// `p->mConfig = new LobbyConfig` (the game's: EELobbyConfig folded in, R6 WON lobby and network round 39); its
    /// record (lobbyconf.rs), the lobby's from then on.
    ConfigNew,
    /// `p->mPersistentData = new LobbyPersistentData`.
    PersistentDataNew,
    /// `p->mChatCommandParser = new ChatCommandParser`.
    ChatParserNew,
    /// `p->mUDPManager = new UDPManager`.
    UdpNew,
    /// `p->mAccountServers = new ServerContext`: the context's `RefCount*`.
    AccountServersNew,
    /// `p->mAuthServers = new ServerContext`: the context's `RefCount*`.
    AuthServersNew,
    /// `p->mDirServers = new ServerContext`: the context's `RefCount*`.
    DirServersNew,
    /// `p->mRoomDirServers = new ServerContext`: the context's `RefCount*`.
    RoomDirServersNew,
    /// `p->mFirewallDetectServers = new ServerContext`: the context's `RefCount*`.
    FirewallServersNew,
    /// `p->mPatchServers = new ServerContext`: the context's `RefCount*`.
    PatchServersNew,
    /// `p->mAuthContext = new AuthContext`.
    AuthContextNew,
    /// `p->mAuthContext->SetServerContext(p->mAuthServers.get())`.
    AuthSetServers,
    /// `p->mAccountLogic = new AccountLogic` (this op and the six after it: the game's host answers the new logic's
    /// `mRust`, which [`logic`] gives the game layers; a driver's 0).
    AccountLogicNew,
    /// `p->mDialogLogic = new DialogLogic`.
    DialogLogicNew,
    /// `p->mInitLogic = new InitLogic`.
    InitLogicNew,
    /// `p->mRoutingLogic = new RoutingLogic`.
    RoutingLogicNew,
    /// `p->mStagingLogic = new StagingLogic`.
    StagingLogicNew,
    /// `p->mLanLogic = new LanLogic`.
    LanLogicNew,
    /// `p->mPingLogic = new PingLogic`.
    PingLogicNew,
    /// `p->mLogicMgr.AddLogic(p->mAccountLogic.get())`.
    AddAccountLogic,
    /// `p->mLogicMgr.AddLogic(p->mDialogLogic.get())`.
    AddDialogLogic,
    /// `p->mLogicMgr.AddLogic(p->mStagingLogic.get())`.
    AddStagingLogic,
    /// `p->mLogicMgr.AddLogic(p->mInitLogic.get())`.
    AddInitLogic,
    /// `p->mLogicMgr.AddLogic(p->mLanLogic.get())`.
    AddLanLogic,
    /// `p->mLogicMgr.AddLogic(p->mRoutingLogic.get())`.
    AddRoutingLogic,
    /// `p->mLogicMgr.AddLogic(p->mPingLogic.get())`.
    AddPingLogic,
    /// `sPrvTable = LobbyResource_Init(reinterpret_cast<ResourceConfigTable*>(a))`.
    ResInit,
    /// `WONGUIConfig_Init(sPrvTable.get())`.
    ResGuiInit,
    /// `sPrvTable->AddAllocator("BrowserComponent",NewConfigOf<EeWonCfgKind::Browser>,NewComponentOf<BrowserComponent>)`.
    AllocBrowserComponent,
    /// `sPrvTable->AddAllocator("ChatCtrl",NewConfigOf<EeWonCfgKind::LobbyChat>,NewComponentOf<ChatCtrl>)`.
    AllocChatCtrl,
    /// `sPrvTable->AddAllocator("CreateAccountCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::CreateAccount>)`.
    AllocCreateAccountCtrl,
    /// `sPrvTable->AddAllocator("DirectConnectCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::DirectConnect>)`.
    AllocDirectConnectCtrl,
    /// `sPrvTable->AddAllocator("FriendsListCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::Friends>)`.
    AllocFriendsListCtrl,
    /// `sPrvTable->AddAllocator("GameBrowserCtrl",NewConfigOf<EeWonCfgKind::LobbyGameBrowser>,NewComponentOf<GameBrowserCtrl>)`.
    AllocGameBrowserCtrl,
    /// `sPrvTable->AddAllocator("GameStagingCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::Staging>)`.
    AllocGameStagingCtrl,
    /// `sPrvTable->AddAllocator("GameUserListCtrl",NewConfigOf<EeWonCfgKind::LobbyGameUserList>,CtlFactory<Ck::UserList>)`.
    AllocGameUserListCtrl,
    /// `sPrvTable->AddAllocator("InitFailedCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::InitFailed>)`.
    AllocInitFailedCtrl,
    /// `sPrvTable->AddAllocator("InternetOptionsCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::NetOptions>)`.
    AllocInternetOptionsCtrl,
    /// `sPrvTable->AddAllocator("InternetScreen",NewConfigOf<ContainerConfig>,ScreenFactory<false>)`.
    AllocInternetScreen,
    /// `sPrvTable->AddAllocator("LanOptionsCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::LanOptions>)`.
    AllocLanOptionsCtrl,
    /// `sPrvTable->AddAllocator("LanScreen",NewConfigOf<ContainerConfig>,ScreenFactory<true>)`.
    AllocLanScreen,
    /// `sPrvTable->AddAllocator("LoginCtrl",NewConfigOf<EeWonCfgKind::Dialog>,DlgCtlFactory<Ck::Login>)`.
    AllocLoginCtrl,
    /// `sPrvTable->AddAllocator("LoginHelpCtrl",NewConfigOf<ContainerConfig>,NewComponentOf<LoginHelpCtrl>)`.
    AllocLoginHelpCtrl,
    /// `sPrvTable->AddAllocator("LoginScreen",NewConfigOf<ContainerConfig>,NewComponentOf<LoginScreen>)`.
    AllocLoginScreen,
    /// `sPrvTable->AddAllocator("LoginStatusCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::LoginStatus>)`.
    AllocLoginStatusCtrl,
    /// `sPrvTable->AddAllocator("LostPasswordCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::LostPassword>)`.
    AllocLostPasswordCtrl,
    /// `sPrvTable->AddAllocator("LostUserNameCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::LostUserName>)`.
    AllocLostUserNameCtrl,
    /// `sPrvTable->AddAllocator("MOTDCtrl",NewConfigOf<ContainerConfig>,NewComponentOf<MOTDCtrl>)`.
    AllocMOTDCtrl,
    /// `sPrvTable->AddAllocator("QuickPlayCtrl",NewConfigOf<EeWonCfgKind::Dialog>,DlgCtlFactory<Ck::QuickPlay>)`.
    AllocQuickPlayCtrl,
    /// `sPrvTable->AddAllocator("RoomCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::Room>)`.
    AllocRoomCtrl,
    /// `sPrvTable->AddAllocator("RoomLabelCtrl",NewConfigOf<EeWonCfgKind::LobbyRoomLabel>,NewComponentOf<RoomLabelCtrl>)`.
    AllocRoomLabelCtrl,
    /// `sPrvTable->AddAllocator("ServerListCtrl",NewConfigOf<EeWonCfgKind::LobbyServerList>,NewComponentOf<ServerListCtrl>)`.
    AllocServerListCtrl,
    /// `sPrvTable->AddAllocator("UpdateAccountCtrl",NewConfigOf<ContainerConfig>,CtlFactory<Ck::UpdateAccount>)`.
    AllocUpdateAccountCtrl,
    /// `sPrvTable->AddAllocator("UserListCtrl",NewConfigOf<EeWonCfgKind::LobbyUserList>,CtlFactory<Ck::Users>)`.
    AllocUserListCtrl,
    /// `sPrvTable->AddAllocator("AddFriendDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::AddFriend>)`.
    AllocAddFriendDialog,
    /// `sPrvTable->AddAllocator("AdminActionDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::AdminAction>)`.
    AllocAdminActionDialog,
    /// `sPrvTable->AddAllocator("BadUserDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::BadUser>)`.
    AllocBadUserDialog,
    /// `sPrvTable->AddAllocator("ChooseNetworkAdapterDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::ChooseAdapter>)`.
    AllocChooseNetworkAdapterDialog,
    /// `sPrvTable->AddAllocator("CreditsDialog",NewConfigOf<EeWonCfgKind::LobbyCredits>,NewLobbyDialog<EeWonLobbyDlgKind::Credits>)`.
    AllocCreditsDialog,
    /// `sPrvTable->AddAllocator("CreateGameDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::CreateGame>)`.
    AllocCreateGameDialog,
    /// `sPrvTable->AddAllocator("CreateRoomDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::CreateRoom>)`.
    AllocCreateRoomDialog,
    /// `sPrvTable->AddAllocator("DirectConnectDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::DirectConnect>)`.
    AllocDirectConnectDialog,
    /// `sPrvTable->AddAllocator("LanNameDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::LanName>)`.
    AllocLanNameDialog,
    /// `sPrvTable->AddAllocator("LanPortDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::LanPort>)`.
    AllocLanPortDialog,
    /// `sPrvTable->AddAllocator("OkCancelDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::OkCancel>)`.
    AllocOkCancelDialog,
    /// `sPrvTable->AddAllocator("PasswordDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::Password>)`.
    AllocPasswordDialog,
    /// `sPrvTable->AddAllocator("RoomDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::Room>)`.
    AllocRoomDialog,
    /// `sPrvTable->AddAllocator("StatusDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::Status>)`.
    AllocStatusDialog,
    /// `sPrvTable->AddAllocator("TOUDialog",NewConfigOf<EeWonCfgKind::Dialog>,NewLobbyDialog<EeWonLobbyDlgKind::Tou>)`.
    AllocTOUDialog,
    /// `sPrvTable->AddAllocator("CrossPromotionButton",NewConfigOf<EeWonCfgKind::LobbyCrossPromotion>,NewComponentOf<CrossPromotionButton>)`.
    AllocCrossPromotionButton,
    /// `sPrvTable->AddAllocator("ImageTextButton",NewConfigOf<EeWonCfgKind::LobbyImageText>,NewComponentOf<ImageTextButton>)`.
    AllocImageTextButton,
    /// `sPrvTable->AddAllocator("MaxSplitterButton",NewConfigOf<EeWonCfgKind::MsArrowButton>,NewShellOf<EeWonShellKind::MaxSplitterButton,Direction_Up>)`.
    AllocMaxSplitterButton,
    /// `sPrvTable->AddAllocator("GameOptionsCtrl",NewConfigOf<ContainerConfig>,NewComponentOf<Container>)`.
    AllocGameOptionsCtrl,
    /// `sPrvTable->AddAllocator("PlayerOptionsCtrl",NewConfigOf<ContainerConfig>,NewComponentOf<Container>)`.
    AllocPlayerOptionsCtrl,
    /// `p->mInitError = GUIString(PrvText(a))` (a config error's text: its bytes and length; R6 WON round 54).
    InitErrorSet,
}

/// The calls in.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyPrvCall {
    /// `WONLobbyPrv::WONLobbyPrv()`'s body.
    Construct = 1,
    /// `Init(a, b)`: true, false, or `EE_WON_LOBBY_THROWN`.
    Init,
    /// `Destroy()`.
    Destroy,
    /// `InitAuth(*(std::wstring*)a, (const char*)b)`.
    InitAuth,
}

use ee_won_net::ipobj::EeWonIpAddr;
use std::ffi::c_void;
use std::sync::Mutex;
use EeWonLobbyPrvOp as Op;

// ---- WONLobbyPrv's plain members (R6 WON lobby and network round 38: the Rust's; the C++ object keeps its objects)

/// A plain member of the lobby's private state.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyPrvField {
    /// `mVersionStatus` (+0x70; `WS_None` 100004 from the constructor, and without a lobby).
    VersionStatus = 1,
    /// `mSysTOUTime` (+0xbc).
    SysTouTime,
    /// `mGameTOUTime` (+0xc0).
    GameTouTime,
    /// `mLobbyPort` (+0xb8; 8888 from the constructor, the config's from Init, the bound port after the UDP bind).
    LobbyPort,
    /// `mBehindFirewall` (+0xc4; a write also marks the firewall test done, as LobbySetBehindFirewall did).
    BehindFirewall,
    /// `mFirewallTestDone` (+0xc5).
    FirewallTestDone,
    /// `mProductId` (+0xb4).
    ProductId,
    /// `mLanProductId` (+0xb6; stamped on the game listings).
    LanProductId,
    /// `mHasSetHashFileList` (+0xa4; the login's file hashes were given, GetLobbyAuthContext's once: R6 WON round 39).
    HashFilesSet,
    /// `mLobbyStatus` (+0x4c; LobbyRun's result, LobbyExit's status; 0 from the constructor: R6 WON lobby/net 40).
    LobbyStatus,
    /// `mRunMode` (+0x50; 1 from the constructor and LobbyRun).
    RunMode,
    /// `mSuspended` (+0x54; LobbySuspend's, cleared by LobbyRun, LobbyResume and LobbyStart).
    Suspended,
}

/// The members of the lobby `owner` (the WONLobbyPrv they belong to). None: no lobby, when every read answers what
/// the original's `gLobbyData == NULL` branch did and every write does nothing.
struct Vals {
    owner: usize,
    version_status: i32,
    sys_tou: i64,
    game_tou: i64,
    lobby_port: u16,
    behind_firewall: bool,
    firewall_test_done: bool,
    product_id: u16,
    lan_product_id: u16,
    /// `mPublicAddr` (+0xe8: the address seen from outside)
    public_addr: EeWonIpAddr,
    hash_files_set: bool,
    /// `mHashFileList` (+0xa8: the files the CRC check hashes; none: the running executable)
    hash_files: Vec<Vec<u8>>,
    /// `mLobbyStatus`, `mRunMode`, `mSuspended` (the run state, lobbyrun.rs)
    status: i32,
    run_mode: i32,
    suspended: bool,
    /// The logics' Rust objects, in [`Logic`]'s order (the game's host answers each `*LogicNew` op with its
    /// `mRust`; the drivers' 0: none, their hosts answer the logics' calls)
    logics: [usize; 7],
    /// `mChatCommandParser`, `mUDPManager` (the game's host answers their `*New` ops with them; the drivers' 0;
    /// the manager cleared by the destructor's `UdpClear`)
    parser: usize,
    udp: usize,
    /// The server contexts' `RefCount*`s, in [`Servers`]'s order (the game's host answers each `*ServersNew` op
    /// with its new context; the drivers' 0)
    servers: [usize; 6],
}

/// The lobby's server contexts (WONLobbyPrv's mAccountServers .. mPatchServers, in the `*ServersNew` ops' order).
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Servers {
    Account,
    Auth,
    Dir,
    RoomDir,
    Firewall,
    Patch,
}

/// `LobbyGetXServers()`: the context's `RefCount*`, borrowed (None without the game's lobby: the host's).
pub(crate) fn servers(s: Servers) -> Option<*mut c_void> {
    let p = vals().as_ref().map_or(0, |v| v.servers[s as usize]);
    (p != 0).then_some(p as *mut c_void)
}

/// The lobby's logics (WONLobbyPrv's mAccountLogic .. mPingLogic, in the `*LogicNew` ops' order).
// (every kind is a row of the table, in order, whether or not a game layer reads it yet)
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Logic {
    Account,
    Dialog,
    Init,
    Routing,
    Staging,
    Lan,
    Ping,
}

/// Logic `l`'s Rust object (`gLobbyData->mXLogic->mRust`): the game's, while its lobby lives (None otherwise: the
/// caller leaves the op to its host).
pub(crate) fn logic(l: Logic) -> Option<*mut c_void> {
    let p = vals().as_ref().map_or(0, |v| v.logics[l as usize]);
    (p != 0).then_some(p as *mut c_void)
}

/// `gLobbyData->mDialogLogic->Call(call, a, b, c)` (None: the host's, as [`logic`]).
pub(crate) fn dlg_call(call: crate::dlglogic::EeWonDlgLogicCall, a: isize, b: isize, c: isize) -> Option<isize> {
    let p = logic(Logic::Dialog)?;
    Some(crate::dlglogic::ee_won_dlglogic_call(p.cast(), call, a, b, c, 0, 0))
}

/// `LobbyDoDialog(dialog)` driven from the game's pump (the lobby driver): inside the lobby's driven loop the
/// dialog is begun ([`dlg_begin`]); outside one (the launch's connect dialog, after the lobby's loop) a loop is begun
/// for it, the dialog's end exits it, and `on_end` runs with the dialog's result at the loop's end, once the window
/// manager is no longer driven for it.
pub(crate) fn dlg_begin_driven(dialog: isize, on_end: ee_won_gui::wmobj::DialogEnd) {
    use ee_won_gui::gamewin;
    if gamewin::driving() {
        return dlg_begin(dialog, on_end);
    }
    let result = std::sync::Arc::new(std::sync::Mutex::new(0));
    let read = std::sync::Arc::clone(&result);
    let loop_end: ee_won_gui::wmobj::DialogEnd =
        Box::new(move |_| on_end(*read.lock().unwrap_or_else(|e| e.into_inner())));
    if let Err(loop_end) = gamewin::begin_loop(loop_end) {
        // no manager (or no window): no dialog, as `LobbyDoDialog` without a lobby
        return loop_end(-1);
    }
    dlg_begin(
        dialog,
        Box::new(move |r| {
            *result.lock().unwrap_or_else(|e| e.into_inner()) = r;
            gamewin::exit_loop();
        }),
    );
}

/// The lobby's DialogLogic (None without a lobby).
pub(crate) fn dialog_logic() -> Option<std::sync::Arc<crate::dlglogic::EeWonDlgLogic>> {
    logic(Logic::Dialog).and_then(|p| crate::dlglogic::dlg_logic(p.addr()))
}

/// `LobbyDoDialog(dialog)` without its nested loop (`EeWonDlgLogic::begin_dialog`): `on_end` runs with the result
/// once the dialog has ended; without a lobby at once with -1 (`LobbyDoDialog`'s).
pub(crate) fn dlg_begin(dialog: isize, on_end: ee_won_gui::wmobj::DialogEnd) {
    match dialog_logic() {
        Some(d) => d.begin_dialog(dialog, on_end),
        None => on_end(-1),
    }
}

/// `ShowError` of the resource rows' strings without its nested loop (`EeWonDlgLogic::begin_error`): `then` runs
/// once the box has ended; without a lobby at once.
pub(crate) fn begin_error(title: isize, details: isize, then: Box<dyn FnOnce() + Send>) {
    let Some(d) = dialog_logic() else { return then() };
    let (t, s) = (crate::resource::string_slot(title as usize), crate::resource::string_slot(details as usize));
    d.begin_error(t, s, then);
}

/// `ShowOkCancel` of the resource rows' strings (with the error sound; `yes_no`: as ShowYesNo) without its nested
/// loop (`EeWonDlgLogic::begin_ok_cancel`): `then` gets the result once it has ended; without a lobby at once -1.
pub(crate) fn begin_ok_cancel(title: isize, details: isize, yes_no: bool, then: ee_won_gui::wmobj::DialogEnd) {
    let Some(d) = dialog_logic() else { return then(-1) };
    let (t, s) = (crate::resource::string_slot(title as usize), crate::resource::string_slot(details as usize));
    d.begin_ok_cancel(t, s, true, yes_no, then);
}

/// `gLobbyData->mDialogLogic->Call(RunOpWithStatus, op, &title, &details, mode, timeout)` with the resource rows'
/// strings (None: the host's).
pub(crate) fn run_with_status(op: isize, title: isize, details: isize, mode: isize, timeout: isize) -> Option<isize> {
    let p = logic(Logic::Dialog)?;
    let (t, d) = (crate::resource::string_slot(title as usize), crate::resource::string_slot(details as usize));
    crate::dlglogic::ee_won_dlglogic_call(
        p.cast(),
        crate::dlglogic::EeWonDlgLogicCall::RunOpWithStatus,
        op,
        t,
        d,
        mode,
        timeout,
    );
    Some(0)
}

/// `LobbyPersist()` for `persistobj.rs`: the game's `EeWonPersist*` (NULL without a lobby).
pub(crate) fn game_persist() -> Option<crate::persistobj::PersistRef> {
    crate::gameprv::game_persist()
}

/// `gLobbyData->mPingLogic` or `mInitLogic`'s `Call(call, a, b, c)` (None: the host's).
pub(crate) fn logic_call(l: Logic, call: crate::logics::EeWonLogicCall, a: isize, b: isize, c: isize) -> Option<isize> {
    let p = logic(l)?;
    let obj = crate::logicshell::made_logic(p)?;
    Some(obj.call(call, a, b, c))
}

/// `gLobbyData->mStagingLogic->Call(call, a, b, c)` (None: the host's).
pub(crate) fn staging_call(call: crate::stagingobj::EeWonStagingCall, a: isize, b: isize, c: isize) -> Option<isize> {
    let p = logic(Logic::Staging)?;
    Some(crate::stagingobj::ee_won_staging_call(p.cast(), call, a as *mut c_void, b as *mut c_void, c, 0))
}

/// `gLobbyData->mRoutingLogic->Call(call, a, b)` (None: the host's).
pub(crate) fn route_call(call: crate::routelogic::EeWonRouteLogicCall, a: isize, b: isize) -> Option<isize> {
    let p = logic(Logic::Routing)?;
    let obj = crate::logicshell::made_route(p)?;
    Some(obj.call(call, a, b))
}

/// `gLobbyData->mLanLogic->Call(call, 0, 0, c, 0)` (None: no lobby). The LAN logic's Rust object hangs on its
/// shell (`gameprv::lan_logic`), not on the logic's `mRust` slot.
pub(crate) fn lan_call(call: crate::lanobj::EeWonLanCall, c: isize) -> Option<isize> {
    let obj = crate::gameprv::lan_logic()?;
    Some(obj.call(call, core::ptr::null_mut(), core::ptr::null_mut(), c, 0))
}

/// `gLobbyData->mStagingLogic`'s Rust object (None: no lobby).
pub(crate) fn staging() -> Option<std::sync::Arc<crate::stagingobj::EeWonStaging>> {
    crate::stagingobj::staging_at(logic(Logic::Staging)? as usize)
}

/// The staging logic's slot `slot` (`GetMyLobbyGame()`: 0, `GetMyLobbyClient()`: 1; borrowed; None: the host's).
pub(crate) fn staging_slot(slot: i32) -> Option<isize> {
    let p = logic(Logic::Staging)?;
    let shell = crate::stagingobj::shell_of(p.cast());
    Some(crate::logicshell::slot(shell, slot) as isize)
}

/// `LobbyGetChatCommandParser()` (None: no lobby or a driver's, the host's).
pub(crate) fn chat_parser() -> Option<isize> {
    vals().as_ref().map(|v| v.parser as isize).filter(|&p| p != 0)
}

/// `LobbyGetUDPManager()` (None: as [`chat_parser`]; 0 once the lobby's destructor cleared it).
pub(crate) fn udp_manager() -> Option<isize> {
    vals().as_ref().filter(|v| v.parser != 0).map(|v| v.udp as isize)
}

/// `GetMyLobbyGame()`: the game we are in (None: the host's).
pub(crate) fn my_game() -> Option<isize> {
    staging_slot(0)
}

/// `GetMyLobbyClient()`: our own client in the current game (None: the host's).
pub(crate) fn my_client() -> Option<isize> {
    staging_slot(1)
}

/// `LobbyGetServerList()`: the routing logic's server list (None: the host's).
pub(crate) fn server_list() -> Option<isize> {
    let p = logic(Logic::Routing)?;
    Some(crate::logicshell::slot(p, 0) as isize)
}

/// The staging logic's slot `slot` for the game's C++ (`GetMyLobbyGame()`: 0, `GetMyLobbyClient()`: 1; null
/// without a lobby).
pub fn ee_won_lobbyprv_staging_slot(slot: i32) -> *mut c_void {
    staging_slot(slot).unwrap_or(0) as *mut c_void
}

impl Vals {
    /// The constructor's values (the time, flag and id members cleared, port 8888, `WS_None`).
    fn new(owner: usize) -> Vals {
        Vals {
            owner,
            version_status: 100004,
            sys_tou: 0,
            game_tou: 0,
            lobby_port: 8888,
            behind_firewall: false,
            firewall_test_done: false,
            product_id: 0,
            lan_product_id: 0,
            public_addr: EeWonIpAddr::default(),
            hash_files_set: false,
            hash_files: Vec::new(),
            status: 0,
            run_mode: 1,
            suspended: false,
            logics: [0; 7],
            parser: 0,
            udp: 0,
            servers: [0; 6],
        }
    }
}

static VALS: Mutex<Option<Vals>> = Mutex::new(None);

fn vals() -> std::sync::MutexGuard<'static, Option<Vals>> {
    VALS.lock().unwrap_or_else(|e| e.into_inner())
}

fn set(f: EeWonLobbyPrvField, v: i64) {
    ee_won_lobbyprv_set(f, v);
}

/// `LobbyIsBehindFirewall()` (`behind`) or `LobbyIsFirewallTestDone()`: 0 or 1 (the hosts' answers in the game).
pub(crate) fn firewall_flag(behind: bool) -> isize {
    use EeWonLobbyPrvField as F;
    (ee_won_lobbyprv_get(if behind { F::BehindFirewall } else { F::FirewallTestDone }) != 0) as isize
}

/// A member's value (without a lobby: `WS_None` for the version status, else 0).
pub(crate) fn ee_won_lobbyprv_get(f: EeWonLobbyPrvField) -> i64 {
    use EeWonLobbyPrvField as F;
    let g = vals();
    let Some(v) = g.as_ref() else {
        return if f == F::VersionStatus { 100004 } else { 0 };
    };
    match f {
        F::VersionStatus => v.version_status as i64,
        F::SysTouTime => v.sys_tou,
        F::GameTouTime => v.game_tou,
        F::LobbyPort => v.lobby_port as i64,
        F::BehindFirewall => v.behind_firewall as i64,
        F::FirewallTestDone => v.firewall_test_done as i64,
        F::ProductId => v.product_id as i64,
        F::LanProductId => v.lan_product_id as i64,
        F::HashFilesSet => v.hash_files_set as i64,
        F::LobbyStatus => v.status as i64,
        F::RunMode => v.run_mode as i64,
        F::Suspended => v.suspended as i64,
    }
}

/// A member set (nothing without a lobby).
pub(crate) fn ee_won_lobbyprv_set(f: EeWonLobbyPrvField, x: i64) {
    use EeWonLobbyPrvField as F;
    let mut g = vals();
    let Some(v) = g.as_mut() else { return };
    match f {
        F::VersionStatus => v.version_status = x as i32,
        F::SysTouTime => v.sys_tou = x,
        F::GameTouTime => v.game_tou = x,
        F::LobbyPort => v.lobby_port = x as u16,
        F::BehindFirewall => {
            v.behind_firewall = x != 0;
            v.firewall_test_done = true;
        }
        F::FirewallTestDone => v.firewall_test_done = x != 0,
        F::ProductId => v.product_id = x as u16,
        F::LanProductId => v.lan_product_id = x as u16,
        F::HashFilesSet => v.hash_files_set = x != 0,
        F::LobbyStatus => v.status = x as i32,
        F::RunMode => v.run_mode = x as i32,
        F::Suspended => v.suspended = x != 0,
    }
}

/// `mHashFileList`, each file NUL-ended (empty without a lobby).
#[cfg(test)]
pub(crate) fn hash_files_joined() -> Vec<u8> {
    vals().as_ref().map_or(Vec::new(), |v| v.hash_files.iter().flat_map(|f| f.iter().copied().chain([0])).collect())
}

/// Sets `mHashFileList` from NUL-ended byte slices (nothing without a lobby).
#[cfg(test)]
pub(crate) fn set_hash_files(b: &[u8]) {
    if let Some(v) = vals().as_mut() {
        v.hash_files = b.split(|&c| c == 0).map(<[u8]>::to_vec).collect();
        v.hash_files.pop();
    }
}

/// GetLobbyAuthContext's CRC check (its caller tests the config's flag): once per InitAuth, the community's hash
/// files to the login, the running executable when the list is empty (the original's SetHashFile(community) or
/// SetHashFileList(community, mHashFileList)); nothing without a lobby.
///
/// # Safety
/// `login` is a live login.
pub unsafe fn hash_login(login: *const ee_won_net::authlogin::EeWonAuthLogin, community: &[u16]) {
    let files = {
        let mut g = vals();
        let Some(v) = g.as_mut() else { return };
        if v.hash_files_set {
            return;
        }
        v.hash_files_set = true;
        v.hash_files.clone()
    };
    // SAFETY: the caller's login and valid u16 slice
    unsafe { ee_won_net::authlogin::hash_files_or_exe(login, community.as_ptr().cast(), 2, community.len(), &files) };
}

/// LobbyIsTOUNewer: whether the recorded system or game terms of use are newer than the times given (false without
/// a lobby).
pub fn ee_won_lobbyprv_tou_newer(sys: i32, game: i32) -> bool {
    vals().as_ref().is_some_and(|v| v.sys_tou > sys as i64 || v.game_tou > game as i64)
}

/// LobbySetTOUTimes (nothing without a lobby).
pub fn ee_won_lobbyprv_set_tou(sys: i32, game: i32) {
    if let Some(v) = vals().as_mut() {
        v.sys_tou = sys as i64;
        v.game_tou = game as i64;
    }
}

/// LobbyGetTOUTimes: `Some((sys, game))` when a lobby exists, `None` otherwise.
pub fn tou_times() -> Option<(i32, i32)> {
    vals().as_ref().map(|v| (v.sys_tou as i32, v.game_tou as i32))
}

/// LobbyResetFirewallTest: the test not done, the public address forgotten (nothing without a lobby).
pub fn ee_won_lobbyprv_reset_firewall() {
    if let Some(v) = vals().as_mut() {
        v.firewall_test_done = false;
        v.public_addr = EeWonIpAddr::default();
    }
}

/// LobbySetPublicAddress (nothing without a lobby).
pub fn set_public_addr(a: &EeWonIpAddr) {
    if let Some(v) = vals().as_mut() {
        v.public_addr = a.clone();
    }
}

/// LobbyGetPublicAddress (safe Rust copy; an empty address without a lobby).
pub(crate) fn public_addr() -> EeWonIpAddr {
    vals().as_ref().map_or_else(EeWonIpAddr::default, |v| v.public_addr.clone())
}

/// LobbyGetPublicAddress: a new copy (an empty address without a lobby).
pub fn ee_won_lobbyprv_public_addr() -> *mut EeWonIpAddr {
    Box::into_raw(Box::new(public_addr()))
}

/// LobbyGetMyAddress: the address to give peers, a new value: the public address unless room spec 1, no valid
/// public address or the config's UseLocalIP (`use_local_ip`), else the local one; on the lobby port. An empty
/// address without a lobby.
pub fn ee_won_lobbyprv_my_address(room_spec: i32) -> *mut EeWonIpAddr {
    let use_local_ip = crate::lobbyconf::current().is_some_and(|c| c.use_local_ip);
    // (the lock is not held over the local address's look-up)
    let Some((public, port)) = vals().as_ref().map(|v| (v.public_addr.clone(), v.lobby_port)) else {
        return Box::into_raw(Box::default());
    };
    let mut a = if room_spec != 1 && public.valid && !use_local_ip { public } else { ee_won_net::ipobj::local_addr() };
    a.set_port(port);
    Box::into_raw(Box::new(a))
}

/// `~WONLobbyPrv`: the lobby `prv` gone, its members with it (a newer lobby's stay).
pub fn ee_won_lobbyprv_drop(prv: *mut core::ffi::c_void) {
    let mut g = vals();
    if g.as_ref().is_some_and(|v| v.owner == prv as usize) {
        *g = None;
    }
}

/// The resource table's allocators (GetLobbyResourceConfigTable's lines), in order.
const ALLOCATORS: &[Op] = &[
    Op::AllocBrowserComponent,
    Op::AllocChatCtrl,
    Op::AllocCreateAccountCtrl,
    Op::AllocDirectConnectCtrl,
    Op::AllocFriendsListCtrl,
    Op::AllocGameBrowserCtrl,
    Op::AllocGameStagingCtrl,
    Op::AllocGameUserListCtrl,
    Op::AllocInitFailedCtrl,
    Op::AllocInternetOptionsCtrl,
    Op::AllocInternetScreen,
    Op::AllocLanOptionsCtrl,
    Op::AllocLanScreen,
    Op::AllocLoginCtrl,
    Op::AllocLoginHelpCtrl,
    Op::AllocLoginScreen,
    Op::AllocLoginStatusCtrl,
    Op::AllocLostPasswordCtrl,
    Op::AllocLostUserNameCtrl,
    Op::AllocMOTDCtrl,
    Op::AllocQuickPlayCtrl,
    Op::AllocRoomCtrl,
    Op::AllocRoomLabelCtrl,
    Op::AllocServerListCtrl,
    Op::AllocUpdateAccountCtrl,
    Op::AllocUserListCtrl,
    Op::AllocAddFriendDialog,
    Op::AllocAdminActionDialog,
    Op::AllocBadUserDialog,
    Op::AllocChooseNetworkAdapterDialog,
    Op::AllocCreditsDialog,
    Op::AllocCreateGameDialog,
    Op::AllocCreateRoomDialog,
    Op::AllocDirectConnectDialog,
    Op::AllocLanNameDialog,
    Op::AllocLanPortDialog,
    Op::AllocOkCancelDialog,
    Op::AllocPasswordDialog,
    Op::AllocRoomDialog,
    Op::AllocStatusDialog,
    Op::AllocTOUDialog,
    Op::AllocCrossPromotionButton,
    Op::AllocImageTextButton,
    Op::AllocMaxSplitterButton,
    Op::AllocGameOptionsCtrl,
    Op::AllocPlayerOptionsCtrl,
];

/// An op whose statement threw (WONLobbyGuard.h's `kWonThrown`).
pub const EE_WON_LOBBY_THROWN: isize = isize::MIN;
const THROWN: isize = EE_WON_LOBBY_THROWN;

/// Init's locals released, in the original's reverse order of construction (the table, the component config, then
/// the parser), and `r` answered.
fn init_exit(op: &dyn Fn(Op, isize) -> isize, made: bool, r: isize) -> isize {
    if made {
        op(Op::ResDone, 0);
        op(Op::ComponentConfigDone, 0);
    }
    op(Op::ParserFree, 0);
    r
}

/// Init's try (the original's `catch (ConfigObjectException&)`): an op that threw a config error makes its text the
/// init error and answers 0; any other exception stays recorded (THROWN); 1 when it returned.
fn config_try(op: &dyn Fn(Op, isize) -> isize, r: isize) -> isize {
    use ee_won_net::exc;
    if r != THROWN || exc::kind() != exc::EeWonExcKind::Config {
        return r;
    }
    let (_, _, text) = exc::take();
    op(Op::InitErrorSet, [text.as_ptr() as usize, text.len()].as_ptr() as isize);
    0
}

fn init(input: isize, init_func: isize, op: &dyn Fn(Op, isize) -> isize) -> isize {
    let on = |o: Op| op(o, 0);
    on(Op::InitErrorClear);
    on(Op::ParserNew);
    on(Op::ParserWarningsAsErrors);
    match on(Op::ParserOpenDefault) {
        THROWN => return init_exit(op, false, THROWN),
        0 => {
            on(Op::ErrorNotFound);
            return init_exit(op, false, 0);
        }
        _ => {}
    }
    match on(Op::ParseTopLevel) {
        THROWN => return init_exit(op, false, THROWN),
        0 => {
            on(Op::ErrorParseHead);
            on(Op::ErrorParseReason);
            return init_exit(op, false, 0);
        }
        _ => {}
    }
    let conf = crate::lobbyconf::current();
    set(EeWonLobbyPrvField::LobbyPort, conf.map_or(0, |c| c.lobby_port) as i64);
    on(Op::ComponentConfigNew);
    on(Op::LobbyContainerNew);
    let text = |t: &[u8]| [t.as_ptr() as usize, t.len()];
    let resource_directory = conf.map(|c| c.resource_directory.clone()).unwrap_or_default();
    op(Op::SetResourceFolder, text(&resource_directory).as_ptr() as isize);
    // GetLobbyResourceConfigTable(input)
    // (in the game the table's Rust object: its loader and control ids registered here, R6 WON round 54)
    crate::resource::game_init(op(Op::ResInit, input));
    on(Op::ResGuiInit);
    for &a in ALLOCATORS {
        // the allocators Rust adds in the game (lobbyalloc.rs, R6 WON round 54)
        if !crate::lobbyalloc::prv(a) {
            on(a);
        }
    }
    crate::srvlistctl::ee_won_lobbyctl_init_columns();
    for (name, value) in conf.map(|c| c.defines.clone()).unwrap_or_default() {
        let [a, b] = text(&name);
        let [c, d] = text(&value);
        op(Op::DefineAdd, [a, b, c, d].as_ptr() as isize);
    }
    match on(Op::ReadMaster) {
        THROWN => return init_exit(op, true, THROWN),
        0 => {
            on(Op::ErrorFromConfig);
            return init_exit(op, true, 0);
        }
        _ => {}
    }
    // the try: the logic objects' init, then the caller's (a config error is the init error: the op answers 0)
    let r = config_try(op, on(Op::LogicMgrInit));
    if r != 1 {
        return init_exit(op, true, r);
    }
    if init_func != 0 {
        let r = config_try(op, op(Op::InitFuncRun, init_func));
        if r != 1 {
            return init_exit(op, true, r);
        }
    }
    // the product ids: CRC16 of the product name and the version (the LAN version)
    let crc = |t: &[u8], r: u16| unsafe { ee_won_net::ffi::ee_won_crc16_put(r, t.as_ptr(), t.len()) };
    let conf = crate::lobbyconf::current();
    let ids = conf
        .map_or((0, 0), |c| (crc(&c.version, crc(&c.product_name, 0)), crc(&c.lan_version, crc(&c.product_name, 0))));
    set(EeWonLobbyPrvField::ProductId, ids.0 as i64);
    set(EeWonLobbyPrvField::LanProductId, ids.1 as i64);
    on(Op::ChatParserInitCommands);
    init_exit(op, true, 1)
}

/// The constructor's statements, in order.
/// (the plain members' are [`Vals::new`]'s)
const CONSTRUCT: &[Op] = &[
    Op::CurGameTypeClear,
    Op::SysTouPath,
    Op::GameTouPath,
    Op::ConfigNew,
    Op::PersistentDataNew,
    Op::ChatParserNew,
    Op::UdpNew,
    Op::AccountServersNew,
    Op::AuthServersNew,
    Op::DirServersNew,
    Op::RoomDirServersNew,
    Op::FirewallServersNew,
    Op::PatchServersNew,
    Op::AuthContextNew,
    Op::AuthSetServers,
    Op::AccountLogicNew,
    Op::DialogLogicNew,
    Op::InitLogicNew,
    Op::RoutingLogicNew,
    Op::StagingLogicNew,
    Op::LanLogicNew,
    Op::PingLogicNew,
    Op::AddAccountLogic,
    Op::AddDialogLogic,
    Op::AddStagingLogic,
    Op::AddInitLogic,
    Op::AddLanLogic,
    Op::AddRoutingLogic,
    Op::AddPingLogic,
];

fn call(prv: usize, call: EeWonLobbyPrvCall, a: isize, b: isize, op: &dyn Fn(Op, isize) -> isize) -> isize {
    let on = |o: Op| op(o, 0);
    match call {
        EeWonLobbyPrvCall::Construct => {
            // the lobby controls' config readers for the game's configs (R6 WON round 54)
            crate::lobbycfgrd::register_reader();
            // the plain members first (the original's constructor set them first)
            *vals() = Some(Vals::new(prv));
            for &o in CONSTRUCT {
                let r = on(o);
                if o == Op::ConfigNew {
                    crate::lobbyconf::ee_won_lobbyconf_set_current(r as *mut crate::lobbyconf::EeWonLobbyConf);
                }
                let first = Op::AccountLogicNew as u32;
                if o == Op::ChatParserNew || o == Op::UdpNew {
                    if let Some(v) = vals().as_mut() {
                        *(if o == Op::UdpNew { &mut v.udp } else { &mut v.parser }) = r as usize;
                    }
                }
                let servers = Op::AccountServersNew as u32;
                if (servers..=Op::PatchServersNew as u32).contains(&(o as u32)) {
                    if let Some(v) = vals().as_mut() {
                        v.servers[(o as u32 - servers) as usize] = r as usize;
                    }
                }
                if (first..=Op::PingLogicNew as u32).contains(&(o as u32)) {
                    if let Some(v) = vals().as_mut() {
                        v.logics[(o as u32 - first) as usize] = r as usize;
                    }
                }
            }
            0
        }
        EeWonLobbyPrvCall::Init => init(a, b, op),
        EeWonLobbyPrvCall::Destroy => {
            on(Op::LogicMgrKill);
            if on(Op::UdpIs) != 0 {
                on(Op::UdpClose);
                on(Op::UdpClear);
                if let Some(v) = vals().as_mut() {
                    v.udp = 0;
                }
            }
            if on(Op::AuthIs) != 0 {
                on(Op::AuthKill);
                on(Op::AuthClear);
            }
            0
        }
        EeWonLobbyPrvCall::InitAuth => {
            if let Some(v) = vals().as_mut() {
                v.hash_files_set = false;
                // `StringParser(b).ReadValue(mHashFileList)`
                v.hash_files = if b != 0 { crate::cfgval::read_string_list(b as *const u8) } else { Vec::new() };
            }
            op(Op::CommunitySet, a);
            on(Op::AuthSetCommunity);
            let Some(conf) = crate::lobbyconf::current().filter(|c| c.cd_key_check) else {
                return 0;
            };
            let name = conf.product_name.clone();
            op(Op::CdKeySetProduct, [name.as_ptr() as usize, name.len()].as_ptr() as isize);
            on(Op::CdKeyLoad);
            on(Op::AuthSetCdKey);
            0
        }
    }
}

/// One of WONLobbyPrv's methods on `prv` over the host `host`.
pub fn ee_won_lobbyprv_call(
    prv: *mut core::ffi::c_void,
    host: EeWonLobbyPrvHostFn,
    which: EeWonLobbyPrvCall,
    a: isize,
    b: isize,
) -> isize {
    let op = |o: Op, a: isize| match host {
        Some(f) => f(prv, o, a),
        None => 0,
    };
    call(prv as usize, which, a, b, &op)
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::cell::RefCell;

    fn run(c: EeWonLobbyPrvCall, a: isize, b: isize, answer: &dyn Fn(Op) -> isize) -> (isize, Vec<String>) {
        let log = RefCell::new(Vec::new());
        let op = |o: Op, a: isize| {
            log.borrow_mut().push(format!("{o:?} {a}"));
            answer(o)
        };
        let r = call(1, c, a, b, &op);
        (r, log.into_inner())
    }

    fn ok(o: Op) -> isize {
        matches!(o, Op::ParserOpenDefault | Op::ParseTopLevel | Op::ReadMaster | Op::LogicMgrInit | Op::InitFuncRun)
            as isize
    }

    #[test]
    fn init_releases_its_locals_on_every_exit() {
        let _turn = LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        let (r, log) = run(EeWonLobbyPrvCall::Init, 5, 9, &ok);
        assert_eq!(r, 1);
        assert_eq!(log[log.len() - 3..], ["ResDone 0", "ComponentConfigDone 0", "ParserFree 0"]);
        assert!(log.contains(&"ResInit 5".to_string()) && log.contains(&"InitFuncRun 9".to_string()));
        assert_eq!(log.iter().filter(|l| l.starts_with("Alloc")).count(), 46);
        let (r, log) = run(EeWonLobbyPrvCall::Init, 5, 0, &|o| if o == Op::ParserOpenDefault { THROWN } else { 0 });
        assert_eq!((r, log.last().unwrap().as_str()), (THROWN, "ParserFree 0"));
        let (r, log) = run(EeWonLobbyPrvCall::Init, 5, 0, &|o| if o == Op::LogicMgrInit { 0 } else { ok(o) });
        assert_eq!((r, log[log.len() - 4].as_str()), (0, "LogicMgrInit 0"));
        let (r, log) = run(EeWonLobbyPrvCall::Init, 5, 0, &|o| (o == Op::ParserOpenDefault) as isize);
        assert_eq!(
            (r, log[log.len() - 3].as_str(), log.last().unwrap().as_str()),
            (0, "ErrorParseHead 0", "ParserFree 0")
        );
    }

    #[test]
    fn a_config_error_in_the_try_is_the_init_error() {
        let _turn = LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        let answer = |o: Op| {
            if o == Op::LogicMgrInit {
                ee_won_net::exc::raise_config(b"no ctl", true);
                THROWN
            } else {
                ok(o)
            }
        };
        let (r, log) = run(EeWonLobbyPrvCall::Init, 5, 0, &answer);
        assert_eq!(r, 0);
        assert!(log.iter().any(|l| l.starts_with("InitErrorSet")));
        assert_eq!(ee_won_net::exc::kind(), ee_won_net::exc::EeWonExcKind::None);
        // another exception stays recorded and is answered as thrown
        let answer = |o: Op| {
            if o == Op::InitFuncRun {
                ee_won_net::exc::raise_file(b"io");
                THROWN
            } else {
                ok(o)
            }
        };
        let (r, _) = run(EeWonLobbyPrvCall::Init, 5, 9, &answer);
        assert_eq!(r, THROWN);
        assert_eq!(ee_won_net::exc::take().0, ee_won_net::exc::EeWonExcKind::File);
    }

    /// the plain members are one process-wide state: the tests that make a lobby take turns
    pub(crate) static LOBBY: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// No lobby (a test that needs none, holding [`LOBBY`]): the lobbies other tests made and left are gone
    /// (`destroy_auth_and_the_constructor`'s, prv 1, stays; lobbyrun.rs's tests then saw its run mode, set by their
    /// own run loop test, in whichever order the tests ran: WON lobby/net 45)
    pub(crate) fn no_lobby() {
        *super::vals() = None;
    }

    #[test]
    fn destroy_auth_and_the_constructor() {
        let _turn = LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        let (_, log) = run(EeWonLobbyPrvCall::Destroy, 0, 0, &|o| (o == Op::AuthIs) as isize);
        assert_eq!(log, ["LogicMgrKill 0", "UdpIs 0", "AuthIs 0", "AuthKill 0", "AuthClear 0"]);
        let (_, log) = run(EeWonLobbyPrvCall::InitAuth, 7, 0, &|_| 0);
        // no config: no CD key check (lobbyconf.rs)
        assert_eq!(log, ["CommunitySet 7", "AuthSetCommunity 0"]);
        let (_, log) = run(EeWonLobbyPrvCall::Construct, 0, 0, &|_| 0);
        assert_eq!((log.len(), log[0].as_str(), log[28].as_str()), (29, "CurGameTypeClear 0", "AddPingLogic 0"));
    }

    #[test]
    fn the_plain_members_answer_as_without_a_lobby_until_one_is_made() {
        use EeWonLobbyPrvField as F;
        let _turn = LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        let (mut x, mut y) = (0u8, 0u8);
        let (me, other) = (&mut x as *mut u8 as *mut core::ffi::c_void, &mut y as *mut u8 as *mut core::ffi::c_void);
        // the other test's lobby (prv 1), if it is still there
        ee_won_lobbyprv_drop(std::ptr::without_provenance_mut(1));
        ee_won_lobbyprv_drop(me);
        assert_eq!((ee_won_lobbyprv_get(F::VersionStatus), ee_won_lobbyprv_get(F::LobbyPort)), (100004, 0));
        ee_won_lobbyprv_set(F::LobbyPort, 9);
        assert!(!ee_won_lobbyprv_tou_newer(-5, -5));
        call(me as usize, EeWonLobbyPrvCall::Construct, 0, 0, &|_, _| 0);
        assert_eq!((ee_won_lobbyprv_get(F::VersionStatus), ee_won_lobbyprv_get(F::LobbyPort)), (100004, 8888));
        ee_won_lobbyprv_set_tou(5, 7);
        assert!(ee_won_lobbyprv_tou_newer(4, 7) && ee_won_lobbyprv_tou_newer(5, 6) && !ee_won_lobbyprv_tou_newer(5, 7));
        assert_eq!(tou_times(), Some((5, 7)));
        ee_won_lobbyprv_set(F::BehindFirewall, 1);
        assert_eq!((ee_won_lobbyprv_get(F::BehindFirewall), ee_won_lobbyprv_get(F::FirewallTestDone)), (1, 1));
        ee_won_lobbyprv_reset_firewall();
        assert_eq!((ee_won_lobbyprv_get(F::BehindFirewall), ee_won_lobbyprv_get(F::FirewallTestDone)), (1, 0));
        // the address: the local one on the lobby port without a valid public address
        // SAFETY: a value made here
        let a = unsafe { Box::from_raw(ee_won_lobbyprv_my_address(0)) };
        assert_eq!(a.port(), 8888);
        // another lobby's end leaves this one's members; this one's end drops them
        ee_won_lobbyprv_drop(other);
        assert_eq!(ee_won_lobbyprv_get(F::LobbyPort), 8888);
        ee_won_lobbyprv_drop(me);
        assert_eq!((ee_won_lobbyprv_get(F::VersionStatus), ee_won_lobbyprv_get(F::LobbyPort)), (100004, 0));
    }

    /// R6 WON round 39: InitLogic's private state ops (netlogicops.rs prv_op, the game's answer for the deleted
    /// LobbySet* forwards) and the hash file list (InitAuth's read, GetLobbyAuthContext's once)
    #[test]
    fn init_logic_ops_and_the_hash_list_are_the_state() {
        use crate::logics::EeWonLogicOp as LOp;
        use crate::netlogicops::prv_op;
        use EeWonLobbyPrvField as F;
        let _turn = LOBBY.lock().unwrap_or_else(|e| e.into_inner());
        let mut x = 0u8;
        let me = &mut x as *mut u8 as *mut core::ffi::c_void;
        call(me as usize, EeWonLobbyPrvCall::Construct, 0, 0, &|_, _| 0);
        assert_eq!(prv_op(LOp::SetVersionStatus, 100002, 0, 0), Some(0));
        assert_eq!(ee_won_lobbyprv_get(F::VersionStatus), 100002);
        prv_op(LOp::SetBehindFirewall, 2, 0, 0);
        assert_eq!((ee_won_lobbyprv_get(F::BehindFirewall), ee_won_lobbyprv_get(F::FirewallTestDone)), (1, 1));
        prv_op(LOp::ResetFirewallTest, 0, 0, 0);
        assert_eq!(ee_won_lobbyprv_get(F::FirewallTestDone), 0);
        prv_op(LOp::SetTOUTimes, 5, 9, 0);
        let (mut s, mut g) = (0i32, 0i32);
        prv_op(LOp::TOUTimes, &mut s as *mut i32 as isize, &mut g as *mut i32 as isize, 0);
        assert_eq!((s, g), (5, 9));
        assert_eq!(prv_op(LOp::Exit, 0, 0, 0), None);
        // InitAuth's list: cleared, read; the flag cleared
        ee_won_lobbyprv_set(F::HashFilesSet, 1);
        let (_, log) = run(EeWonLobbyPrvCall::InitAuth, 7, c"a.dat, b.dat".as_ptr() as isize, &|_| 0);
        assert_eq!(log[0], "CommunitySet 7");
        assert_eq!(ee_won_lobbyprv_get(F::HashFilesSet), 0);
        assert_eq!(hash_files_joined(), b"a.dat\0b.dat\0");
        set_hash_files(b"x\0");
        assert_eq!(hash_files_joined(), b"x\0");
        ee_won_lobbyprv_drop(me);
    }
}
