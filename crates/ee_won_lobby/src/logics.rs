//! Three of the lobby's logic modules as Rust objects (R6 WONLobby round 8): PingLogic (the LAN and Internet
//! game lists' pings: a game host's reply timed and its summary or details read, the pings beyond the connection
//! speed queued, the hosted game's answers) with its retried request PingGameOp; AccountLogic (login, account
//! creation and update, the lost password and user name, the credits, the terms of use); InitLogic (the Internet
//! lobby's start-up: the Internet check, the DNS test, the documents, the directory query, the version check, the
//! firewall test).
//!
//! The C++ keeps each class as the shell callers use (`LobbyLogic`'s tracker and completions, the dialogs' and ops'
//! `SmartPtr`s, `PingGameOp`'s game) and forwards every method here. Every call on a C++ object (the model's games,
//! the ops, the server lists, the dialogs, the events, the `Lobby*` helpers) is one op of a host
//! (`PingLogic.cpp`, `AccountLogic.cpp`, `InitLogic.cpp`): the original's statements with no decision between
//! them. The decisions, the queue, the request ids, the retries, the replies' bytes, the errors, the last user
//! name and the wire format are here. Start-up decisions shared with the golden of round 15 stay `flow.rs`'s.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ops::Deref;
use std::sync::Arc;

use ee_won_core::handles::{StateCell, SyncCell};

use crate::account_data::{with_fields, Command, HeldRequest};
use crate::flow;
use crate::resource::EeWonLobbyRes;
use ee_won_net::buffer::EeWonReadBuffer;
use ee_won_net::rc::WonObj;
use ee_won_net::strcase::wide_compare_no_case;

/// The host's ops. `obj` is the C++ shell (`PingLogic*`, `PingGameOp*`, `AccountLogic*`, `InitLogic*`); `a`..`d`
/// are pointers or integers as each op says. An op that returns an object "held" gives Rust a reference it gives
/// back with `Release`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLogicOp {
    // ---- shared
    /// `((RefCount*)a)->AddRef()`.
    AddRef = 1,
    /// `((RefCount*)a)->Release()`.
    Release,
    /// `(int)((AsyncOp*)a)->GetStatus()`.
    OpStatus,
    /// `((AsyncOp*)a)->IsKilled()`.
    OpKilled,
    /// `LobbyBroadcastLobbyEvent(a, true)`.
    BroadcastLobby,
    /// `LobbyExit(a)`.
    Exit,
    /// `GetLobbyAuthContext()`.
    AuthContext,
    /// Whether the lobby session is available (the root handle in host replays).
    Root,
    /// `LobbyBroadcastEvent(new LoginInitStatusEvent(LOBBY_STRING(a), desc, d & 1, d >> 8), true)`; the
    /// description is `*(GUIString*)b`, or `LOBBY_STRING(c)` when `b` is NULL and `c >= 0`, else empty.
    InitStatus,

    // ---- PingLogic
    /// `LobbyGetUDPManager()`.
    UdpManager = 20,
    /// `((UDPManager*)a)->SetDefaultCompletion(new LogicCompletion<PingLogic>(&PingLogic::HandleUDPRecv, obj))`.
    SetDefaultRecv,
    /// `static_cast<PingGameEvent*>(a)->mGame.get()`.
    #[cfg(test)]
    EventGame,
    /// `static_cast<PingGameEvent*>(a)->mFlag`.
    #[cfg(test)]
    EventFlag,
    /// `static_cast<UDPManagerRecvOp*>(a)->GetMsg()`: its data (NULL for none), its length in `*(size_t*)b`.
    RecvMsg = 24,
    /// `GetMyLobbyGame()`.
    MyGame,
    /// `((LobbyGame*)a)->GetIsHost()`.
    GameIsHost,
    /// `((LobbyGame*)a)->GetGameType()`.
    GameType,
    /// `((LobbyGame*)a)->IsInProgress()`.
    GameInProgress,
    /// `((LobbyGame*)a)->IsPinging()`.
    GameIsPinging,
    /// `((LobbyGame*)a)->IsQueryingDetails()`.
    GameQueryingDetails,
    /// `((LobbyGame*)a)->SetPing(b)`.
    GameSetPing,
    /// `((LobbyGame*)a)->SetPingReplied(true)`.
    GameSetPingReplied,
    /// the config's NoPingInProgress (false without a config; netlogicops.rs answers it from lobbyconf.rs in the game).
    NoPingInProgress,
    /// the config's PingCeiling, 5000 without a config (answered as NoPingInProgress).
    PingCeiling,
    /// `LobbyGetConnectionSpeed()`.
    ConnectionSpeed,
    /// `new WriteBuffer(3, true)` (the reply).
    ReplyNew,
    /// `((WriteBuffer*)a)->AppendBytes(b, c)`.
    BufAppend,
    /// `((LobbyGame*)a)->WriteSummary(*(WriteBuffer*)b)`.
    WriteSummary,
    /// `((LobbyGame*)a)->WriteDetails(*(WriteBuffer*)b)`.
    WriteDetails,
    /// `((UDPManager*)a)->Send(((WriteBuffer*)b)->ToByteBuffer(true).get(), ((UDPManagerRecvOp*)c)->GetFromAddr())`.
    ReplySend,
    /// `delete (WriteBuffer*)a`.
    BufFree,
    /// (obj a `PingGameOp*`) a `WriteBuffer(0, true)` of `b` bytes at `a`, `SetOutgoing(ToByteBuffer(true))`,
    /// `UDPManagerSendRecvOp::RunHook()`.
    RequestSend,
    /// (obj a `PingGameOp*`) `WONTickCount() - GetStartTime()`.
    Elapsed,
    /// `static_cast<PingGameOp*>(a)->mGame.get()`.
    OpGame,
    /// `static_cast<PingGameOp*>(a)->mRust`.
    OpRecord,
    /// `RunTrackedOp((AsyncOp*)a, new LogicCompletion<PingLogic>(&PingLogic::PingGameDone, obj), b)`.
    RunTracked,
    /// `((LobbyGame*)a)->ReadSummary(reader over *(EeWonReadBuffer*)b)` (the position written back): 0 or 1.
    ReadSummary,
    /// `((LobbyGame*)a)->ReadDetails(reader over *(EeWonReadBuffer*)b)` (the position written back).
    ReadDetails,
    /// `LobbyBroadcastEvent(new GameChangedEvent((LobbyGame*)a, 2), true)`.
    BroadcastGameChanged,
    /// `LobbyNotifyPingChange((LobbyGame*)a)`.
    NotifyPing,
    /// `mTracker.GetNumTrack()`.
    NumTracked,
    /// `dynamic_cast<PingGameOp*>(mTracker.GetTrackedOp(a))`'s `mGame.get()`, or NULL.
    TrackedGame,
    /// `mTracker.KillAll()`.
    KillTracked,
    /// `new PingGameOp((LobbyGame*)a, b, c)` held, then `SetUDPManager((UDPManager*)d)`.
    NewPingOp,

    // ---- AccountLogic
    /// `LobbyGetVersionStatus()`.
    VersionStatus = 60,
    /// `LobbyDoYesNoDialog(VersionOutOfData title, details, true)`.
    OutOfDateDialog,
    /// `mCreditsDialog->ResetScrolling(); StartScrolling(); LobbyDoDialog(it); StopScrolling()`.
    ShowCredits,
    /// `mTOUDialog->Reset(); LobbyDoDialog(mTOUDialog)`: the result.
    ShowTOU,
    /// `LobbyShowCreateAccount()` (a 1), `LobbyShowLostPassword()` (2), `LobbyShowLostUsername()` (3).
    ShowScreen,
    /// `LobbyGetAccountServers()`.
    AccountServers,
    /// a `RequestPasswordEmailOp` of `((GetLostPasswordEvent*)a)->mUserName` on `b`, run behind its status box.
    RequestPasswordEmail,
    /// a `RequestAccountInfoEmailOp` of `((GetLostUserNameEvent*)a)->mEmail` on `b`, run behind its status box.
    RequestInfoEmail,
    /// `RustServerOp::NewGetAccount(a, b)` held, `SetNum(NEWSLETTER, 1)`, run behind its status box.
    QueryAccount,
    /// `LobbyBroadcastEvent(new QueryAccountResultEvent(a's e-mail, a's newsletter != 0), true)`.
    BroadcastAccount,
    /// `RustServerOp::NewUpdateAccount(a, b, event c's password and e-mail)`, its newsletter, run behind its box.
    UpdateAccount,
    /// `RustServerOp::NewCreateAccount(a, event b's fields)` held, run behind its status box.
    CreateAccount,
    /// event `a`'s user added, the terms' times set on it, the prefs saved, event 100052, the login fields set.
    AccountCreated,
    /// `LobbyGetRootWindow()`.
    #[cfg(test)]
    RootWindow,
    /// `((Window*)a)->GetKeyMod()`.
    #[cfg(test)]
    KeyMod,
    /// `((LoginEvent*)a)->mUserName`'s `wchar_t`s (its length in `*(size_t*)b`).
    LoginName = 75,
    /// `event->mUserName = event->mUserName.substr(1)`.
    LoginStripAt,
    /// the event's user (`LobbyFindUser`) is unknown or its terms of use are older: 0 or 1.
    UserNeedsTOU,
    /// `((AuthContext*)a)->SetUserName(event b's name); SetPassword(event b's password)`.
    SetCredentials,
    /// `LobbyDoCDKeyCheck()`.
    DoCDKeyCheck,
    /// `LobbyIsCDKeyValid()`.
    CDKeyValid,
    /// `LobbyMessageBox(InvalidCDKey title, details)`.
    InvalidCDKeyBox,
    /// `((AuthContext*)a)->AddCommunity(L"Admin")` (b != 0) or `RemoveCommunity(L"Admin")`.
    SetAdmin,
    /// `new GetCertOp(a)` held, run behind the login status box.
    GetCert,
    /// `((AuthContext*)a)->SetDoAutoRefresh(true)`.
    AutoRefresh,
    /// the event `a`'s user saved (its password when remembered), its terms' times, the prefs, the current user.
    LoginSaveUser,
    /// `LobbyEnterInternetScreen(a != 0)`.
    EnterInternet,

    // ---- InitLogic
    /// `LobbySetVersionStatus(a)`.
    SetVersionStatus = 100,
    /// the config's CheckForInternet (false without a config; answered as NoPingInProgress).
    CheckForInternet,
    /// `AsyncSocket::HasInternetConnection()`.
    HasInternet,
    /// the account, auth, firewall and patch server lists cleared (those that exist).
    ClearServerLists,
    /// `LobbyLoadGlobalPrefs(); IPAddr::SetLocalHost(LobbyGetNetworkAdapter(), true)`.
    LoadPrefs,
    /// `LoadTOUTimes()`'s statements: the saved terms' files' times into `LobbySetTOUTimes`.
    LoadTOUTimes,
    /// `LobbyBindUDPPort()`.
    BindUdp,
    /// Store login readiness (`b`) on the current session.
    EnableLogin,
    /// `LobbyGetLobbyMusic()`.
    LobbyMusic,
    /// the lobby music: `SetLooping(true)` (a 0), `Play()` (1), `Stop()` (2).
    Music,
    /// the config and the directory, room directory and auth server lists all exist.
    DnsReady,
    /// the directory, room directory and auth server lists filled from the config's names.
    FillDnsServers,
    /// the room directory list has no address.
    RoomDirEmpty,
    /// `LobbyResetRoomDirServers()`.
    ResetRoomDir,
    /// Publish the downloaded image of `RustServerOp* a` with its promotion link.
    PromotionImage,
    /// `mCrossPromotion` = `b` bytes at `a`.
    SetPromotionLink,
    /// an HTTP get of the image URL (`b` bytes at `a`) in the global cache, completing in
    /// `CrossPromotionImageCompletion`, added to `mHTTPSession`.
    FetchPromotionImage,
    /// `LobbyGetTOUTimes` into `*(int32_t*)a` (system) and `*(int32_t*)b` (game).
    TOUTimes,
    /// `((RustServerOp*)a)->GetNum(b, c)`.
    OpNum,
    /// the terms-of-use document of owner `b` of op `a` written to its file: 1 unless the writer threw.
    SaveTOU,
    /// `LobbyBroadcastEvent(new GotHTTPDocumentEvent(a), true)`.
    BroadcastDocument,
    /// `((RustServerOp*)a)->GetHttpDocument(b)`'s data; its length in `*(size_t*)c` (`usize::MAX`: no document).
    DocBytes,
    /// `LobbyBroadcastEvent(new SetCrossPromotionEvent(NULL, ""), true)`.
    BroadcastNoPromotion,
    /// the config and the account, auth, firewall and directory server lists all exist.
    DirReady,
    /// the config names auth servers (answered as NoPingInProgress).
    HasAuthConfig,
    /// the list of target `a` (1 auth, 2 account, 3 firewall, 4 patch), if it exists, adds op `b`'s list `c`.
    AddDirAddresses,
    /// the auth (a 1), account (2) or patch (4) server list's number of addresses.
    ServerCount,
    /// `LobbyGetDirServers()->NotifyFailed(((RustServerOp*)a)->GetCurAddr())`.
    DirNotifyFailed,
    /// `new GUIString(LOBBY_STRING(a))`, or an empty one for `a < 0`.
    TextNew,
    /// `((GUIString*)a)->append(LOBBY_STRING(b))`.
    TextAppendRes,
    /// `((GUIString*)a)->append(GUIString(", "))`.
    TextAppendComma,
    /// `((GUIString*)a)->length()`.
    TextLength,
    /// `((GUIString*)a)->append(*(GUIString*)b)`.
    TextAppendText,
    /// `delete (GUIString*)a`.
    TextFree,
    /// `new GUIString(LobbyFormatString(LOBBY_STRING(a), GetWONStatusString(b)))`.
    TextStatus,
    /// the patch server list, if it exists, `NotifyFailed`s op `a`'s current address.
    VersionNotifyFailed,
    /// `mAcceptOp.get() == a`.
    IsAcceptOp,
    /// `mAcceptOp = NULL`.
    ClearAcceptOp,
    /// the accepted socket of `AcceptOp* a` is from `mFirewallAddress`'s host.
    AcceptedFromFirewall,
    /// `LobbySetBehindFirewall(a != 0)`.
    SetBehindFirewall,
    /// `mAcceptOp = new AcceptOp(((AcceptOp*)a)->GetSocket())`, run with `AcceptCompletion` and the accept timeout.
    RestartAccept,
    /// `LobbySetPublicAddress(((DetectFirewallOp*)a)->GetPublicAddr())`.
    SetPublicAddress,
    /// `mFirewallSocket.get() != NULL`.
    HasFirewallSocket,
    /// `mFirewallAddress` = op `a`'s current address; `mAcceptOp` on `mFirewallSocket`, run; the socket dropped.
    StartAccept,
    /// the config exists and names a directory server (answered as NoPingInProgress).
    DnsTestReady,
    /// a `DNSTestOp` of the config's first directory server, tracked with `DNSCompletion`.
    RunDnsTest,
    /// the message of the day, terms of use and advert documents requested (when the config exists).
    StartDocuments,
    /// `LobbyGetDirServers()`.
    DirServers,
    /// the multi-directory query of the auth, database, firewall and patch servers on list `a`, tracked.
    RunDirQuery,
    /// the patch server list and the config exist (answered as NoPingInProgress).
    VersionReady,
    /// the version check op on the patch servers, tracked with `VersionCompletion`.
    RunVersionCheck,
    /// `LobbyGetFirewallDetectServers()`.
    FirewallServers,
    /// `LobbyResetFirewallTest()`.
    ResetFirewallTest,
    /// a `DetectFirewallOp` on list `a` (the lobby port, no listen, no wait), tracked with `FirewallCompletion`.
    RunFirewallDetect,
    /// `mFirewallSocket = new AsyncSocket(0)`.
    FirewallSocketNew,
    /// `mFirewallSocket->Fn2B0D90(LobbyGetLobbyPort(), 0)`: the status.
    FirewallBind,
    /// `mFirewallSocket->Listen(1000)`: the status.
    FirewallListen,
    /// `mFirewallSocket = NULL`.
    FirewallSocketDrop,
    /// a running `mAcceptOp` killed, its socket closed, the member cleared.
    KillAcceptOp,
    /// `mHTTPSession->KillAll()`.
    KillHttp,
    /// `LobbyShowInternetScreen()`.
    ShowInternet,
    /// `mNetworkAdapterDialog->Reset(); LobbyDoDialog(it)`: the result (a test's host answers it; the game asks the
    /// dialog: logicshell's `ask_adapter`).
    AdapterDialog,
    /// `LobbySetNetworkAdapter(mNetworkAdapterDialog->GetSelectedAddress())`.
    SetAdapter,

    // ---- the hosts' one-statement cases the moved cases' statements became (R6 WON round 32: netlogicops.rs
    // composes them in the game). AccountLogic's:
    // (200, the out-of-date question, 202..205, the credits' and terms' dialogs, and 209, the status wait, are gone:
    // the game asks and begins them, P3-6; the later ops keep their numbers)
    /// `LobbyMessageBox(gLobbyResources[a].mString, gLobbyResources[b].mString)`.
    MessageBoxRes = 201,
    /// `LobbyShowCreateAccount()`.
    ShowCreateAccount = 206,
    /// `LobbyShowLostPassword()`.
    ShowLostPassword,
    /// `LobbyShowLostUsername()`.
    ShowLostUsername,
    /// `((RustServerOp*)a)->SetNum(b, c)`.
    OpSetNum = 210,
    /// `new GetCertOp(a)`, held (a reference the Rust gives back).
    GetCertNew,
    /// `RustServerOp::NewGetAccount(a, b)`, held.
    GetAccountNew,
    /// `RustServerOp::NewRequest(ee_won_reqop_password_email(a, b), c)`, held.
    PasswordEmailNew,
    /// `RustServerOp::NewRequest(ee_won_reqop_info_email(a, b), c)`, held.
    InfoEmailNew,
    /// `RustServerOp::NewUpdateAccount(a, b, event c's NewPassword, its Email)`, held.
    UpdateAccountNew,
    /// `RustServerOp::NewCreateAccount(a, event b's members)`, held.
    CreateAccountNew,
    /// `((AuthContext*)a)->AddCommunity(L"Admin")`.
    AuthAddAdmin,
    /// `((AuthContext*)a)->RemoveCommunity(L"Admin")`.
    AuthRemoveAdmin,
    /// `LobbyAddUser(event a's UserName, "", false)`.
    AddUserNamed,
    /// `LobbyAddUser(event a's UserName, the empty GUIString, false)`.
    AddUserNoPassword,
    /// `LobbyAddUser(event a's UserName, its Password, false)`.
    AddUserWithPassword,
    /// the user `a`'s terms-of-use times set to the lobby's (`LobbyGetTOUTimes`, `LobbyUserSetTOU`).
    UserSetTOUNow,
    /// `LobbySaveGlobalPrefs(true)`.
    SaveGlobalPrefsNow,
    /// `LobbySetCurrentUser(a)`.
    SetCurrentUser,
    /// `LobbyBroadcastEvent(SetLoginFieldsEvent(event a's UserName, its Password, false), true)`.
    BroadcastLoginFields,
    /// `LobbyFindUser(GUIString(new GUIStringData(event a's UserName)))`.
    FindUserOfEvent,
    /// `LobbyIsTOUNewer(LobbyUserTOU(a, 0), LobbyUserTOU(a, 1))`.
    UserTOUNewer,
    /// `((AuthContext*)a)->SetUserName(event b's UserName)`.
    AuthSetUserNameOf,
    /// `((AuthContext*)a)->SetPassword(event b's Password)`.
    AuthSetPasswordOf,
    // InitLogic's:
    /// `InitList(a)` (1 auth, 2 account, 3 firewall detect, 4 patch servers).
    InitListGet = 240,
    /// `((ServerContext*)a)->Clear()`.
    ServerClear,
    /// `WONFile(LobbyGetSysTOUPath()).GetModifyTime()`.
    SysTouModifyTime,
    /// `WONFile(LobbyGetGameTOUPath()).GetModifyTime()`.
    GameTouModifyTime,
    /// `LobbySetTOUTimes(a, b)`.
    SetTOUTimes,
    /// the lobby music `SetLooping(true)`.
    MusicSetLooping,
    /// the lobby music `Play()`.
    MusicPlay,
    /// the lobby music `Stop()`.
    MusicStop,
    /// an address with `SetRememberHostString(true)` (the original's unused local).
    RememberHostAddress,
    /// `LobbyGetDirServers()->RemoveAllAddresses()`.
    DirServersRemoveAll,
    /// `RustServerOp::NewHttpGet(std::string(a, b))`, held.
    HttpGetNew = 255,
    /// the HTTP get op `a`'s cache: the global cache in the WON directory.
    HttpGetSetCache,
    /// the HTTP get op `a`'s completion: `CrossPromotionImageCompletion`.
    HttpGetSetPromotionCompletion,
    /// `mHTTPSession->AddOp(a)`.
    SessionAddOp,
    /// `LoginInitStatusEvent(gLobbyResources[a], *(GUIString*)b, d & 1, d >> 8)` broadcast.
    InitStatusText,
    /// `LoginInitStatusEvent(gLobbyResources[a], gLobbyResources[c], d & 1, d >> 8)` broadcast.
    InitStatusRes,
    /// `LoginInitStatusEvent(gLobbyResources[a], gEmptyGUIString, d & 1, d >> 8)` broadcast.
    InitStatusEmpty,
    /// `((ServerContext*)a)->AddAddressesFromDir(op b's directory list c, NULL)`.
    ServerAddFromDir,
    /// `((ServerContext*)a)->NotifyFailed(op b's current address)`.
    ServerNotifyFailed,
    /// `mAcceptOp = new SocketOp(Accept, socket op a's socket)`.
    AcceptOpNewFrom,
    /// `mAcceptOp = new SocketOp(Accept, mFirewallSocket)`.
    AcceptOpNewFirewall,
    /// `RunOp(mAcceptOp, AcceptCompletion, gLobbyAcceptTimeout)`.
    AcceptOpRun,
    /// `mFirewallAddress = firewall op a's current address`.
    SetFirewallAddress,
    /// `LobbyGetRoomDirServers()`.
    RoomDirServersGet = 269,
    /// `new DNSTestOp(std::string((const char*)a, b))` (the config's first directory server), held.
    DnsOpNew,
    /// `RunTrackedOp(a, DNSCompletion, 0)`.
    RunTrackedDns,
    /// `RunTrackedOp(a, HTTPDocumentCompletion, 0)`.
    RunTrackedDocument,
    /// `RunTrackedOp(a, DirectoryCompletion, 0)`.
    RunTrackedDirectory,
    /// `RunTrackedOp(a, VersionCompletion, 0)`.
    RunTrackedVersion,
    /// `RunTrackedOp(a, FirewallCompletion, 0)`.
    RunTrackedFirewall,
    /// `RustServerOp::NewHttpDocument(std::string((const char*)b, c), a)` (the config's product), held.
    HttpDocNew,
    /// `((RustServerOp*)a)->SetBytes(EE_WON_HTTPDOC_CONFIG, std::string((const char*)b, c))` (the config's language).
    HttpDocSetConfig,
    /// `((RustServerOp*)a)->Set(EE_WON_HTTPDOC_SESSION, mHTTPSession)`.
    HttpDocSetSession,
    /// `new DetectFirewallOp(a)`, held.
    FirewallOpNew = 281,
    /// `((DetectFirewallOp*)a)->SetListenPort(LobbyGetLobbyPort())`.
    FirewallSetListenPort,
    /// `((DetectFirewallOp*)a)->SetDoListen(b != 0)`.
    FirewallSetDoListen,
    /// `((DetectFirewallOp*)a)->SetWaitForConnect(b != 0)`.
    FirewallSetWaitForConnect,
    /// `mAcceptOp.get() != NULL`.
    HasAcceptOp,
    /// `mAcceptOp->Kill(true)`.
    AcceptOpKill,
    /// `mAcceptOp->GetSocket() != NULL`.
    AcceptOpHasSocket,
    /// `mAcceptOp->GetSocket()->Close()`.
    AcceptOpCloseSocket,
    // 289, 290: the adapter dialog's reset and run, gone (P3-6 step 2: the dialog is asked, logicshell's `ask_adapter`)
    /// `((ServerContext*)a)->AddAddress(IPAddr(std::string((const char*)b, c)))` (a config server's name).
    ServerAddAddress = 291,
    /// `RustServerOp::NewRequest((EeWonReqOp*)b, (ServerContext*)a)`, held.
    RequestNew,
}

/// The inward calls (each a method of the logic, `a`..`c` its arguments).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonLogicCall {
    // ---- PingLogic
    /// `InitComponent`.
    PingInit = 1,
    /// `HandleUDPRecv(a)`.
    PingRecv = 3,
    /// `PingGameDone(a)`.
    PingDone,
    /// `GetNumPingsToDo()`.
    PingNumToDo,
    /// `PingGame(a, b, c)`.
    PingGame,
    /// `KillPings`.
    PingKill,
    /// the next request id (a member).
    PingNextId,
    /// the number of queued games (a member).
    PingPending,
    // ---- AccountLogic
    /// Open the selected account panel after checking the lobby version.
    AcctControl = 20,
    /// `ShowCredits()`.
    AcctCredits = 22,
    /// `ShowTOU()`: 0 or 1.
    AcctShowTOU,
    /// `CheckLoginStatus()`: 0 or 1.
    AcctCheckLogin,
    /// `mNeedTOU` (a member).
    AcctNeedTOU,
    /// `mLastUserName`'s length (a member).
    AcctLastNameLength,
    // ---- InitLogic
    /// `Init()`.
    InitInit = 40,
    /// `Start(a != 0)`.
    InitStart,
    /// `KillHook()`.
    InitKillHook,
    /// `KillFirewallTest()`.
    InitKillFirewall,
    /// Back, show the Internet screen or choose the network adapter.
    InitControl,
    /// the completions (`a` the op).
    InitDns = 46,
    InitDocument,
    InitPromotionImage,
    InitDirectory,
    InitVersion,
    InitAccept,
    InitFirewall,
    /// `mErrors` (a 0) or `mIgnoredErrors` (1) (members).
    InitField,
    /// TEST ONLY: marks online initialization complete (clears errors, enables login, broadcasts InitComplete).
    #[cfg(feature = "test_profile")]
    InitSimulateComplete = 61,
}

/// Which logic an object is.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLogicKind {
    Ping = 1,
    Account,
    Init,
}

/// The host: `(obj, op, a, b, c, d) -> result`.
pub type EeWonLogicHostFn =
    Option<fn(obj: *mut c_void, op: EeWonLogicOp, a: isize, b: isize, c: isize, d: isize) -> isize>;

/// `PingGameOp::CheckResponse`'s answer when a read went past the reply's end (the C++ rethrows
/// `ReadBufferException`).
pub const EE_WON_LOGIC_THREW: i64 = i64::MIN;

type Op = EeWonLogicOp;
type Res = EeWonLobbyRes;

const WS_SUCCESS: i64 = 0;
const WS_NONE: i64 = 100004;
const WS_DB_OUT_OF_DATE: isize = -2814;
const PING_NONE: u16 = 0xffff;
const PING_NOT_PINGED: u16 = 0xfffe;
const PING_QUEUED: u16 = 0xfffd;
const PING_DETAILS: u16 = 0xfffc;
const DIALOG_OK: isize = 100001;
const HTTPDOC_TYPE: isize = ee_won_net::httpdoc::EE_WON_HTTPDOC_TYPE as isize;
const HTTPDOC_STATUS: isize = ee_won_net::httpdoc::EE_WON_HTTPDOC_STATUS as isize;
const HTTPDOC_MODIFIED: isize = ee_won_net::httpdoc::EE_WON_HTTPDOC_MODIFIED as isize;
const HTTPDOC_TOU: isize = ee_won_net::httpdoc::EE_WON_HTTPDOC_TOU as isize;
const HTTPDOC_ADV: isize = ee_won_net::httpdoc::EE_WON_HTTPDOC_ADV as isize;
const OWNER_SYS: isize = 0;
const OWNER_GAME: isize = 1;
const DIR_LISTS: isize = ee_won_net::reqdir::EE_WON_REQOP_DIR_LISTS as isize;
const DIR_STATUS: isize = ee_won_net::reqdir::EE_WON_REQOP_DIR_STATUS as isize;
const ACCOUNT_NEWSLETTER: isize = ee_won_net::reqdir::EE_WON_REQOP_ACCOUNT_NEWSLETTER as isize;

/// The game, not a driver's world: the network core is bound (the game binds it with the lobby's WONAPICore, before
/// any logic exists). There the account flows' dialogs and status waits are asked or begun, not run.
fn in_game() -> bool {
    ee_won_net::cppnet::bound()
}

/// An account op a continuation holds (an op the `...New` ops answered held: the original's `SmartPtr` local), given
/// back when dropped.
struct HeldOp(WonObj);

impl HeldOp {
    /// The reference an op maker (`GetCertNew`, `CreateAccountNew`, ...) answered held, taken over.
    fn adopt(object: isize) -> Self {
        HeldOp(WonObj::from_addr(object as usize))
    }

    fn raw(&self) -> isize {
        self.0.addr() as isize
    }
}

impl Drop for HeldOp {
    fn drop(&mut self) {
        ee_won_net::cppnet::ref_release(self.0.ptr());
    }
}

/// A login's facts kept past its terms of use: the event, an administrator's `@`, the keys held at the click.
#[derive(Clone, Copy)]
struct Login {
    event: isize,
    admin: bool,
    key_mod: i32,
}

/// The account op `held` run behind the status box of the resource rows `title` and `details` in `mode`
/// (0: the box stays up with the op's result; 1: it ends on success), begun; `then` gets the lobby's AccountLogic
/// and the op once the box has ended (nothing without the lobby). The op is given back after `then`.
fn begin_account_wait(
    held: HeldOp,
    title: Res,
    details: Res,
    mode: i32,
    then: impl FnOnce(&EeWonLogic, &HeldOp) + Send + 'static,
) {
    crate::lobbyops::begin_with_status_mode(
        held.0,
        title,
        details,
        mode,
        Box::new(move || {
            if let Some(acct) = crate::lobbyprv::account() {
                then(&acct, &held);
            }
            drop(held);
        }),
    );
}

fn host_call(host: EeWonLogicHostFn, obj: *mut c_void, op: Op, a: isize, b: isize, c: isize, d: isize) -> isize {
    match host {
        Some(h) => h(obj, op, a, b, c, d),
        None => 0,
    }
}

/// A reader's next `n` bytes (the original's `ReadByte`/`ReadShort` read them; `None` where it threw).
fn take(r: &mut EeWonReadBuffer, n: u64) -> Option<&'static [u8]> {
    let at = r.take(n)?;
    // SAFETY: `take` checked the bytes are within the reader's live data
    Some(unsafe { std::slice::from_raw_parts(r.data.wrapping_add(at), n as usize) })
}

fn available(r: &EeWonReadBuffer) -> i64 {
    r.length as i64 - r.pos as i64
}

/// `wchar_t`s widened as the C++'s (unsigned 16-bit on Windows, signed 32-bit elsewhere).
///
/// # Safety
/// `p` holds `n` `wchar_t`s (or `n` is 0).
unsafe fn wide_units(p: isize, n: usize) -> Vec<i64> {
    if p == 0 || n == 0 {
        return Vec::new();
    }
    #[cfg(windows)]
    // SAFETY: the contract
    let v = unsafe { std::slice::from_raw_parts(p as *const u16, n) }.iter().map(|&u| u as i64).collect();
    #[cfg(not(windows))]
    // SAFETY: the contract
    let v = unsafe { std::slice::from_raw_parts(p as *const i32, n) }.iter().map(|&u| u as i64).collect();
    v
}

/// A start-up error's description: a resource string or a text an op made.
#[derive(Clone, Copy)]
enum Desc {
    Res(Res),
    Text(isize),
}

/// One logic object (its kind's members; the others stay at their defaults).
pub struct EeWonLogic {
    kind: EeWonLogicKind,
    obj: usize,
    host: EeWonLogicHostFn,
    // PingLogic
    next_id: SyncCell<u16>,
    pending: StateCell<VecDeque<isize>>,
    // AccountLogic
    last_user_name: StateCell<Vec<i64>>,
    need_tou: SyncCell<bool>,
    // InitLogic
    errors: SyncCell<i32>,
    ignored: SyncCell<i32>,
}

/// Typed shared reference to a logic object (`PingLogic`, `AccountLogic`, `InitLogic`).
#[derive(Clone)]
pub struct LogicRef(Arc<EeWonLogic>);

impl Deref for LogicRef {
    type Target = EeWonLogic;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl LogicRef {
    /// Creates a new logic of `kind` for `obj`.
    pub fn new(kind: EeWonLogicKind, obj: *mut c_void, host: EeWonLogicHostFn) -> Self {
        Self(Arc::new(EeWonLogic::new(kind, obj, host)))
    }

    /// Runs the shell's destructor (`release_all`).
    pub fn free(&self) {
        self.0.release_all();
    }
}

impl EeWonLogic {
    pub fn new(kind: EeWonLogicKind, obj: *mut c_void, host: EeWonLogicHostFn) -> Self {
        EeWonLogic {
            kind,
            obj: obj as usize,
            host,
            next_id: SyncCell::new(0),
            pending: StateCell::new(VecDeque::new()),
            last_user_name: StateCell::new(Vec::new()),
            need_tou: SyncCell::new(false),
            errors: SyncCell::new(0),
            ignored: SyncCell::new(0),
        }
    }

    fn op(&self, op: Op, a: isize, b: isize, c: isize, d: isize) -> isize {
        if let Some(r) = crate::lobbytext::logic_op(op, a, b) {
            return r;
        }
        if let Some(r) = crate::netlogicops::game_model_op(op, a, b) {
            return r;
        }
        // the compositions' calls out reach the texts, the games' members and the shell's runs too (in the game;
        // the host's otherwise)
        let obj = self.obj as *mut c_void;
        let out = |o: Op, a: isize, b: isize, c: isize, d: isize| {
            crate::lobbytext::logic_op(o, a, b)
                .or_else(|| crate::netlogicops::game_model_op(o, a, b))
                .or_else(|| crate::logicshell::logic_op(obj, o, a, b, c))
                .unwrap_or_else(|| host_call(self.host, obj, o, a, b, c, d))
        };
        if let Some(r) = crate::logicshell::logic_op(obj, op, a, b, c) {
            return r;
        }
        if let Some(r) = crate::netlogicops::game_logic_op(op, a, b, c, d, &out) {
            return r;
        }
        out(op, a, b, c, d)
    }

    fn op0(&self, op: Op) -> isize {
        self.op(op, 0, 0, 0, 0)
    }

    fn op1(&self, op: Op, a: isize) -> isize {
        self.op(op, a, 0, 0, 0)
    }

    fn op2(&self, op: Op, a: isize, b: isize) -> isize {
        self.op(op, a, b, 0, 0)
    }

    // ---- PingLogic

    fn ping_init(&self) {
        let manager = self.op0(Op::UdpManager);
        if manager != 0 {
            self.op1(Op::SetDefaultRecv, manager);
        }
    }

    /// `HandlePingRequest`: the hosted game's answer (a short request ends it where the original threw).
    fn ping_request(&self, reader: &mut EeWonReadBuffer, recv: isize) {
        let game = self.op0(Op::MyGame);
        if game == 0 || self.op1(Op::GameIsHost, game) == 0 {
            return;
        }
        let Some(id) = take(reader, 2) else { return };
        let id = [id[0], id[1]];
        let Some(kind) = take(reader, 1) else { return };
        let kind = kind[0];
        if self.op1(Op::GameType, game) != kind as isize {
            return;
        }
        if self.op1(Op::GameInProgress, game) != 0 && self.op0(Op::NoPingInProgress) != 0 {
            return;
        }
        let buffer = self.op0(Op::ReplyNew);
        let head = [8u8, id[0], id[1]];
        self.op(Op::BufAppend, buffer, head.as_ptr() as isize, 3, 0);
        let Some(flags) = take(reader, 1) else {
            self.op1(Op::BufFree, buffer);
            return;
        };
        let flags = flags[0] & 3;
        self.op(Op::BufAppend, buffer, &flags as *const u8 as isize, 1, 0);
        if flags & 1 != 0 {
            self.op2(Op::WriteSummary, game, buffer);
        }
        if flags & 2 != 0 {
            self.op2(Op::WriteDetails, game, buffer);
        }
        let manager = self.op0(Op::UdpManager);
        if manager != 0 {
            self.op(Op::ReplySend, manager, buffer, recv, 0);
        }
        self.op1(Op::BufFree, buffer);
    }

    fn ping_recv(&self, recv: isize) {
        if self.op1(Op::OpStatus, recv) as i32 != 0 || self.op1(Op::OpKilled, recv) != 0 {
            return;
        }
        let mut length = 0usize;
        let data = self.op2(Op::RecvMsg, recv, &mut length as *mut usize as isize);
        let mut reader = EeWonReadBuffer::new(data as *const u8, if data == 0 { 0 } else { length as _ });
        let Some(kind) = take(&mut reader, 1) else { return };
        if kind[0] as i8 == 7 {
            self.ping_request(&mut reader, recv);
        }
    }

    fn ping_done(&self, op: isize) {
        if self.op1(Op::OpKilled, op) != 0 {
            return;
        }
        let record = self.op1(Op::OpRecord, op) as *const EeWonPingOp;
        // SAFETY: the op's live record (the op is held by its completion)
        let record = unsafe { &*record };
        let ping = record.ping.get();
        let game = self.op1(Op::OpGame, op);
        if ping != PING_NONE {
            self.op1(Op::GameSetPingReplied, game);
        } else if record.retries.get() < 3 {
            record.retries.set(record.retries.get() + 1);
            let timeout = self.op0(Op::PingCeiling);
            self.op2(Op::RunTracked, op, timeout);
            return;
        }
        self.op2(Op::GameSetPing, game, ping as isize);
        let reply = record.reply.borrow().clone();
        if let Some(reply) = reply {
            let mut reader = EeWonReadBuffer::new(reply.as_ptr(), reply.len() as _);
            let flags = record.flags.get();
            let mut ok = true;
            if flags & 1 != 0 {
                ok = self.op2(Op::ReadSummary, game, &mut reader as *mut EeWonReadBuffer as isize) != 0;
            }
            if flags & 2 != 0 && ok {
                self.op2(Op::ReadDetails, game, &mut reader as *mut EeWonReadBuffer as isize);
            }
        }
        self.op1(Op::BroadcastGameChanged, game);
        self.op1(Op::NotifyPing, game);
        let maximum = self.op0(Op::ConnectionSpeed) as u16 as i64;
        loop {
            if self.pending.borrow().is_empty() {
                break;
            }
            if self.op0(Op::NumTracked) as i64 >= maximum && maximum != 0 {
                break;
            }
            let Some(next) = self.pending.borrow_mut().pop_front() else { break };
            if self.op1(Op::GameIsPinging, next) != 0 && self.op1(Op::GameQueryingDetails, next) == 0 {
                self.op2(Op::GameSetPing, next, PING_NOT_PINGED as isize);
                self.ping_game(next, false, true);
            }
            self.op1(Op::Release, next);
        }
    }

    fn ping_num_to_do(&self) -> isize {
        let pending = self.pending.borrow().len() as isize;
        pending + self.op0(Op::NumTracked) as i32 as isize
    }

    fn ping_game(&self, game: isize, details: bool, force: bool) {
        if game == 0 {
            return;
        }
        if self.op1(Op::GameInProgress, game) != 0 && self.op0(Op::NoPingInProgress) != 0 {
            return;
        }
        if details {
            if self.op1(Op::GameQueryingDetails, game) != 0 {
                return;
            }
        } else if self.op1(Op::GameIsPinging, game) != 0 {
            return;
        }
        if !force && !details {
            let maximum = self.op0(Op::ConnectionSpeed) as u16 as i64;
            if self.op0(Op::NumTracked) as i64 >= maximum && maximum > 0 {
                self.op2(Op::GameSetPing, game, PING_QUEUED as isize);
                self.op1(Op::NotifyPing, game);
                self.op1(Op::AddRef, game);
                self.pending.borrow_mut().push_back(game);
                return;
            }
        }
        let manager = self.op0(Op::UdpManager);
        if manager == 0 {
            return;
        }
        self.op2(Op::GameSetPing, game, if details { PING_DETAILS } else { PING_QUEUED } as isize);
        self.op1(Op::NotifyPing, game);
        let mut flags = 0isize;
        if self.op1(Op::GameType, game) == 3 {
            flags = 1;
        }
        if details {
            flags |= 2;
        }
        let id = self.next_id.get();
        self.next_id.set(id.wrapping_add(1));
        let op = self.op(Op::NewPingOp, game, id as isize, flags, manager);
        let timeout = self.op0(Op::PingCeiling);
        self.op2(Op::RunTracked, op, timeout);
        self.op1(Op::Release, op);
    }

    fn ping_kill(&self) {
        let pending: Vec<isize> = self.pending.borrow().iter().copied().collect();
        for &game in &pending {
            self.op2(Op::GameSetPing, game, PING_NOT_PINGED as isize);
        }
        let mut index = 0;
        while index < self.op0(Op::NumTracked) as i32 {
            let game = self.op1(Op::TrackedGame, index as isize);
            if game != 0 {
                self.op2(Op::GameSetPing, game, PING_NOT_PINGED as isize);
            }
            index += 1;
        }
        let cleared: Vec<isize> = self.pending.borrow_mut().drain(..).collect();
        for game in cleared {
            self.op1(Op::Release, game);
        }
        self.op0(Op::KillTracked);
    }

    // ---- AccountLogic
    //
    // In the game (the network core bound) the flows' out-of-date question, terms of use and status waits are asked
    // or begun, not run (P3-6): each flow goes on in a continuation once its dialog has ended, over the lobby's
    // AccountLogic found again (`lobbyprv::account`; none: the lobby has gone, and the flow with it). A driver's world
    // answers the old ops (`OutOfDateDialog`, `ShowTOU`, `CreateAccount`, `GetCert`, ...) at once, so the goldens'
    // runs are unchanged.

    fn check_login_status(&self) -> bool {
        if self.op0(Op::VersionStatus) as i32 as isize == WS_DB_OUT_OF_DATE {
            if in_game() {
                // the flow stops here as it did; an OK exits the lobby once the question has ended
                let rows = Res::LobbyContainer_VersionOutOfDataTitle_String as isize
                    | (Res::LobbyContainer_VersionOutOfDataDetails_String as isize) << 16;
                crate::lobbyops::begin_yes_no(
                    rows,
                    Box::new(|yes| {
                        if yes {
                            if let Some(acct) = crate::lobbyprv::account() {
                                acct.op1(Op::Exit, 3);
                            }
                        }
                    }),
                );
            } else if self.op0(Op::OutOfDateDialog) == DIALOG_OK {
                self.op1(Op::Exit, 3);
            }
            return false;
        }
        true
    }

    /// The view scrolls the lines loaded from CreditsDialog.cfg.
    fn show_credits(&self) {
        if in_game() {
            return crate::lanview::ask_input(crate::lanview::LobbyDialogKind::Credits, |_| {});
        }
        self.op0(Op::ShowCredits);
    }

    /// Resume the account logic only after the user has accepted or declined the terms.
    fn ask_tou(&self, then: impl FnOnce(&EeWonLogic, bool) + Send + 'static) {
        if in_game() {
            let paths = [crate::gameprv::tou_path(0), crate::gameprv::tou_path(1)];
            return crate::lanview::ask_terms(paths, move |accepted| {
                if let Some(acct) = crate::lobbyprv::account() {
                    then(&acct, accepted);
                }
            });
        }
        then(self, self.op0(Op::ShowTOU) as i32 == 1)
    }

    fn acct_control(&self, which: isize) {
        match which {
            1 => {
                if self.check_login_status() {
                    self.op1(Op::ShowScreen, 1);
                    self.need_tou.set(true);
                }
            }
            2 | 3 if self.check_login_status() => {
                self.op1(Op::ShowScreen, which);
            }
            _ => {}
        }
    }

    pub(crate) fn submit_account(&self, command: Command, values: crate::account_data::Fields) {
        let held = HeldRequest::new(values);
        self.account_command(held.raw(), command);
    }

    pub(crate) fn query_account(&self) {
        self.account_command(0, Command::Query);
    }

    fn account_command(&self, event: isize, kind: Command) {
        match kind {
            Command::Create => self.create_account(event),
            Command::LostPassword | Command::LostUsername => {
                let account = self.op0(Op::AccountServers);
                if account == 0 || !self.check_login_status() {
                    return;
                }
                let password = kind == Command::LostPassword;
                if in_game() {
                    return self.begin_email(password, event, account);
                }
                self.op2(if password { Op::RequestPasswordEmail } else { Op::RequestInfoEmail }, event, account);
            }
            Command::Login => self.login(event),
            Command::Query => {
                let account = self.op0(Op::AccountServers);
                let auth = self.op0(Op::AuthContext);
                if account == 0 || auth == 0 {
                    return;
                }
                if in_game() {
                    let op = HeldOp::adopt(self.op(Op::GetAccountNew, account, auth, 0, 0));
                    self.op(Op::OpSetNum, op.raw(), ACCOUNT_NEWSLETTER, 1, 0);
                    let (title, details) =
                        (Res::LobbyContainer_QueryAccountTitle_String, Res::LobbyContainer_QueryAccountDetails_String);
                    return begin_account_wait(op, title, details, 1, |acct, op| {
                        if acct.op1(Op::OpStatus, op.raw()) as i32 as i64 == WS_SUCCESS {
                            acct.op1(Op::BroadcastAccount, op.raw());
                        }
                    });
                }
                let op = self.op2(Op::QueryAccount, account, auth);
                if self.op1(Op::OpStatus, op) as i32 as i64 == WS_SUCCESS {
                    self.op1(Op::BroadcastAccount, op);
                }
                self.op1(Op::Release, op);
            }
            Command::Update => {
                let account = self.op0(Op::AccountServers);
                let auth = self.op0(Op::AuthContext);
                if account == 0 || auth == 0 {
                    return;
                }
                if in_game() {
                    let Some(newsletter) = with_fields(event, |v| v.newsletter) else {
                        return;
                    };
                    let op = HeldOp::adopt(self.op(Op::UpdateAccountNew, account, auth, event, 0));
                    self.op(Op::OpSetNum, op.raw(), ACCOUNT_NEWSLETTER, 1 | if newsletter { 0x10000 } else { 0 }, 0);
                    let (title, details) = (
                        Res::LobbyContainer_UpdateAccountTitle_String,
                        Res::LobbyContainer_UpdateAccountDetails_String,
                    );
                    return begin_account_wait(op, title, details, 0, |_, _| {});
                }
                self.op(Op::UpdateAccount, account, auth, event, 0);
            }
        }
    }

    /// The lost password's (`password`) or lost user name's e-mail request of the event `event` on the account
    /// servers `account`, its status wait begun (the game's).
    fn begin_email(&self, password: bool, event: isize, account: isize) {
        let Some(bytes) = with_fields(event, |v| if password { v.username.clone() } else { v.email.clone() }) else {
            return;
        };
        let (op, title, details) = if password {
            // the name's UTF-16 bytes, as WideAppendUtf16LE made them
            let name = crate::netlogicops::utf16le_of_wide_bytes(&bytes);
            let op =
                HeldOp::adopt(self.op(Op::PasswordEmailNew, name.as_ptr() as isize, name.len() as isize, account, 0));
            (op, Res::LobbyContainer_RetrievePasswordTitle_String, Res::LobbyContainer_RetrievePasswordDetails_String)
        } else {
            let op =
                HeldOp::adopt(self.op(Op::InfoEmailNew, bytes.as_ptr() as isize, bytes.len() as isize, account, 0));
            (op, Res::LobbyContainer_RetrieveUsernameTitle_String, Res::LobbyContainer_RetrieveUsernameDetails_String)
        };
        begin_account_wait(op, title, details, 0, |_, _| {});
    }

    fn create_account(&self, event: isize) {
        if !self.check_login_status() {
            return;
        }
        if !self.need_tou.get() {
            return self.create_account_accepted(event);
        }
        let held = HeldRequest::retain(event);
        self.ask_tou(move |acct, accepted| {
            if accepted {
                acct.need_tou.set(false);
                acct.create_account_accepted(event);
            }
            drop(held);
        });
    }

    /// CreateAccount after the terms of use: the account made on the account servers, behind its status box.
    fn create_account_accepted(&self, event: isize) {
        let servers = self.op0(Op::AccountServers);
        if servers == 0 {
            return;
        }
        if in_game() {
            let op = HeldOp::adopt(self.op(Op::CreateAccountNew, servers, event, 0, 0));
            let Some(held) = HeldRequest::retain(event) else { return };
            let (title, details) =
                (Res::LobbyContainer_CreateAccountTitle_String, Res::LobbyContainer_CreateAccountDetails_String);
            return begin_account_wait(op, title, details, 0, move |acct, op| {
                if acct.op1(Op::OpStatus, op.raw()) as i32 as i64 == WS_SUCCESS {
                    acct.op1(Op::AccountCreated, held.raw());
                }
            });
        }
        let op = self.op2(Op::CreateAccount, servers, event);
        if self.op1(Op::OpStatus, op) as i32 as i64 == WS_SUCCESS {
            self.op1(Op::AccountCreated, event);
        }
        self.op1(Op::Release, op);
    }

    fn login_name(&self, event: isize) -> Vec<i64> {
        let mut length = 0usize;
        let p = self.op2(Op::LoginName, event, &mut length as *mut usize as isize);
        // SAFETY: the event's live name
        unsafe { wide_units(p, length) }
    }

    fn login(&self, event: isize) {
        let auth = self.op0(Op::AuthContext);
        let key_mod = crate::lobbyqueue::key_mod();
        #[cfg(test)]
        let key_mod = if !ee_won_core::game::is_game() {
            let window = self.op0(Op::RootWindow);
            if auth == 0 || window == 0 {
                return;
            }
            self.op1(Op::KeyMod, window) as i32
        } else {
            key_mod
        };
        if auth == 0 {
            return;
        }
        if key_mod & 7 == 7 {
            self.show_credits();
            return;
        }
        let mut name = self.login_name(event);
        if name.is_empty() || !self.check_login_status() {
            return;
        }
        let mut admin = false;
        if name[0] == '@' as i64 {
            admin = true;
            self.op1(Op::LoginStripAt, event);
            name = self.login_name(event);
        }
        let login = Login { event, admin, key_mod };
        let differs = wide_compare_no_case(&name, &self.last_user_name.borrow()) != 0;
        if differs && self.op1(Op::UserNeedsTOU, event) != 0 {
            let held = HeldRequest::retain(event);
            return self.ask_tou(move |acct, accepted| {
                // the game's lobby AuthContext found again after the dialog (a driver's world answers at once)
                let auth = if in_game() { acct.op0(Op::AuthContext) } else { auth };
                if accepted && auth != 0 {
                    *acct.last_user_name.borrow_mut() = name;
                    acct.login_accepted(login, auth);
                }
                drop(held);
            });
        }
        if differs {
            *self.last_user_name.borrow_mut() = name;
        }
        self.login_accepted(login, auth);
    }

    /// Login after the terms of use: the credentials set on the AuthContext `auth`, the CD key checked, the
    /// certificate got behind the login status box, then the user saved and the Internet screen entered.
    fn login_accepted(&self, login: Login, auth: isize) {
        let Login { event, admin, key_mod } = login;
        self.op2(Op::SetCredentials, auth, event);
        if self.op0(Op::DoCDKeyCheck) != 0 && self.op0(Op::CDKeyValid) == 0 {
            self.op0(Op::InvalidCDKeyBox);
            return;
        }
        self.op2(Op::SetAdmin, auth, admin as isize);
        let enter = move |acct: &EeWonLogic, op: isize, auth: isize| {
            if acct.op1(Op::OpStatus, op) as i32 as i64 != WS_SUCCESS {
                return;
            }
            acct.op1(Op::AutoRefresh, auth);
            acct.op1(Op::LoginSaveUser, event);
            acct.op1(Op::BroadcastLobby, 100052);
            acct.op1(Op::EnterInternet, (key_mod & 4 == 0) as isize);
        };
        if in_game() {
            let op = HeldOp::adopt(self.op(Op::GetCertNew, auth, 0, 0, 0));
            let Some(held) = HeldRequest::retain(event) else { return };
            let (title, details) = (Res::LobbyContainer_LoginTitle_String, Res::LobbyContainer_LoginDetails_String);
            return begin_account_wait(op, title, details, 1, move |acct, op| {
                let auth = acct.op0(Op::AuthContext);
                if auth != 0 {
                    enter(acct, op.raw(), auth);
                }
                drop(held);
            });
        }
        let op = self.op1(Op::GetCert, auth);
        enter(self, op, auth);
        self.op1(Op::Release, op);
    }

    // ---- InitLogic

    fn init_status(&self, title: Res, desc: Option<Desc>, allow: bool, code: isize) {
        let (text, res) = match desc {
            Some(Desc::Text(t)) => (t, -1),
            Some(Desc::Res(r)) => (0, r as isize),
            None => (0, -1),
        };
        self.op(Op::InitStatus, title as isize, text, res, allow as isize | code << 8);
    }

    fn set_error(&self, error: i32, desc: Desc) -> bool {
        let e = flow::init_errors(error, self.ignored.get());
        self.errors.set(e.errors);
        if e.errors != 0 {
            self.init_status(Res::LobbyContainer_InitFailed_String, Some(desc), e.allow_ignore, 3);
            return true;
        }
        false
    }

    fn start(&self, retry: bool) {
        self.op1(Op::SetVersionStatus, WS_NONE as isize);
        self.errors.set(0);
        if self.op0(Op::CheckForInternet) != 0
            && flow::no_internet(true, self.op0(Op::HasInternet) != 0)
            && self.set_error(1, Desc::Res(Res::LobbyContainer_NoConnection_String))
        {
            return;
        }
        if !retry {
            self.op0(Op::ClearServerLists);
        }
        self.start_dns_test();
    }

    fn init(&self) {
        self.ignored.set(0);
        self.op0(Op::LoadPrefs);
        self.op0(Op::LoadTOUTimes);
        self.op0(Op::BindUdp);
        self.op1(Op::BroadcastLobby, 100052);
        let root = self.op0(Op::Root);
        if root == 0 {
            return;
        }
        self.op2(Op::EnableLogin, root, 0);
        self.op1(Op::Music, 0);
        if self.op0(Op::LobbyMusic) != 0 {
            self.op1(Op::Music, 1);
        } else {
            self.op1(Op::Music, 2);
        }
        self.start(false);
    }

    fn dns_done(&self, op: isize) {
        if self.op0(Op::DnsReady) == 0 {
            return;
        }
        if self.op1(Op::OpStatus, op) as i32 as i64 == WS_SUCCESS {
            self.op0(Op::FillDnsServers);
            if self.op0(Op::RoomDirEmpty) != 0 {
                self.op0(Op::ResetRoomDir);
            }
            self.op0(Op::StartDocuments);
            self.start_directory_query();
        } else {
            self.set_error(2, Desc::Res(Res::LobbyContainer_DNSLookupFailed_String));
        }
    }

    fn parse_promotion(&self, doc: &[u8]) {
        let (link, image) = flow::cross_promotion(doc);
        self.op2(Op::SetPromotionLink, link.as_ptr() as isize, link.len() as isize);
        if !image.is_empty() {
            self.op2(Op::FetchPromotionImage, image.as_ptr() as isize, image.len() as isize);
        }
    }

    fn handle_tou(&self, op: isize) {
        let mut system = 0i32;
        let mut game = 0i32;
        self.op2(Op::TOUTimes, &mut system as *mut i32 as isize, &mut game as *mut i32 as isize);
        let mut changed = false;
        for (owner, saved) in [(OWNER_SYS, system), (OWNER_GAME, game)] {
            let status = self.op(Op::OpNum, op, HTTPDOC_STATUS, owner, 0) as i32;
            let modified = self.op(Op::OpNum, op, HTTPDOC_MODIFIED, owner, 0) as i32;
            if flow::tou_saved(status, modified, saved) && self.op2(Op::SaveTOU, op, owner) != 0 {
                changed = true;
            }
        }
        if changed {
            self.op0(Op::LoadTOUTimes);
        }
    }

    fn document_done(&self, op: isize) {
        self.op1(Op::BroadcastDocument, op);
        match self.op(Op::OpNum, op, HTTPDOC_TYPE, 0, 0) {
            HTTPDOC_TOU => self.handle_tou(op),
            HTTPDOC_ADV => {
                // the game's document is read from the op's Rust op (R6 WON round 40: the C++ case's buffer died
                // before its bytes were read); a driver's through its host
                if let Some(doc) = crate::netlogicops::game_doc_bytes(op, OWNER_GAME) {
                    if flow::document_bytes(doc.len()) != 0 {
                        self.parse_promotion(&doc);
                        return;
                    }
                    self.op0(Op::BroadcastNoPromotion);
                    return;
                }
                let mut length = 0usize;
                let data = self.op(Op::DocBytes, op, OWNER_GAME, &mut length as *mut usize as isize, 0);
                if length != usize::MAX && flow::document_bytes(length) != 0 {
                    // SAFETY: the op's live document
                    let doc = unsafe { std::slice::from_raw_parts(data as *const u8, length) };
                    self.parse_promotion(doc);
                    return;
                }
                self.op0(Op::BroadcastNoPromotion);
            }
            _ => {}
        }
    }

    fn directory_done(&self, op: isize) {
        if self.op0(Op::DirReady) == 0 {
            return;
        }
        let status = self.op1(Op::OpStatus, op) as i32;
        if !flow::dir_answered(status) {
            let text = self.op2(Op::TextStatus, Res::LobbyContainer_DirLookupFailure_String as isize, status as isize);
            self.set_error(0x20, Desc::Text(text));
            self.op1(Op::TextFree, text);
            return;
        }
        let count = self.op(Op::OpNum, op, DIR_LISTS, 0, 0) as i32;
        for index in 0..count {
            if self.op(Op::OpNum, op, DIR_STATUS, index as isize, 0) != 0 {
                continue;
            }
            let target = flow::dir_request_target(index, self.op0(Op::HasAuthConfig) != 0);
            if target != 0 {
                self.op(Op::AddDirAddresses, target as isize, op, index as isize, 0);
            }
        }
        if self.op1(Op::ServerCount, 1) == 0 || self.op1(Op::ServerCount, 2) == 0 || self.op1(Op::ServerCount, 4) == 0 {
            self.op1(Op::DirNotifyFailed, op);
            let names = self.op1(Op::TextNew, -1);
            let errors = flow::missing_servers(
                self.op1(Op::ServerCount, 1) as usize,
                self.op1(Op::ServerCount, 2) as usize,
                self.op1(Op::ServerCount, 4) as usize,
            );
            if errors & 8 != 0 {
                self.op2(Op::TextAppendRes, names, Res::LobbyContainer_AuthServers_String as isize);
            }
            if errors & 4 != 0 {
                if self.op1(Op::TextLength, names) != 0 {
                    self.op1(Op::TextAppendComma, names);
                }
                self.op2(Op::TextAppendRes, names, Res::LobbyContainer_AccountServers_String as isize);
            }
            if errors & 0x10 != 0 {
                if self.op1(Op::TextLength, names) != 0 {
                    self.op1(Op::TextAppendComma, names);
                }
                self.op2(Op::TextAppendRes, names, Res::LobbyContainer_VersionServers_String as isize);
            }
            let description = self.op1(Op::TextNew, Res::LobbyContainer_NoServers_String as isize);
            self.op2(Op::TextAppendText, description, names);
            let stop = self.set_error(errors, Desc::Text(description));
            self.op1(Op::TextFree, description);
            self.op1(Op::TextFree, names);
            if stop {
                return;
            }
        }
        self.start_version_check();
        self.start_firewall_test();
    }

    fn version_done(&self, op: isize) {
        let root = self.op0(Op::Root);
        if root == 0 {
            return;
        }
        let status = self.op1(Op::OpStatus, op) as i32;
        self.op1(Op::SetVersionStatus, status as isize);
        let outcome = flow::version_outcome(status);
        if outcome != 0 {
            if outcome == 1 {
                self.op1(Op::VersionNotifyFailed, op);
            }
            let text =
                self.op2(Op::TextStatus, Res::LobbyContainer_VersionCheckFailure_String as isize, status as isize);
            self.set_error(0x40, Desc::Text(text));
            self.op1(Op::TextFree, text);
            return;
        }
        self.op2(Op::EnableLogin, root, 1);
        self.init_status(Res::LobbyContainer_InitComplete_String, None, false, 2);
    }

    fn accept_done(&self, op: isize) {
        if self.op1(Op::IsAcceptOp, op) == 0 {
            return;
        }
        self.op0(Op::ClearAcceptOp);
        let accepted = self.op1(Op::OpStatus, op) as i32 as i64 == WS_SUCCESS;
        let outcome = flow::accept_outcome(accepted, accepted && self.op1(Op::AcceptedFromFirewall, op) != 0);
        match outcome {
            0 | 1 => {
                self.op1(Op::SetBehindFirewall, (outcome == 0) as isize);
                self.op1(Op::BroadcastLobby, 100055);
            }
            _ => {
                self.op1(Op::RestartAccept, op);
            }
        }
    }

    fn firewall_done(&self, op: isize) {
        if self.op1(Op::OpStatus, op) as i32 as i64 == WS_SUCCESS {
            self.op1(Op::SetPublicAddress, op);
            if self.op0(Op::HasFirewallSocket) != 0 {
                self.op1(Op::StartAccept, op);
            }
        } else {
            self.op1(Op::SetBehindFirewall, 1);
        }
        self.op1(Op::BroadcastLobby, 100055);
    }

    fn start_dns_test(&self) {
        if self.op0(Op::DnsTestReady) == 0 {
            return;
        }
        self.init_status(Res::LobbyContainer_InitStart_String, None, false, 1);
        // TEST ONLY: the test profile never looks the master servers up (the WON servers are gone, and whether a
        // lookup fails, or how late, depends on the machine's network): the lookup fails at once, so every run's
        // lobby opens on Init Failed (the frozen references' state). The fixture's `woninternet 1` completes the
        // initialization instead. Only in the game: a driver's world (the goldens, the tests) runs the lookup's op.
        if cfg!(feature = "test_profile") && in_game() {
            self.set_error(2, Desc::Res(Res::LobbyContainer_DNSLookupFailed_String));
        } else {
            self.op0(Op::RunDnsTest);
        }
    }

    fn start_directory_query(&self) {
        let context = self.op0(Op::DirServers);
        if context == 0 {
            return;
        }
        self.init_status(Res::LobbyContainer_QueryingServers_String, None, false, 0);
        self.op1(Op::RunDirQuery, context);
    }

    fn start_version_check(&self) {
        if self.op0(Op::VersionReady) == 0 {
            return;
        }
        self.init_status(Res::LobbyContainer_CheckingVersion_String, None, false, 0);
        self.op0(Op::RunVersionCheck);
    }

    fn start_firewall_test(&self) {
        let firewall = self.op0(Op::FirewallServers);
        if firewall == 0 {
            return;
        }
        self.kill_firewall_test();
        self.op0(Op::ResetFirewallTest);
        self.op1(Op::RunFirewallDetect, firewall);
        self.op1(Op::BroadcastLobby, 100055);
        self.op0(Op::FirewallSocketNew);
        if self.op0(Op::FirewallBind) as i32 == 0 && self.op0(Op::FirewallListen) as i32 == 0 {
            return;
        }
        self.op0(Op::FirewallSocketDrop);
    }

    fn kill_firewall_test(&self) {
        self.op0(Op::KillAcceptOp);
        self.op0(Op::FirewallSocketDrop);
    }

    fn init_control(&self, which: isize) {
        match which {
            1 => {
                self.op1(Op::Exit, 0);
            }
            2 => {
                self.op0(Op::ShowInternet);
            }
            // the adapter dialog: asked in the game (its OK sets the adapter: `lanview::ask_adapter`); a test's
            // host runs it
            3 if ee_won_net::cppnet::bound() => crate::lanview::ask_adapter(),
            3 if self.op0(Op::AdapterDialog) == DIALOG_OK => {
                self.op0(Op::SetAdapter);
            }
            _ => {}
        }
    }

    pub(crate) fn init_warning(&self) -> Option<crate::lanview::InitWarning> {
        use crate::lanview::InitWarning;
        let current = flow::init_errors(self.errors.get(), self.ignored.get());
        if !current.allow_ignore {
            return None;
        }
        match current.errors {
            1 => Some(InitWarning::NoConnection),
            4 => Some(InitWarning::MissingAccountServer),
            5 => Some(InitWarning::Both),
            _ => None,
        }
    }

    pub(crate) fn ignore_warning(&self, warning: crate::lanview::InitWarning) -> bool {
        if self.init_warning() != Some(warning) {
            return false;
        }
        self.ignored.set(self.ignored.get() | self.errors.get());
        self.start(true);
        true
    }

    pub fn call(&self, call: EeWonLogicCall, a: isize, b: isize, c: isize) -> isize {
        type C = EeWonLogicCall;
        match call {
            C::PingInit => self.ping_init(),
            C::PingRecv => self.ping_recv(a),
            C::PingDone => self.ping_done(a),
            C::PingNumToDo => return self.ping_num_to_do(),
            C::PingGame => self.ping_game(a, b != 0, c != 0),
            C::PingKill => self.ping_kill(),
            C::PingNextId => return self.next_id.get() as isize,
            C::PingPending => return self.pending.borrow().len() as isize,
            C::AcctControl => self.acct_control(a),
            C::AcctCredits => self.show_credits(),
            C::AcctShowTOU => {
                // in the game asked, its answer going nowhere (the Internet screen's Terms of Use button)
                if in_game() {
                    self.ask_tou(|_, _| {});
                    return 0;
                }
                return (self.op0(Op::ShowTOU) as i32 == 1) as isize;
            }
            C::AcctCheckLogin => return self.check_login_status() as isize,
            C::AcctNeedTOU => return self.need_tou.get() as isize,
            C::AcctLastNameLength => return self.last_user_name.borrow().len() as isize,
            C::InitInit => self.init(),
            C::InitStart => self.start(a != 0),
            C::InitKillHook => {
                self.op0(Op::KillHttp);
                self.kill_firewall_test();
            }
            C::InitKillFirewall => self.kill_firewall_test(),
            C::InitControl => self.init_control(a),
            C::InitDns => self.dns_done(a),
            C::InitDocument => self.document_done(a),
            C::InitPromotionImage => {
                if self.op1(Op::OpStatus, a) as i32 as i64 == WS_SUCCESS {
                    self.op1(Op::PromotionImage, a);
                }
            }
            C::InitDirectory => self.directory_done(a),
            C::InitVersion => self.version_done(a),
            C::InitAccept => self.accept_done(a),
            C::InitFirewall => self.firewall_done(a),
            C::InitField => return if a == 0 { self.errors.get() } else { self.ignored.get() } as isize,
            #[cfg(feature = "test_profile")]
            C::InitSimulateComplete => {
                self.errors.set(0);
                let root = self.op0(Op::Root);
                if root != 0 {
                    self.init_status(Res::LobbyContainer_InitStart_String, None, false, 1);
                    self.op2(Op::EnableLogin, root, 1);
                    self.init_status(Res::LobbyContainer_InitComplete_String, None, false, 2);
                }
            }
        }
        0
    }

    /// The shell's destructor: the queued games' references given back.
    fn release_all(&self) {
        if self.kind == EeWonLogicKind::Ping {
            let games: Vec<isize> = self.pending.borrow_mut().drain(..).collect();
            for game in games {
                self.op1(Op::Release, game);
            }
        }
    }
}

/// `PingGameOp`'s members: the request id, the ping time (0xffff: no reply yet), the reply's flags (the request's
/// until a reply), the retries and the reply's bytes after its flags.
pub struct EeWonPingOp {
    /// the C++ op the host's calls get (a body's: set at its run, R6 WON lobby and network round 36)
    obj: Cell<*mut c_void>,
    host: EeWonLogicHostFn,
    /// `mGame` (a body's, a reference held; 0 for a driver's op, whose shell keeps it)
    game: isize,
    request_id: u16,
    ping: Cell<u16>,
    flags: Cell<u8>,
    retries: Cell<u16>,
    reply: RefCell<Option<Vec<u8>>>,
}

/// `PingGameOp`'s virtuals.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonPingOpCall {
    /// `RunHook()` (`a` the game).
    RunHook = 1,
    /// `CheckResponse(*(EeWonReadBuffer*)a)`: the status, or [`EE_WON_LOGIC_THREW`].
    CheckResponse,
    /// a member: 0 the request id, 1 the ping, 2 the flags, 3 the retries, 4 the reply's length (-1: none), 5 a
    /// body's game.
    Field,
}

impl EeWonPingOp {
    fn op(&self, op: Op, a: isize, b: isize) -> isize {
        // the game's references and its game's members are Rust's (netlogicops.rs), as the logic's own ops
        crate::netlogicops::game_prv_op(op, a, b, 0)
            .or_else(|| crate::netlogicops::game_model_op(op, a, b))
            .unwrap_or_else(|| host_call(self.host, self.obj.get(), op, a, b, 0, 0))
    }

    /// `r`: a body's request (the outgoing bytes set on it, R6 WON lobby and network round 40), else null (the
    /// host's `RequestSend`).
    fn run_hook(&self, game: isize, r: *const ee_won_net::udpops::EeWonUdpSendRecvOp) {
        let id = self.request_id.to_le_bytes();
        let kind = self.op(Op::GameType, game, 0) as u8;
        let request = [7u8, id[0], id[1], kind, self.flags.get()];
        self.ping.set(PING_NONE);
        if r.is_null() {
            self.op(Op::RequestSend, request.as_ptr() as isize, request.len() as isize);
        } else {
            // SAFETY: the body's live request
            unsafe { ee_won_net::udpops::ee_won_udpsendrecvop_set_outgoing_bytes(r, request.as_ptr(), request.len()) };
        }
    }

    /// The ping time: `WONTickCount() - GetStartTime()` on a body's op (`real`), else the host's `Elapsed`.
    fn elapsed(&self, real: bool) -> isize {
        if real {
            if let Some(start) = ee_won_net::cppcore::op_start_time(self.obj.get()) {
                return ee_won_net::ops::tick().wrapping_sub(start) as isize;
            }
        }
        self.op(Op::Elapsed, 0, 0)
    }

    fn check_response(&self, reader: &mut EeWonReadBuffer, real: bool) -> i64 {
        let Some(kind) = take(reader, 1) else { return EE_WON_LOGIC_THREW };
        if kind[0] != 8 {
            return WS_NONE;
        }
        let Some(id) = take(reader, 2) else { return EE_WON_LOGIC_THREW };
        // the signed ReadShort is compared with the unsigned member: ids from 0x8000 never match
        if i16::from_le_bytes([id[0], id[1]]) as i32 != self.request_id as i32 {
            return WS_NONE;
        }
        self.ping.set(self.elapsed(real) as u16);
        self.flags.set(0);
        if available(reader) <= 0 {
            return WS_SUCCESS;
        }
        let Some(flags) = take(reader, 1) else { return EE_WON_LOGIC_THREW };
        self.flags.set(flags[0]);
        let length = available(reader).max(0) as u64;
        let Some(rest) = take(reader, length) else { return EE_WON_LOGIC_THREW };
        *self.reply.borrow_mut() = Some(rest.to_vec());
        WS_SUCCESS
    }
}

// ---- ping op C ABI

/// A new ping op's members for `obj`.
#[cfg(test)]
pub(crate) fn ee_won_pingop_new(
    obj: *mut c_void,
    host: EeWonLogicHostFn,
    request_id: u16,
    flags: u8,
) -> *mut EeWonPingOp {
    Box::into_raw(Box::new(EeWonPingOp {
        obj: Cell::new(obj),
        host,
        game: 0,
        request_id,
        ping: Cell::new(0),
        flags: Cell::new(flags),
        retries: Cell::new(0),
        reply: RefCell::new(None),
    }))
}

// `PingGameOp::RunHook`: the request built and handed to the host (`RequestSend`), before the base's run
unsafe extern "C" fn ping_body_run(
    ctx: *mut c_void,
    op: *mut c_void,
    r: *const ee_won_net::udpops::EeWonUdpSendRecvOp,
) {
    // SAFETY: the body's contract: the op's live members
    let x = unsafe { &*(ctx as *const EeWonPingOp) };
    x.obj.set(op);
    x.run_hook(x.game, r);
}
// `PingGameOp::CheckResponse`
unsafe extern "C" fn ping_body_check(ctx: *mut c_void, op: *mut c_void, reader: *mut EeWonReadBuffer) -> i64 {
    // SAFETY: the body's contract: the op's live members and a live reader
    let x = unsafe { &*(ctx as *const EeWonPingOp) };
    x.obj.set(op);
    x.check_response(unsafe { &mut *reader }, true)
}
// `~PingGameOp`: the members freed, the game's reference given back
unsafe extern "C" fn ping_body_free(ctx: *mut c_void) {
    // SAFETY: the body's members, freed once
    let x = unsafe { Box::from_raw(ctx as *mut EeWonPingOp) };
    x.op(Op::Release, x.game, 0);
}

/// `PingGameOp(game, request id, flags)`'s body.
pub(crate) fn ee_won_pingop_body(
    game: isize,
    host: EeWonLogicHostFn,
    request_id: u16,
    flags: u8,
) -> ee_won_net::udpops::EeWonUdpBody {
    let x = Box::new(EeWonPingOp {
        obj: Cell::new(std::ptr::null_mut()),
        host,
        game,
        request_id,
        ping: Cell::new(0),
        flags: Cell::new(flags),
        retries: Cell::new(0),
        reply: RefCell::new(None),
    });
    x.op(Op::AddRef, game, 0);
    ee_won_net::udpops::EeWonUdpBody {
        kind: ee_won_net::udpops::EE_WON_UDP_BODY_PING,
        ctx: Box::into_raw(x) as *mut c_void,
        run: Some(ping_body_run),
        check: Some(ping_body_check),
        free: Some(ping_body_free),
        retry_limit: 0,
        timeout: 10000,
    }
}

/// The ping op's destructor.
///
/// # Safety
/// `p` came from [`ee_won_pingop_new`] (or is null), not used after.
#[cfg(test)]
pub(crate) unsafe fn ee_won_pingop_free(p: *mut EeWonPingOp) {
    if !p.is_null() {
        // SAFETY: the contract
        drop(unsafe { Box::from_raw(p) });
    }
}

/// A virtual of the ping op.
///
/// # Safety
/// `p` is a live ping op; for `CheckResponse`, `a` is a live reader.
pub(crate) unsafe fn ee_won_pingop_call(p: *const EeWonPingOp, call: EeWonPingOpCall, a: isize) -> i64 {
    // SAFETY: the contract
    let Some(x) = (unsafe { p.as_ref() }) else { return 0 };
    match call {
        EeWonPingOpCall::RunHook => {
            x.run_hook(a, std::ptr::null());
            0
        }
        // SAFETY: the contract
        EeWonPingOpCall::CheckResponse => x.check_response(unsafe { &mut *(a as *mut EeWonReadBuffer) }, false),
        EeWonPingOpCall::Field => match a {
            0 => x.request_id as i64,
            1 => x.ping.get() as i64,
            2 => x.flags.get() as i64,
            3 => x.retries.get() as i64,
            5 => x.game as i64,
            _ => x.reply.borrow().as_ref().map_or(-1, |r| r.len() as i64),
        },
    }
}

#[cfg(test)]
#[path = "logics_tests.rs"]
mod tests;
