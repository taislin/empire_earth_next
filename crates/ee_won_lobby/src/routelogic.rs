//! RoutingLogic, the Internet lobby's logic over WON's routing servers, as one Rust object (R6 WONLobby round 9):
//! the servers it is on and connecting to, the joined chat and game rooms, the idle and moderator state, the
//! server list's refresh time, and every method's decisions (the rooms' and players' notices, Quick Play, the
//! friends' searches, the chat commands, the moderation, the connect and join sequences).
//!
//! The C++ keeps `RoutingLogic` as the shell callers use (`NetLogic`'s vtable, `LobbyLogic`'s tracker and
//! completions, the server list and game list it owns, the dialogs' `SmartPtr`s, the game data type) and
//! forwards every method here. Every call on a C++ object (the model's servers, rooms, players, friends and games,
//! the routing connection and its ops, the dialogs, the events, the `Lobby*` helpers) is one op of the host in
//! `RoutingLogic.cpp`, the original's statements with no decision between them. The decisions over values
//! (room flags, Quick Play's rank, the friend search rule, the default server, the client flags) are `routing.rs`'s.
//!
//! Objects cross as pointers (`isize`). The servers, rooms, connection and wait op the logic holds are counted
//! references (`AddRef` / `Release`, `SmartPtr`'s order: the old one released before the new one is taken); an op
//! documented "held" returns one Rust gives back. Texts are `GUIString*`s the host makes and `TextFree` frees;
//! the text 0 is the empty string.

use std::ffi::c_void;
use std::ops::Deref;
use std::sync::Arc;

use ee_won_core::handles::SyncCell;

use crate::lanview::DialogAnswer;
use crate::resource::EeWonLobbyRes as Res;
use crate::routing;
use ee_won_net::rc::WonObj;
use ee_won_net::routecpp::Value;
use ee_won_net::routeop::{
    EE_WON_RTF_BY_WON_ID, EE_WON_RTF_CAPTAIN_ID, EE_WON_RTF_CLIENT_FLAGS, EE_WON_RTF_CLIENT_ID, EE_WON_RTF_FLAGS16,
    EE_WON_RTF_FLAGS8, EE_WON_RTF_GROUP_FLAGS, EE_WON_RTF_GROUP_ID, EE_WON_RTF_IS_CDKEY, EE_WON_RTF_JOIN_FLAGS,
    EE_WON_RTF_LEAVE_ON_CANCEL, EE_WON_RTF_LINK_ID, EE_WON_RTF_LIST_TYPE, EE_WON_RTF_MEMBER_FLAGS, EE_WON_RTF_ON,
    EE_WON_RTF_RECONNECT_ID, EE_WON_RTF_REGISTER_FLAGS, EE_WON_RTF_TIME, EE_WON_RTF_WON_ID, EE_WON_RTT_COMMENT,
    EE_WON_RTT_NAME, EE_WON_RTT_PASSWORD,
};

/// The host's ops. `a`..`e` are pointers or integers as each op says; `L` is the shell (`RoutingLogic*`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonRouteLogicOp {
    // ---- references, texts, lists (the golden counts AddRef, Release, TextFree and ListFree instead of tracing them)
    /// `((RefCount*)a)->AddRef()`.
    AddRef = 1,
    /// `((RefCount*)a)->Release()`.
    Release,
    /// `delete (GUIString*)a`.
    TextFree,
    /// `((GUIString*)a)->length()`.
    #[cfg(test)]
    TextLength,
    /// a list `a` the host made (`kind` b: 1 data objects, 2 directory entities, 3 a client iterator) deleted.
    ListFree = 5,
    /// text `a`'s (`GUIString*`, 0 the empty text) `wchar_t` unit count; its units written to `b` (`uint32_t`s)
    /// when not 0 (WONLobby round 14: the requests [`conn_request`] makes read their texts with it).
    TextUnits,

    // ---- the lobby
    /// `L->mKilled`.
    Killed = 10,
    /// `(int)((AsyncOp*)a)->GetStatus()`.
    OpStatus,
    /// `((AsyncOp*)a)->IsKilled()`.
    OpKilled,
    /// `((AsyncOp*)a)->Kill(true)`.
    OpKill,
    /// `((AsyncOp*)a)->Finish(WS_Success)`.
    OpFinish,
    /// `new AsyncOp`, held.
    AsyncOpNew,
    /// `L->RunOp((AsyncOp*)a, NULL, 0)`.
    RunOp,
    /// `LobbyRunOpWithStatus((AsyncOp*)a, LOBBY_STRING(b), LOBBY_STRING(c), d & 0xff, d >> 8)`.
    RunWithStatus,
    /// `time(NULL)`.
    Now,
    /// `WONTickCount()`.
    Tick,
    /// `GetLobbyWindow()->GetLastInputTick()`.
    LastInputTick,
    /// `LobbyBroadcastLobbyEvent(a, true)`.
    BroadcastLobby,
    /// a setting: 1 chat sounds, 2 staging sounds, 3 lobby sounds, 4 auto-ping games, 5 lobby music, 6 anonymous
    /// to friends, 7 filter dirty words, 8 on the Internet screen, 9 the user cancelled the last status op.
    Pref,
    /// `LobbyPlaySound(LOBBY_SOUND(a).get())`.
    Sound,
    /// `LobbyMessageBox(LOBBY_STRING(a), LOBBY_STRING(b))`.
    MessageBox,
    /// `LobbyDoErrorDialog(LOBBY_STRING(a), (WONStatus)b)`.
    ErrorDialog,
    /// `LobbyDoYesNoDialog(LOBBY_STRING(a), LOBBY_STRING(b), true)`.
    YesNo,
    /// a config exists (netlogicops.rs answers it from lobbyconf.rs in the game).
    HasConfig,
    /// the config's PingCeiling, or -1 without a config (answered as HasConfig).
    ConfigPingCeiling,
    /// `GetLobbyAuthContext()`.
    AuthContext,
    /// `((AuthContext*)a)->SetDoAutoRefresh(false)`.
    AuthStopRefresh,
    /// `GetMyLobbyGame()`.
    MyGame,
    /// `GetMyLobbyClient()`.
    MyClient,
    /// `LobbyGetChatCommandParser()`.
    Parser,
    /// a lobby call: 1 `LobbyKillPings(NULL)`, 2 `LobbyGameDisconnected(b != 0)`, 3 `LobbyLeaveGame(b != 0)`
    /// (its result), 4 `LobbyShowLobbyTab()`, 5 `LobbyHostGame()`, 6 `LobbyGetNumPingsToDo()`, 7 `LobbyLogout(false)`,
    /// 8 `LobbyShowInternetScreen()`.
    Lobby,
    /// `LobbyHandleStagingMessage(((RoutingOp*)a)->GetData().get(), (LobbyClient*)b)`.
    HandleStaging,
    /// `LobbyClientLeftGame((LobbyClient*)a)`.
    ClientLeftGame,
    /// `LobbyClientKicked((LobbyClient*)a, b != 0)`.
    ClientKicked,
    /// `LobbyKickClient((LobbyClient*)a, b != 0)`.
    KickClient,
    /// `LobbyPingGame((LobbyGame*)a, false)`.
    PingGame,
    /// `LobbyJoinGame((LobbyGame*)a)`.
    JoinGame,
    /// `LobbySetClientBlocked((LobbyClient*)a, b != 0, 4)`.
    SetBlocked,
    /// `LobbySetClientIgnored((LobbyClient*)a, b != 0, 4)`.
    SetIgnored,
    /// `LobbySetLastRoom(((LobbyServer*)a)->GetName(), ((LobbyGroup*)b)->GetName())`.
    SetLastRoom,
    /// `LobbyGetReconnectId(((LobbyServer*)a)->GetAddress())`.
    ReconnectId,
    /// `LobbySetReconnectId(((LobbyServer*)a)->GetAddress(), b)`.
    SetReconnectId,
    /// `new ClientOptionsPopup` held by a `SmartPtr`, `Init(a, b, c)`, `LobbyOpenPopup(it, PopupFlag_StandardPopup,
    /// -1, -1)`.
    #[cfg(test)]
    ClientOptions,
    /// `new FriendOptionsPopup`, `Init(a, b)`, opened as `ClientOptions`.
    #[cfg(test)]
    FriendOptions,

    // ---- the model
    /// a server's (`a`) value: 0 `GetClients().get()`, 1 `GetConnection().get()`, 2 `GetMyClient()`, 3
    /// `GetMyClientId()`, 4 `GetName() == LobbyGetLastServerName()`, 5 `GetNumClients()`, 6
    /// `HasAddress(the config's language)` (modelobj.rs), 7 `IsConnected()`, 8 `GetGroupCount()`, 9
    /// `GetQueryingGroups()`, 10 `GetLastPing()`.
    ServerNum = 50,
    /// `((LobbyServer*)a)->FindClientByWONId(b)`.
    ServerFindByWonId,
    /// `((LobbyServer*)a)->GetGroup(b)`.
    ServerGroup,
    /// `((LobbyServer*)a)->GetClient(b)`.
    ServerClient,
    /// `((LobbyServer*)a)->GroupAt(b)`.
    ServerGroupAt,
    /// `((LobbyServer*)a)->AddClientToGroup((LobbyClient*)b, (unsigned char)c, (LobbyGroup*)d)`.
    ServerAddClientToGroup,
    /// `((LobbyServer*)a)->AddGroup(((RoutingOp*)b)->GetGroupInfo().get())`.
    ServerAddGroup,
    /// `((LobbyServer*)a)->AddClient(((RoutingOp*)b)->GetClientInfo().get())`.
    ServerAddClient,
    /// `((LobbyServer*)a)->RemoveGroup(b)`, held.
    ServerRemoveGroup,
    /// `((LobbyServer*)a)->RemoveClient(b)`, held.
    ServerRemoveClient,
    /// `((LobbyServer*)a)->RemoveClientFromGroup(b, (LobbyGroup*)c)`, held.
    ServerRemoveClientFromGroup,
    /// a server's (`a`) call: 1 `Disconnect()`, 2 `GetClients()->ClearInvited()`, 3 `UpdateFriends()`, 4
    /// `ClearGroups()`, 5 `SetQueryingGroups(c != 0)`, 6 `SetLastPing(c)`, 7 `SetMyClientId(c)`, 8
    /// `SetConnection((RoutingConnection*)c)`.
    ServerDo,
    /// `RoutingClientMap m; ((RoutingOp*)b)->GetClients(m); ((LobbyServer*)a)->SyncClients(m)`.
    ServerSyncClients,
    /// `RoutingGroupMap m; ((RoutingOp*)b)->GetGroups(m); ((LobbyServer*)a)->SyncGroups(m, c != 0)`.
    ServerSyncGroups,
    /// `((LobbyFriend*)a)->GetAddress() == ((LobbyServer*)b)->GetAddress()`.
    FriendAtServer,
    /// `L->mServerList`'s: 0 `GetCount()`, 1 `IsEmpty()`.
    ListNum,
    /// `L->mServerList->ServerAt(a)`.
    ListAt,
    /// `L->mServerList->AddressAt(a) == ((LobbyServer*)b)->GetAddress()`.
    ListAddressIs,
    /// a group's (`a`) value: 0 `GetId()`, 1 `IsGameGroup()`, 2 `IsPublicChatGroup()`, 3 `GetNumClients()`, 4
    /// `IsPasswordProtected()`, 5 `IsAskToJoin()`, 6 `GetCaptainId()`, 7 `GetName().length()`, 8
    /// `GetName() == LobbyGetLastRoomName()`, 9 `GetClients().get()`.
    GroupNum,
    /// `((LobbyGroup*)a)->FindClient(b)`.
    GroupFindClient,
    /// `((LobbyGroup*)a)->SetCaptain(b, (LobbyClient**)c)`.
    GroupSetCaptain,
    /// a client's (`a`) value: 0 `GetClientId()`, 1 `GetWONUserId()`, 2 `IsFriend()`, 3 `IsAnonymous()`, 4
    /// `IsIgnored()`, 5 `IsBlocked()`, 6 `IsInChatGroup()`, 7 `GetChatGroupId()`, 8 `IsInGameGroup()`, 9
    /// `GetGameGroupId()`, 10 `IsAway()`, 11 `IsModerator()`, 12 `IsAdmin()`, 13 `GetCDKeyId()`.
    ClientNum,
    /// a client's (`a`) call: 1 `SetMemberFlags((unsigned char)c, d != 0)`, 2 `SetClientFlags(c)`, 3
    /// `SetIsFriend(c != 0)`, 4 `SetInvited(c != 0)`.
    ClientDo,
    /// `((LobbyClient*)a)->IsTeammate((LobbyClient*)b)`.
    ClientIsTeammate,
    /// a friend's (`a`) value: 0 `GetFlags()`, 1 `GetLastLocate()`, 2 `GetUserId()`, 3 `GetAnonymous()`, 4
    /// `GetLastSearch()`, 5 `GetSearchStart()`.
    FriendNum,
    /// a friend's (`a`) call: 1 `SetAnonymous(c != 0)`, 2 `SetStatusFromClient((LobbyClient*)c)`, 3
    /// `SetLocation(server c's address, its name, d)`, 4 `ClearLocation()`, 5 `StartLocate(c)`, 6
    /// `SetLastSearch(c)`, 7 `EndLocate(c)`.
    FriendDo,
    /// `LobbyFindFriend(a)`.
    FindFriend,
    /// `LobbyAddFriend(((LobbyClient*)a)->GetName(), ((LobbyClient*)a)->GetWONUserId())`.
    AddFriendOfClient,
    /// `LobbyAddFriend(*(GUIString*)a, b)`.
    AddFriendNamed,
    /// `LobbyRemoveFriend(a)`.
    RemoveFriend,
    /// `LobbyGetFriendCount()`.
    FriendCount,
    /// `LobbyGetFriendAt(a)`.
    FriendAt,
    /// a game's (`a`) value: 0 `GetAskToJoin()`, 1 `GetInviteOnly()`, 2 `GetGameType()`, 3 `GetGroupId()`, 4
    /// `GetIsHost()`, 5 `GetIsFiltered()`, 6 `GetHasPassword()`, 7 `CanJoin()`, 8 `GetPing()`, 9 `GetSkill()`.
    GameNum,
    /// a game's (`a`) call: 1 `SetGroupId(c)`, 2 `SetClients((LobbyClientList*)c)`, 3 `SetInvited(c != 0)`, 4
    /// `ReadGroup((LobbyGroup*)c)`.
    GameDo,
    /// `((LobbyGame*)a)->ReadSummaryBuffer(((RoutingOp*)b)->GetData().get())`.
    GameReadSummary,
    /// `new GUIString(((LobbyGame*)a)->GetName())` (b 0) or its `GetPassword()` (b 1).
    GameText,
    /// `LobbyGame::CreateGame(LobbyGameType_Internet)`, held.
    GameCreate,
    /// `L->mGameList`'s call: 1 `Clear()`, 2 `Rewind()`, 3 `HasMore()`, 4 `Next()`, 5 `GetGame(b)`, 6
    /// `AddGame((LobbyGame*)b)`, 7 `RemoveGame(b)` (held), 8 `GetOrCreateGame(b, (bool*)c)`.
    GameList,

    // ---- the routing ops and connection
    /// `((RoutingOp*)a)->Num(b)`.
    RNum = 100,
    /// `((RoutingOp*)a)->SetNum(b, c)`.
    RSetNum,
    /// `((RoutingOp*)a)->SetText(b, text c)`.
    RSetText,
    /// `((RoutingOp*)a)->DataType() == L->mGameDataType`.
    RIsGameData,
    /// `((RoutingOp*)a)->Recipients()`'s front, or -1 when empty.
    RRecipient,
    /// `((RoutingOp*)a)->mConnection.get()`.
    RConnection,
    /// `new RoutingOp((RoutingConnection*)a, (RoutingOpType)b)`, held.
    RNew,
    /// `((RoutingOp*)a)->GetDataObjects(list)` into a new list (held: `ListFree` kind 1); its size.
    RDataObjects,
    /// the data object `b` of list `a`: its `mLinkId`.
    DataObjectLink,
    /// `((LobbyGame*)a)->ReadSummaryBuffer(list b's object c's mData.get())`.
    GameReadDataObject,
    /// `(intptr_t)static_cast<RefCount*>(((SocketOp*)a)->GetSocket())`.
    OpSocket,
    /// `new RoutingConnection`, held.
    ConnNew,
    /// a connection's (`a`) call: 1 `SetAuth((AuthContext*)b, AUTH_TYPE_PERSISTENT)`, 2 the twenty notification
    /// completions (`SetOpCompletion(type, new RoutingOpCompletion(code, L))`), 3 `SetCloseCompletion(new
    /// LogicCompletion<RoutingLogic>(&RoutingLogic::ConnectionClosed, L))`, 4 `SubscribeDataObject(0xffff,
    /// L->mGameDataType, false, new RoutingOpCompletion(21, L))`, 5 `IsConnected()`, 6 `AbortServerShutdown(NULL)`,
    /// 7 `BecomeModerator(b != 0, NULL)`, 8 `LeaveGroup(b, NULL)`, 9 `CancelJoinGroup(b, true, NULL)`, 10
    /// `ReplaceDataObject(b, L->mGameDataType, gEmptyWideString, NULL)`.
    ConnDo,
    /// `((RoutingConnection*)a)->SendData((const ByteBuffer*)b, 0, c, NULL)`.
    ConnSendData,
    /// `WriteBuffer w(0, true); ((LobbyGame*)b)->WriteSummary(w); ((RoutingConnection*)a)->CreateDataObject(true,
    /// c, L->mGameDataType, gEmptyWideString, w.ToByteBuffer(true).get(), NULL)`.
    ConnAdvertise,
    /// `((RoutingConnection*)a)->SetClientFlags(b, c, d, e, NULL)`.
    ConnSetClientFlags,
    /// `((RoutingConnection*)a)->SetGroupFlags(b, c, d, 0, 0, NULL)`.
    ConnSetGroupFlags,
    /// `((RoutingConnection*)a)->BanClient(b & 0xffff, b >> 16 != 0, c, text d, e, NULL)`.
    ConnBan,
    /// `((RoutingConnection*)a)->MuteClient(b & 0xffff, b >> 16 != 0, c, text d, e, NULL)`.
    ConnMute,
    /// `((RoutingConnection*)a)->BanClientByWONId(b, false, 0, std::wstring(gEmptyWideString), c, NULL)`.
    ConnBanByWonId,
    /// `((RoutingConnection*)a)->MuteClientByWONId(b, false, 0, std::wstring(gEmptyWideString), c, NULL)`.
    ConnMuteByWonId,
    /// `((RoutingConnection*)a)->AcceptClient(b, c, d != 0, gEmptyWideString, NULL)`.
    ConnAccept,
    /// `((RoutingConnection*)a)->InviteClient(b, c, d != 0, text e, NULL)`.
    ConnInvite,
    /// `((RoutingConnection*)a)->SendChat(text b, c, d, NULL)`.
    ConnSendChat,
    /// `((RoutingConnection*)a)->SendChatTo(text b, c, the d ids at e (uint16_t), NULL)`.
    ConnSendChatTo,
    /// `((RoutingConnection*)a)->SendServerAlert(text b, NULL)`.
    ConnAlert,
    /// `((RoutingConnection*)a)->StartServerShutdown(text b, c, NULL)`.
    ConnStartShutdown,
    /// `new ServerConnectionConnectOp((RoutingConnection*)a, ((LobbyServer*)b)->GetAddress())`, held.
    ConnectOpNew,

    // ---- the parser, the events, the dialogs
    /// the parser's (`a`) value: 0 `GetRoomFlags()`, 1 `GetCommand()`, 2 `GetDuration()`, 3 `GetTarget()`, 4
    /// `GetClients()`.
    ParserNum = 140,
    /// `new GUIString(((ChatCommandParser*)a)->GetText())`.
    ParserText,
    /// `((ChatCommandParser*)a)->SetInput(((LobbyClient*)b)->GetName())`.
    ParserSetInput,
    /// `new LobbyClientIterator((LobbyClientList*)a)` (held: `ListFree` kind 3).
    IterNew,
    /// the iterator's `HasMore()`.
    IterHasMore,
    /// the iterator's `Next()`.
    IterNext,
    /// an event's (`a`) member: 1 the accept's `mClient.get()`, 2 its `mAccepted`, 3 the friend action's
    /// `mFriend.get()`, 4 its `mAction`, 5 its `mValue`, 6 the jump's `mGroupId`, 7 Quick Play's `mGameType`, 8 the
    /// client action's `GetRoomSpec()`, 9 its `GetClient()`, 10 its `GetAction()`, 11 the join room's `mGroupId`, 12
    /// the join friend's room `mFriend.get()`, 13 `mComponent`.
    #[cfg(test)]
    EventNum,
    /// `L->GetServer(event a's mAddress)` (a create room, join room or query server groups event).
    #[cfg(test)]
    EventServer,
    /// `((LobbyServer*)b)->GetAddress() == ((JumpToRoomEvent*)a)->mAddress`.
    #[cfg(test)]
    EventAddressIs,
    /// `((LobbyGame*)a)->GetName() == ((JumpToRoomEvent*)b)->mRoomName`.
    #[cfg(test)]
    GameNameIsEvent,
    /// the friend's (`a`) `GetAddress().IsValid()`.
    FriendAddressValid = 150,
    /// `L->GetServer(((LobbyFriend*)a)->GetAddress())`.
    FriendServer,
    /// `LobbyDoDialog(dialog a)` (1 add friend, 2 admin action, 3 bad user, 4 create room, 5 password).
    DialogDo,
    /// dialog a's `Reset`: create room `Reset(b != 0)`, password `Reset()`, admin action `Reset(b, (LobbyClient*)c)`,
    /// add friend `Reset()`.
    DialogReset,
    /// a dialog's text, new: 1 the create room's `GetRoomName()`, 2 its `GetPassword()`, 3 the password's
    /// `GetPassword()`, 4 the admin action's `GetExplanation()`, 5 the add friend's `GetName()`.
    DialogText,
    /// a dialog's value: 1 the admin action's `GetApplyToServer()`, 2 its `GetNumSeconds()`.
    #[cfg(test)]
    DialogNum,
    /// `RoutingBadUserList l; ((RoutingOp*)a)->GetBadUsers(l); L->mBadUserDialog->SetUserList(l, b != 0)`.
    #[cfg(test)]
    BadUserSet = 157,
    /// `L->mBadUserDialog->GetIds(ids)`, each pushed to sink `a` by `ee_won_routelogic_push`.
    #[cfg(test)]
    BadUserIds,

    // ---- the events broadcast (`LobbyBroadcastEvent(new ..., true)`)
    /// `ClientChangedEvent((LobbyClient*)a, b, c)`.
    EvClientChanged = 170,
    /// `GroupChangedEvent((LobbyGroup*)a, (LobbyServer*)b, c)`.
    EvGroupChanged,
    /// `FriendChangedEvent((LobbyFriend*)a, b)`.
    EvFriendChanged,
    /// `AnnounceFriendEvent((LobbyFriend*)a, b, c)`.
    EvAnnounceFriend,
    /// `AnnounceClientLocationEvent((LobbyClient*)a, chat group b's name, game group c's name (empty for NULL), d)`.
    EvAnnounceClient,
    /// `GameChangedEvent((LobbyGame*)a, b)`.
    EvGameChanged,
    /// `GroupInvitationEvent(4, game a's name, its group id, (LobbyClient*)b, c != 0, op d's comment, false)`.
    EvInvitationRecv,
    /// `GroupInvitationEvent(4, group a's name, its id, (LobbyClient*)b, c != 0, text d, true)`.
    EvInvitationSent,
    /// `GroupJoinAttemptEvent(6, (LobbyClient*)a, op b's comment)`.
    EvJoinAttempt,
    /// `RecvChatEvent(a, b, (LobbyClient*)c, op d's text, (LobbyClient*)e)`.
    EvRecvChat,
    /// `AlertEvent(4, a, a == 1 ? op b's time : 0, op b's text)`.
    EvAlert,
    /// `ClientModeratedEvent((LobbyClient*)a, b, the name of c (a group when d & 0x100, else a server), d & 0xff,
    /// op e's time, true, op e's comment)`.
    EvModerated,
    /// `LeftRoomEvent(a, b != 0, c != 0)`.
    EvLeftRoom,
    /// `SyncGameListEvent(L->mGameList.get())`.
    EvSyncGameList,
    /// `JoinedRoomEvent(server a's name, group b's name, c, server a's my client id, group b's clients)`.
    EvJoinedRoom,
    /// `ServerChangedEvent((LobbyServer*)a, b)`.
    EvServerChanged,
    /// `SetChatInputEvent(2, client a's name, b, false)`.
    #[cfg(test)]
    EvSetChatInput,
    /// `LobbySendEventTo(new ChatCommandErrorEvent(LOBBY_STRING(RoutingLogic_NotCaptain_String)), (Component*)a)`.
    EvNotCaptain = 187,

    // ---- the friends' searches, the server and room lists
    /// `LobbyGetUDPManager()`.
    UdpManager = 200,
    /// `new RoutingGetUserStatusOp(L->mServerList->AddressAt(a), (UDPManager*)b)`, held.
    StatusOpNew,
    /// `((RoutingGetUserStatusOp*)a)->AddWONUserId(b)`.
    StatusOpAddId,
    /// `((RoutingGetUserStatusOp*)a)->SetFriendStatusMap(the c ids at b, each 0)`.
    StatusOpSetMap,
    /// `L->RunOp((AsyncOp*)a, new LogicCompletion<RoutingLogic>(&RoutingLogic::GetUserStatusComplete, L), 10000)`.
    StatusOpRun,
    /// `L->mServerList->FindServer(((RoutingGetUserStatusOp*)a)->GetDestAddr())`.
    StatusOpServer,
    /// `((RoutingGetUserStatusOp*)a)->GetFriendStatusMap()`, each pair pushed to sink `b` (id, status).
    StatusOpMap,
    /// `LobbyGetAccountServers()`.
    AccountServers,
    /// the add-friend lookup: `GetUserIdFromNameOp` of text `b` on servers `a`, run behind its status box; its user
    /// id (its status in `*(int*)c`).
    UserIdLookup,
    /// `LobbyGetServerList()`.
    LobbyServerList,
    /// `((LobbyServerList*)a)->FindServer(((RustServerOp*)b)->GetAddr())`.
    ServerListFind,
    /// a connection-less group list op over `RustServerOp` b's replies, its groups into server a
    /// (`SyncGroups(m, false)`).
    SyncGroupsOfQuery,
    /// `RustServerOp::NewGroupListReq(server a's address, 0x29)` run tracked with
    /// `LogicCompletion<RoutingLogic>(&RoutingLogic::QueryServerGroupsDone, L)`.
    GroupQueryRun,
    /// `LobbyGetRoomDirServers()`, held.
    RoomDirServers,
    /// `RustServerOp::NewGetDir(context a, config's mProductDirectory, 0x04000622, {"_C", "_L"})`, held, run behind
    /// the getting-rooms status box.
    DirOpRun,
    /// op `a`'s `GetEntities(EE_WON_REQOP_DIR_LIST)` as a new list (held: `ListFree` kind 2); 1 if empty.
    DirEntities,
    /// `((ServerContext*)a)->NotifyFailed(((RustServerOp*)b)->GetCurAddr())`.
    DirNotifyFailed,
    /// `L->mServerList->UpdateFromDirectory(list a)`.
    DirUpdate,

    // ---- the host's one-statement cases the moved cases' statements became (R6 WON round 32: netlogicops.rs
    // composes them in the model mode)
    /// `RC(a)->SetAuth((AuthContext*)b, AUTH_TYPE_PERSISTENT)`.
    ConnSetAuth = 300,
    /// `RC(a)->SetOpCompletion(b, new RoutingOpCompletion(c, L))`.
    ConnSetNotice,
    /// `RC(a)->SetCloseCompletion(new LogicCompletion<RoutingLogic>(&RoutingLogic::ConnectionClosed, L))`.
    ConnSetClose,
    /// `SubscribeDataObject(0xffff, L->mGameDataType, false, new RoutingOpCompletion(21, L))` on connection `a`.
    ConnSubscribeGames,
    /// `RC(a)->IsConnected()`.
    ConnIsConnected,
    /// `RustServerOp::NewRequest(ee_won_reqop_user_id(a, b), (ServerContext*)c)`, held.
    UserIdOpNew,
    /// the user id op `a`'s id (`ee_won_hostop_num(.., EE_WON_REQOP_USER_ID, 0)` as an `unsigned long`).
    OpUserId,
    /// `RustServerOp::NewGetDir(context a, std::wstring((const wchar_t*)b, c), 0x04000622, {"_C", "_L"}, 2)` (the
    /// config's product directory), held.
    DirOpNew,
    /// `new WriteBuffer(0, true)`.
    BufNew,
    /// `GM(a)->WriteSummary(*(WriteBuffer*)b)`.
    GameWriteSummary,
    /// `CreateDataObject(true, c, L->mGameDataType, gEmptyWideString, buffer b's bytes, NULL)` on connection `a`.
    ConnCreateGameObject,
    /// `delete (WriteBuffer*)a`.
    BufFree,
    /// the user status op `a`'s Rust object (`EeWonUserStatus*`).
    StatusOpRust = 314,
    /// `ClientModeratedEvent(C(a), b, G(c)->GetName(), d, op e's time, true, op e's comment)` broadcast.
    EvModeratedGroup,
    /// `ClientModeratedEvent(C(a), b, S(c)->GetName(), d, op e's time, true, op e's comment)` broadcast.
    EvModeratedServer,
    /// `delete (DirEntityList*)a`.
    DirListFree,
    /// `delete (LobbyClientIterator*)a`.
    IterFree,
    /// `AlertEvent(4, a, op b's time, op b's text)` broadcast.
    EvAlertTimed,
    /// `AlertEvent(4, a, 0, op b's text)` broadcast.
    EvAlertPlain,
    /// `new DirEntityList(op a's GetEntities(EE_WON_REQOP_DIR_LIST))`.
    DirEntitiesNew,
    /// `((DirEntityList*)a)->empty()`.
    DirListEmpty,
    /// `RustServerOp::NewGroupListReq(S(a)->GetAddress(), 0x29)`, held.
    GroupQueryNew,
    /// `L->RunTrackedOp(a, QueryServerGroupsDone, 0)`.
    RunTrackedGroups,
    /// `LobbyOnInternetScreen()`.
    OnInternetScreen = 326,
    /// `LobbyUserCanceledLastStatusOp()`.
    UserCanceledLast,
}
use EeWonRouteLogicOp as Op;

/// The calls into the object (`ee_won_routelogic_call`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonRouteLogicCall {
    /// `HostGame((LobbyGame*)a)`: 0 or 1.
    HostGame = 1,
    /// `JoinGame((LobbyGame*)a)`.
    JoinGame,
    /// `GetClientList()`.
    ClientList,
    /// `GetMyClient()`.
    MyClient,
    /// `SendToCaptain(a)`.
    SendToCaptain,
    /// `BroadcastToGame(a)`.
    BroadcastToGame,
    /// `SendToClient((LobbyClient*)a, b)`.
    SendToClient,
    /// `AdvertiseGame((LobbyGame*)a)`.
    Advertise,
    /// `RemoveGameAdvertisement`.
    RemoveAdvertisement,
    /// `KickClient((LobbyClient*)a, b != 0)`.
    KickClient,
    /// `SetGameInProgress(a != 0)`.
    SetGameInProgress,
    /// `Reset()` (the idle check).
    Reset,
    /// `LeaveGame`.
    LeaveGame,
    /// `Suspend()`.
    Suspend,
    /// `Resume()`.
    Resume,
    /// `Logout()`.
    Logout,
    /// `EnterInternetScreen(a != 0)`.
    EnterInternet,
    /// Routing commands: a 1 change room, 2 add friend, 3 anonymous check, 4 dirty-word check, 5 refresh
    /// friends, 6 refresh the game list.
    Control,
    /// a routing notification `a` (1..21, `RoutingOpCompletion`'s code) on op `b`.
    Notify = 20,
    /// `GetUserStatusComplete((AsyncOp*)a)`.
    UserStatusDone,
    /// `QueryServerGroupsDone((AsyncOp*)a)`.
    GroupsDone,
    /// `ConnectionClosed((AsyncOp*)a)`.
    ConnectionClosed,
    /// a member: 0 the current server, 1 the chat room, 2 the pending server, 3 the game room, 4 the wait op, 5
    /// suppress idle, 6 idle, 7 have the game list, 8 want to be moderator, 9 the last server refresh.
    Field,
}
use EeWonRouteLogicCall as Call;

pub type EeWonRouteLogicHostFn =
    fn(obj: *mut c_void, op: EeWonRouteLogicOp, a: isize, b: isize, c: isize, d: isize, e: isize) -> isize;

// the room notices' codes (RoutingOpCompletion)
const N_CLIENT_JOINED_SERVER: isize = 1;
const N_CLIENT_LEFT_SERVER: isize = 2;
const N_CLIENT_JOINED_GROUP: isize = 3;
const N_CLIENT_LEFT_GROUP: isize = 4;
const N_PEER_CHAT: isize = 5;
const N_PEER_DATA: isize = 6;
const N_CLIENT_FLAGS: isize = 7;
const N_MEMBER_FLAGS: isize = 8;
const N_GROUP_CREATED: isize = 9;
const N_GROUP_DELETED: isize = 10;
const N_CAPTAIN: isize = 11;
const N_DATA_CREATED: isize = 12;
const N_DATA_DELETED: isize = 13;
const N_INVITATION: isize = 14;
const N_JOIN_ATTEMPT: isize = 15;
const N_BANNED: isize = 16;
const N_MUTED: isize = 17;
const N_ALERT: isize = 18;
const N_SHUTDOWN_STARTED: isize = 19;
const N_SHUTDOWN_ABORTED: isize = 20;
const N_GAME_LIST: isize = 21;

// ServerNum, GroupNum, ClientNum, FriendNum, GameNum, the event members
const S_CLIENTS: isize = 0;
const S_CONNECTION: isize = 1;
const S_MY_CLIENT: isize = 2;
const S_MY_CLIENT_ID: isize = 3;
const S_LAST_USED: isize = 4;
const S_NUM_CLIENTS: isize = 5;
const S_LANGUAGE: isize = 6;
const S_CONNECTED: isize = 7;
const S_GROUP_COUNT: isize = 8;
const S_QUERYING: isize = 9;
const S_LAST_PING: isize = 10;
const G_ID: isize = 0;
const G_IS_GAME: isize = 1;
const G_PUBLIC_CHAT: isize = 2;
const G_NUM_CLIENTS: isize = 3;
const G_PASSWORD: isize = 4;
const G_ASK_TO_JOIN: isize = 5;
const G_CAPTAIN_ID: isize = 6;
const G_NAME_LENGTH: isize = 7;
const G_LAST_ROOM: isize = 8;
const G_CLIENTS: isize = 9;
const C_ID: isize = 0;
const C_WON_ID: isize = 1;
const C_FRIEND: isize = 2;
const C_ANONYMOUS: isize = 3;
const C_IGNORED: isize = 4;
const C_BLOCKED: isize = 5;
const C_IN_CHAT: isize = 6;
const C_CHAT_ID: isize = 7;
const C_IN_GAME: isize = 8;
const C_GAME_ID: isize = 9;
const C_AWAY: isize = 10;
const C_MODERATOR: isize = 11;
const C_ADMIN: isize = 12;
const C_CDKEY_ID: isize = 13;
const F_FLAGS: isize = 0;
const F_LAST_LOCATE: isize = 1;
const F_USER_ID: isize = 2;
const F_ANONYMOUS: isize = 3;
const F_LAST_SEARCH: isize = 4;
const F_SEARCH_START: isize = 5;
const GM_ASK_TO_JOIN: isize = 0;
const GM_INVITE_ONLY: isize = 1;
const GM_TYPE: isize = 2;
const GM_GROUP_ID: isize = 3;
const GM_IS_HOST: isize = 4;
const GM_FILTERED: isize = 5;
const GM_PASSWORD: isize = 6;
const GM_CAN_JOIN: isize = 7;
const GM_PING: isize = 8;
const GM_SKILL: isize = 9;
#[cfg(test)]
const E_ACCEPT_CLIENT: isize = 1;
#[cfg(test)]
const E_ACCEPTED: isize = 2;
#[cfg(test)]
const E_FRIEND: isize = 3;
#[cfg(test)]
const E_FRIEND_ACTION: isize = 4;
#[cfg(test)]
const E_FRIEND_VALUE: isize = 5;
#[cfg(test)]
const E_JUMP_GROUP: isize = 6;
#[cfg(test)]
const E_QUICK_PLAY_TYPE: isize = 7;
#[cfg(test)]
const E_CA_SPEC: isize = 8;
#[cfg(test)]
const E_CA_CLIENT: isize = 9;
#[cfg(test)]
const E_CA_ACTION: isize = 10;
#[cfg(test)]
const E_JOIN_GROUP: isize = 11;
#[cfg(test)]
const E_JOIN_FRIEND: isize = 12;
#[cfg(test)]
const E_COMPONENT: isize = 13;

// Pref
const P_CHAT_SOUND: isize = 1;
const P_STAGING_SOUND: isize = 2;
const P_LOBBY_SOUND: isize = 3;
const P_AUTO_PING: isize = 4;
const P_LOBBY_MUSIC: isize = 5;
const P_ANONYMOUS: isize = 6;
const P_FILTER: isize = 7;
const P_INTERNET_SCREEN: isize = 8;
const P_CANCELLED: isize = 9;

// Lobby
const L_KILL_PINGS: isize = 1;
const L_GAME_DISCONNECTED: isize = 2;
const L_LEAVE_GAME: isize = 3;
const L_SHOW_LOBBY_TAB: isize = 4;
const L_HOST_GAME: isize = 5;
const L_PINGS_TO_DO: isize = 6;
const L_LOGOUT: isize = 7;
const L_SHOW_INTERNET: isize = 8;

// the dialogs
/// The routing logic's dialogs (their numbers the host's `DialogDo` / `DialogReset` take).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RouteDialog {
    AddFriend = 1,
    #[cfg(test)]
    AdminAction = 2,
    #[cfg(test)]
    BadUser = 3,
    #[cfg(test)]
    CreateRoom = 4,
    Password = 5,
}

const D_ADD_FRIEND: isize = RouteDialog::AddFriend as isize;
#[cfg(test)]
const D_ADMIN: isize = RouteDialog::AdminAction as isize;
#[cfg(test)]
const D_CREATE_ROOM: isize = RouteDialog::CreateRoom as isize;
const D_PASSWORD: isize = RouteDialog::Password as isize;

// the routing op types
const RT_BAN_CLIENT: isize = 3;
const RT_CREATE_GROUP: isize = 12;
const RT_GET_BAD_USER_LIST: isize = 19;
const RT_GET_GROUP_LIST: isize = 21;
const RT_JOIN_GROUP: isize = 34;
const RT_MUTE_CLIENT: isize = 38;
const RT_REGISTER_CLIENT: isize = 42;

const DIALOG_OK: isize = 100001;
const AWAY: isize = 8;

fn res(r: Res) -> isize {
    r as isize
}

#[derive(Default)]
struct RoomRestrictions {
    server_wide: bool,
    revision: u64,
    rows: Vec<crate::lanview::InternetRestriction>,
}

impl RoomRestrictions {
    fn invalidate(&mut self) -> u64 {
        self.revision = self.revision.wrapping_add(1);
        self.rows.clear();
        self.server_wide = false;
        self.revision
    }
}

struct PendingJoinRequest {
    client_id: u16,
    user_id: u32,
    request: crate::lanview::JoinRequest,
}

/// The Internet lobby's logic.
pub struct EeWonRouteLogic {
    obj: usize,
    host: EeWonRouteLogicHostFn,
    /// the model's ops answered by its Rust objects (modelobj.rs; the game's logic), not the host
    model: bool,
    /// the shell's server list and game list (their model shells; the game's logic)
    lists: (isize, isize),
    last_server_refresh: SyncCell<i64>,
    suppress_idle: SyncCell<bool>,
    idle: SyncCell<bool>,
    have_game_list: SyncCell<bool>,
    want_moderator: SyncCell<bool>,
    wait_op: SyncCell<isize>,
    current: SyncCell<isize>,
    pending: SyncCell<isize>,
    chat: SyncCell<isize>,
    prompt: std::sync::Mutex<(u64, Option<crate::lanview::InternetPrompt>)>,
    restrictions: std::sync::Mutex<RoomRestrictions>,
    join_requests: std::sync::Mutex<Vec<PendingJoinRequest>>,
    game_lines: std::sync::Mutex<std::collections::VecDeque<crate::lanobj::LanChatLine>>,
    reply_target: std::sync::Mutex<Option<crate::lanview::WhisperTarget>>,
    chat_lines: std::sync::Mutex<std::collections::VecDeque<crate::lanview::InternetChatLine>>,
    game: SyncCell<isize>,
    /// the logic's own shared reference (a continuation's hold on it past a wait)
    this: std::sync::Weak<EeWonRouteLogic>,
}

/// Typed shared reference to a `RoutingLogic` object.
#[derive(Clone)]
pub struct RouteLogicRef(Arc<EeWonRouteLogic>);

impl Deref for RouteLogicRef {
    type Target = EeWonRouteLogic;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl RouteLogicRef {
    /// Creates a new logic for the shell `obj`.
    #[cfg(test)]
    pub fn new(obj: *mut c_void, host: EeWonRouteLogicHostFn) -> Self {
        Self(Arc::new_cyclic(|this| EeWonRouteLogic::new(obj, host, this.clone())))
    }

    /// Creates a new logic with the model's ops answered by its Rust objects (the game's).
    pub fn new_model(obj: *mut c_void, host: EeWonRouteLogicHostFn, servers: *mut c_void, games: *mut c_void) -> Self {
        Self(Arc::new_cyclic(|this| {
            let mut l = EeWonRouteLogic::new(obj, host, this.clone());
            l.model = true;
            l.lists = (servers as isize, games as isize);
            l
        }))
    }

    /// Gives back the references held by the logic.
    pub fn free(&self) {
        self.0.release_all();
    }
}

/// A reference or text Rust holds for a scope (a `SmartPtr` local, a `GUIString` local).
struct Held<'a> {
    lg: &'a EeWonRouteLogic,
    p: isize,
    free: Op,
}

impl Drop for Held<'_> {
    fn drop(&mut self) {
        if self.p != 0 {
            self.lg.h(self.free, &[self.p]);
        }
    }
}

/// A reference or text a continuation holds across a wait (a `SmartPtr` or `GUIString` local of the original that
/// lived past one of its waits), given back when dropped.
struct Kept {
    lg: RouteLogicRef,
    p: isize,
    free: Op,
}

impl Kept {
    /// The held object as a WON object (the op a status wait runs).
    fn obj(&self) -> WonObj {
        WonObj::from_addr(self.p as usize)
    }
}

impl Drop for Kept {
    fn drop(&mut self) {
        if self.p != 0 {
            self.lg.h(self.free, &[self.p]);
        }
    }
}

/// A routing call that answers its caller (`HostGame`, `JoinGame`) when its waits have ended: its result, if it came
/// before the call returned, or that the call returned first (the end then tells the staging logic).
#[derive(Clone, Copy, PartialEq, Eq)]
enum Outcome {
    Running,
    Done(bool),
    Returned,
}

/// JoinGroup's run: its connection, room, password and op, held until it ends.
struct JoinRun {
    conn: Kept,
    group: Kept,
    password: Kept,
    op: Kept,
    id: i32,
}

impl JoinRun {
    /// The join's end: its locals given back in the original's order, then `then`.
    fn end(self, lg: &EeWonRouteLogic, joined: bool, then: Then) {
        let JoinRun { conn, group, password, op, .. } = self;
        drop(op);
        drop(password);
        drop(group);
        drop(conn);
        then(lg, joined)
    }
}

/// Carry the selected skill through asynchronous room and ping waits. The
/// replay host owns its event until the last pick.
enum QuickPlay {
    Skill(crate::lanview::QuickPlaySkill),
    #[cfg(test)]
    Event(isize),
}

/// A continuation that gets the routing logic and whether its flow succeeded.
type Then = Box<dyn FnOnce(&EeWonRouteLogic, bool) + Send>;

/// An admin action's facts past its dialog.
#[derive(Clone, Copy)]
struct AdminAction {
    action: i32,
    spec: i32,
    client: isize,
    show: bool,
    conn: isize,
}

/// `HostGame` / `JoinGame`'s answer while its waits run (the staging logic's join pending).
const ANSWER_PENDING: isize = 2;

impl EeWonRouteLogic {
    fn new(obj: *mut c_void, host: EeWonRouteLogicHostFn, this: std::sync::Weak<EeWonRouteLogic>) -> Self {
        EeWonRouteLogic {
            this,
            obj: obj as usize,
            host,
            model: false,
            lists: (0, 0),
            last_server_refresh: SyncCell::new(0),
            suppress_idle: SyncCell::new(false),
            idle: SyncCell::new(false),
            have_game_list: SyncCell::new(false),
            want_moderator: SyncCell::new(false),
            wait_op: SyncCell::new(0),
            current: SyncCell::new(0),
            pending: SyncCell::new(0),
            chat: SyncCell::new(0),
            prompt: Default::default(),
            restrictions: Default::default(),
            join_requests: Default::default(),
            game_lines: Default::default(),
            reply_target: Default::default(),
            chat_lines: Default::default(),
            game: SyncCell::new(0),
        }
    }

    fn h(&self, op: Op, args: &[isize]) -> isize {
        let g = |i: usize| args.get(i).copied().unwrap_or(0);
        if self.model {
            if let Some(r) = crate::lobbytext::route_op(op, g(0), g(1)) {
                return r;
            }
            if let Some(r) = crate::logicshell::route_op(self.obj as *mut c_void, op, g(0), g(1), g(2)) {
                return r;
            }
            if let Some(r) = crate::netops::route_op(op, g(0), g(1), g(2)) {
                return r;
            }
            if let Some(r) = crate::modelobj::route_list_op(op, self.lists.0, self.lists.1, g(0), g(1), g(2)) {
                return r;
            }
            if let Some(r) = crate::modelobj::route_op(op, g(0), g(1), g(2), g(3)) {
                return r;
            }
            if let Some(r) = crate::persistobj::game_route_op(op, g(0), g(1)) {
                return r;
            }
            if let Some((kind, values)) = conn_request(op, [g(0), g(1), g(2), g(3), g(4)], &|p| self.text_utf16(p)) {
                ee_won_net::routecpp::request(g(0) as *mut c_void, kind, &values, std::ptr::null_mut());
                return 0;
            }
            // the host's cases whose statements are Rust (R6 WON round 32), each statement an op through this dispatch
            if let Some(r) = crate::netlogicops::route_op(op, [g(0), g(1), g(2), g(3), g(4)], &|o, v| self.h(o, v)) {
                return r;
            }
        }
        (self.host)(self.obj as *mut c_void, op, g(0), g(1), g(2), g(3), g(4))
    }
    fn b(&self, op: Op, args: &[isize]) -> bool {
        self.h(op, args) != 0
    }
    /// A host text's UTF-16 little-endian bytes (a request's text value).
    fn text_utf16(&self, p: isize) -> Vec<u8> {
        let n = self.h(Op::TextUnits, &[p, 0]).max(0) as usize;
        let mut v = vec![0u32; n];
        if n != 0 {
            self.h(Op::TextUnits, &[p, v.as_mut_ptr() as isize]);
        }
        utf16le(&v)
    }
    /// A held reference given back at the scope's end.
    fn hold(&self, p: isize) -> Held<'_> {
        Held { lg: self, p, free: Op::Release }
    }
    /// A reference taken (a `SmartPtr` copy of a raw pointer) and given back at the scope's end.
    fn take(&self, p: isize) -> Held<'_> {
        if p != 0 {
            self.h(Op::AddRef, &[p]);
        }
        self.hold(p)
    }
    fn text(&self, p: isize) -> Held<'_> {
        Held { lg: self, p, free: Op::TextFree }
    }
    /// `SmartPtr`'s assignment: the old one released, the new one taken.
    fn assign(&self, cell: &SyncCell<isize>, p: isize) {
        let old = cell.get();
        if old != p {
            if old != 0 {
                self.h(Op::Release, &[old]);
            }
            cell.set(p);
            if p != 0 {
                self.h(Op::AddRef, &[p]);
            }
        }
    }

    fn snum(&self, s: isize, f: isize) -> isize {
        self.h(Op::ServerNum, &[s, f])
    }
    fn gnum(&self, g: isize, f: isize) -> isize {
        self.h(Op::GroupNum, &[g, f])
    }
    fn gid(&self, g: isize) -> u16 {
        self.gnum(g, G_ID) as u16
    }
    fn cnum(&self, c: isize, f: isize) -> isize {
        self.h(Op::ClientNum, &[c, f])
    }
    fn cb(&self, c: isize, f: isize) -> bool {
        self.cnum(c, f) != 0
    }
    fn cid(&self, c: isize) -> u16 {
        self.cnum(c, C_ID) as u16
    }
    fn won_id(&self, c: isize) -> u32 {
        self.cnum(c, C_WON_ID) as u32
    }
    fn fnum(&self, f: isize, k: isize) -> isize {
        self.h(Op::FriendNum, &[f, k])
    }
    fn user_id(&self, f: isize) -> u32 {
        self.fnum(f, F_USER_ID) as u32
    }
    fn fdo(&self, f: isize, k: isize, c: isize, d: isize) {
        self.h(Op::FriendDo, &[f, k, c, d]);
    }
    fn gmnum(&self, g: isize, f: isize) -> isize {
        self.h(Op::GameNum, &[g, f])
    }
    fn gldo(&self, k: isize, b: isize, c: isize) -> isize {
        self.h(Op::GameList, &[k, b, c])
    }
    fn rnum(&self, r: isize, f: i32) -> i64 {
        self.h(Op::RNum, &[r, f as isize]) as i64
    }
    fn rgroup(&self, r: isize) -> u16 {
        self.rnum(r, EE_WON_RTF_GROUP_ID) as u16
    }
    fn rclient(&self, r: isize) -> u16 {
        self.rnum(r, EE_WON_RTF_CLIENT_ID) as u16
    }
    fn rset(&self, r: isize, f: i32, v: isize) {
        self.h(Op::RSetNum, &[r, f as isize, v]);
    }
    fn rtext(&self, r: isize, f: i32, t: isize) {
        self.h(Op::RSetText, &[r, f as isize, t]);
    }
    fn pref(&self, p: isize) -> bool {
        self.b(Op::Pref, &[p])
    }
    fn lobby(&self, k: isize, b: isize) -> isize {
        self.h(Op::Lobby, &[k, b])
    }
    fn sound(&self, r: Res) {
        self.h(Op::Sound, &[res(r)]);
    }
    fn message_box(&self, t: Res, d: Res) {
        self.h(Op::MessageBox, &[res(t), res(d)]);
    }
    fn run_status(&self, op: isize, t: Res, d: Res, mode: isize, timeout: isize) {
        self.h(Op::RunWithStatus, &[op, res(t), res(d), mode | timeout << 8]);
    }
    fn status(&self, op: isize) -> i32 {
        self.h(Op::OpStatus, &[op]) as i32
    }
    fn ev_client(&self, c: isize, spec: isize, kind: isize) {
        self.h(Op::EvClientChanged, &[c, spec, kind]);
    }
    fn ev_friend(&self, f: isize, kind: isize) {
        self.h(Op::EvFriendChanged, &[f, kind]);
    }
    fn ev_left_room(&self, spec: isize, a: bool, b: bool) {
        self.h(Op::EvLeftRoom, &[spec, a as isize, b as isize]);
    }
    fn conn_do(&self, c: isize, k: isize, b: isize) -> isize {
        self.h(Op::ConnDo, &[c, k, b])
    }
    fn set_client_flags(&self, c: isize, mask: isize, flags: isize, amask: isize, aflags: isize) {
        self.h(Op::ConnSetClientFlags, &[c, mask, flags, amask, aflags]);
    }
    fn dialog_do(&self, d: isize) -> isize {
        self.h(Op::DialogDo, &[d])
    }
    #[cfg(test)]
    fn event_num(&self, e: isize, f: isize) -> isize {
        self.h(Op::EventNum, &[e, f])
    }

    // ---- the waits (P3-6): in the game (the model's logic) the status waits, dialogs and questions are begun or
    // asked and the flow goes on in a continuation once they have ended; a driver's world answers the host's op at
    // once and the continuation runs before the call returns, so its golden sees the original's ops in their order.
    // The continuations end the original's scopes by hand: the locals it held are dropped in its order before the
    // caller's continuation runs.

    /// This logic's shared reference (a continuation's hold on it).
    fn me(&self) -> RouteLogicRef {
        RouteLogicRef(self.this.upgrade().expect("a routing logic lives in its RouteLogicRef"))
    }
    /// A held reference kept across a wait.
    fn keep(&self, p: isize) -> Kept {
        Kept { lg: self.me(), p, free: Op::Release }
    }
    /// A reference taken (`take`'s) and kept across a wait.
    fn keep_taken(&self, p: isize) -> Kept {
        if p != 0 {
            self.h(Op::AddRef, &[p]);
        }
        self.keep(p)
    }
    /// A text kept across a wait.
    fn keep_text(&self, p: isize) -> Kept {
        Kept { lg: self.me(), p, free: Op::TextFree }
    }
    /// `RunWithStatus` of the WON op `waited` behind the status box of `t` and `d` in `mode` (`timeout` ms; 0 the
    /// lobby's), begun: `then` once the box has ended.
    fn wait_then(
        &self,
        waited: WonObj,
        t: Res,
        d: Res,
        mode: i32,
        timeout: u32,
        then: impl FnOnce(&EeWonRouteLogic) + Send + 'static,
    ) {
        if !self.model {
            self.run_status(waited.addr() as isize, t, d, mode as isize, timeout as isize);
            return then(self);
        }
        let me = self.me();
        crate::lobbyops::begin_with_status_timed(waited, t, d, mode, timeout, Box::new(move || then(&me)));
    }
    /// `LobbyDoDialog` of the routing dialog `dialog` asked: `then` gets its answer once it has ended (an
    /// external UI's, or its own controls'); a driver's world runs its host's `DialogDo` (no inputs).
    fn ask_then(&self, dialog: RouteDialog, then: impl FnOnce(&EeWonRouteLogic, DialogAnswer) + Send + 'static) {
        if !self.model {
            let accepted = self.dialog_do(dialog as isize) == DIALOG_OK;
            return then(self, DialogAnswer { accepted, inputs: Vec::new() });
        }
        let me = self.me();
        use crate::lanview::LobbyDialogKind;
        let kind = match dialog {
            RouteDialog::Password => LobbyDialogKind::Password,
            RouteDialog::AddFriend => LobbyDialogKind::AddFriend,
            #[cfg(test)]
            RouteDialog::CreateRoom | RouteDialog::BadUser | RouteDialog::AdminAction => {
                unreachable!("legacy replay handled above")
            }
        };
        crate::lanview::ask_input(kind, move |answer| then(&me, answer));
    }
    /// The answered dialog's text input (the add friend's name, the password; `DialogText member` in a driver's
    /// world, which reads the dialog), kept.
    fn answer_text(&self, answer: &DialogAnswer, member: isize) -> Kept {
        if !self.model {
            return self.keep_text(self.h(Op::DialogText, &[member]));
        }
        self.keep_text(crate::lobbytext::gstring_of_units(&answer.units(0)))
    }
    /// `LobbyDoYesNoDialog(t, d)` asked: `then` gets whether it was a Yes.
    fn yes_no_then(&self, t: Res, d: Res, then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static) {
        if !self.model {
            let yes = self.h(Op::YesNo, &[res(t), res(d)]) == DIALOG_OK;
            return then(self, yes);
        }
        let me = self.me();
        crate::lobbyops::begin_yes_no(res(t) | res(d) << 16, Box::new(move |yes| then(&me, yes)));
    }
    /// `LobbyLeaveGame(true)`: the game left, asked first; `then` gets whether it was left (false on a No).
    fn leave_then(&self, then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static) {
        if self.model {
            if let Some(staging) = crate::lobbyprv::staging() {
                let me = self.me();
                return staging.leave_game_asked(true, move |left| then(&me, left));
            }
        }
        let left = self.lobby(L_LEAVE_GAME, 1) != 0;
        then(self, left)
    }
    /// `with_pending` over a flow: the pending server cleared after it, before `then`.
    fn pending_then<T: Send + 'static>(
        then: impl FnOnce(&EeWonRouteLogic, T) + Send + 'static,
    ) -> impl FnOnce(&EeWonRouteLogic, T) + Send + 'static {
        move |lg, r| {
            lg.clear_pending();
            then(lg, r)
        }
    }
    /// A call answering its caller after its waits (`HostGame`, `JoinGame`): its result when the flow ended before
    /// the call returned; else 2 (pending), the end then told to the staging logic (`finished`).
    fn answer_after(
        &self,
        flow: impl FnOnce(&EeWonRouteLogic, Then),
        finished: fn(&crate::stagingobj::EeWonStaging, bool),
    ) -> isize {
        let outcome = Arc::new(std::sync::Mutex::new(Outcome::Running));
        let at_end = Arc::clone(&outcome);
        flow(
            self,
            Box::new(move |_, ok| {
                let mut o = at_end.lock().unwrap_or_else(|e| e.into_inner());
                if *o == Outcome::Returned {
                    drop(o);
                    if let Some(staging) = crate::lobbyprv::staging() {
                        finished(&staging, ok);
                    }
                } else {
                    *o = Outcome::Done(ok);
                }
            }),
        );
        let mut o = outcome.lock().unwrap_or_else(|e| e.into_inner());
        match *o {
            Outcome::Done(ok) => ok as isize,
            _ => {
                *o = Outcome::Returned;
                ANSWER_PENDING
            }
        }
    }

    // ---- the members

    fn clear_pending(&self) {
        let p = self.pending.get();
        if p != 0 && p != self.current.get() {
            self.snum_do(p, 1, 0);
        }
        self.assign(&self.pending, 0);
    }
    fn snum_do(&self, s: isize, k: isize, c: isize) {
        self.h(Op::ServerDo, &[s, k, c]);
    }
    fn room_spec_id(&self, id: u16) -> i32 {
        let chat = self.chat.get();
        let chat = if chat != 0 { self.gid(chat) as i32 } else { -1 };
        let game = self.game.get();
        let game = if game != 0 { self.gid(game) as i32 } else { -1 };
        let g = |v: i32| u16::try_from(v).ok();
        routing::room_spec(id, g(chat), g(game))
    }
    fn room_spec(&self, group: isize, server: isize) -> i32 {
        if server == self.current.get() && group != 0 {
            return self.room_spec_id(self.gid(group));
        }
        0
    }
    fn client_list(&self) -> isize {
        let s = self.current.get();
        if s != 0 {
            return self.snum(s, S_CLIENTS);
        }
        0
    }
    fn connection(&self) -> isize {
        let s = self.current.get();
        if s == 0 {
            return 0;
        }
        self.snum(s, S_CONNECTION)
    }
    fn group_of_spec(&self, spec: i32) -> isize {
        match routing::group_of_spec(spec) {
            1 => self.chat.get(),
            2 => self.game.get(),
            _ => 0,
        }
    }
    fn server_of_op(&self, op: isize) -> isize {
        let c = self.current.get();
        if c != 0 && self.h(Op::RConnection, &[op]) == self.snum(c, S_CONNECTION) {
            return c;
        }
        let p = self.pending.get();
        if p != 0 && self.h(Op::RConnection, &[op]) == self.snum(p, S_CONNECTION) {
            return p;
        }
        0
    }
    fn default_server(&self) -> isize {
        if !self.b(Op::HasConfig, &[]) {
            return 0;
        }
        let mut list = Vec::new();
        let mut picks = Vec::new();
        let mut i = 0;
        while i < self.h(Op::ListNum, &[0]) {
            let s = self.h(Op::ListAt, &[i]);
            let pick = routing::EeWonServerPick {
                last_used: self.snum(s, S_LAST_USED) != 0,
                clients: self.snum(s, S_NUM_CLIENTS) as i32,
                language: self.snum(s, S_LANGUAGE) != 0,
            };
            list.push(s);
            picks.push(pick);
            if pick.last_used {
                break;
            }
            i += 1;
        }
        routing::default_server(&picks).map_or(0, |i| list[i])
    }
    /// The current server and its game list are valid together only after the list refresh.
    pub(crate) fn current_games(&self) -> Option<(isize, isize)> {
        let server = self.current.get();
        (server != 0 && self.have_game_list.get() && self.lists.1 != 0).then_some((server, self.lists.1))
    }

    fn my_client(&self) -> isize {
        let s = self.current.get();
        if s == 0 {
            0
        } else {
            self.snum(s, S_MY_CLIENT)
        }
    }
    fn send_data(&self, buf: isize, to: Option<isize>, captain: bool) {
        let conn = self.connection();
        let game = self.game.get();
        if conn != 0 && game != 0 {
            let id = match to {
                Some(c) => self.cid(c) as isize,
                None if captain => self.gnum(game, G_CAPTAIN_ID) as u16 as isize,
                None => self.gid(game) as isize,
            };
            self.h(Op::ConnSendData, &[conn, buf, id]);
        }
    }
    fn advertise(&self, game: isize) {
        let conn = self.connection();
        let g = self.game.get();
        if conn == 0 || g == 0 {
            return;
        }
        self.h(Op::ConnAdvertise, &[conn, game, self.gid(g) as isize]);
    }
    fn remove_advertisement(&self) {
        let conn = self.connection();
        let g = self.game.get();
        if conn == 0 || g == 0 {
            return;
        }
        self.conn_do(conn, 10, self.gid(g) as isize);
    }
    fn kick_client(&self, client: isize, ban: bool) {
        let g = self.game.get();
        if g == 0 {
            return;
        }
        let conn = self.connection();
        if conn == 0 {
            return;
        }
        let group = self.gid(g) as isize;
        self.h(Op::ConnBan, &[conn, group | 1 << 16, !ban as isize, 0, self.cid(client) as isize]);
    }
    fn set_game_in_progress(&self, close: bool) {
        let conn = self.connection();
        let g = self.game.get();
        if conn == 0 || g == 0 {
            return;
        }
        self.h(Op::ConnSetGroupFlags, &[conn, self.gid(g) as isize, 2, if close { 2 } else { 0 }]);
    }

    // ---- the routing server's notices

    fn member_flags_changed(&self, r: isize, server: isize) {
        let id = self.rgroup(r);
        let group = self.h(Op::ServerGroup, &[server, id as isize]);
        if group == 0 {
            return;
        }
        let client = self.h(Op::GroupFindClient, &[group, self.rclient(r) as isize]);
        if client == 0 {
            return;
        }
        let flags = self.rnum(r, EE_WON_RTF_MEMBER_FLAGS) as u8;
        let is_game = self.gnum(group, G_IS_GAME);
        self.h(Op::ClientDo, &[client, 1, flags as isize, is_game]);
        if server != self.current.get() {
            return;
        }
        let spec = self.room_spec(group, server);
        if spec != 0 {
            self.ev_client(client, spec as u32 as isize, 2);
        }
    }
    fn client_flags_changed(&self, r: isize, server: isize) {
        let client = self.h(Op::ServerClient, &[server, self.rclient(r) as isize]);
        if client == 0 {
            return;
        }
        let flags = self.rnum(r, EE_WON_RTF_CLIENT_FLAGS) as u32;
        self.h(Op::ClientDo, &[client, 2, flags as isize]);
        self.ev_client(client, 4, 2);
        if !self.cb(client, C_FRIEND) {
            return;
        }
        let f = self.h(Op::FindFriend, &[self.won_id(client) as isize]);
        if f == 0 || (self.fnum(f, F_ANONYMOUS) != 0) == self.cb(client, C_ANONYMOUS) {
            return;
        }
        let anonymous = self.cnum(client, C_ANONYMOUS);
        self.fdo(f, 1, anonymous, 0);
        self.ev_friend(f, 2);
    }
    fn should_locate_friend(&self, f: isize, now: u32) -> bool {
        let locating = self.fnum(f, F_FLAGS) & 4 != 0;
        let current = self.current.get();
        let here = !locating && current != 0 && self.b(Op::FriendAtServer, &[f, current]);
        let count = self.h(Op::ListNum, &[0]) as usize;
        let last = self.fnum(f, F_LAST_LOCATE) as u32;
        routing::should_locate_friend(locating, here, count, current != 0, now, last)
    }
    fn announce_client_location(&self, client: isize, force: bool, spec: i32, by_user_id: bool) -> bool {
        let current = self.current.get();
        if current == 0 || client == 0 {
            return false;
        }
        let mut client = client;
        let mut chat_room = 0;
        let mut game_room = 0;
        'announce: {
            if by_user_id && self.won_id(client) != 0 {
                let found = self.h(Op::ServerFindByWonId, &[current, self.won_id(client) as isize]);
                if found != 0 {
                    client = found;
                } else {
                    break 'announce;
                }
            }
            if self.cb(client, C_IN_CHAT) {
                let key = self.cnum(client, C_CHAT_ID) as u16 as isize;
                let g = self.h(Op::ServerGroup, &[current, key]);
                if g != 0 {
                    chat_room = g;
                }
            }
            if self.cb(client, C_IN_GAME) {
                let key = self.cnum(client, C_GAME_ID) as u16 as isize;
                let g = self.h(Op::ServerGroup, &[current, key]);
                if g != 0 {
                    game_room = g;
                }
            }
        }
        let len = |g: isize| if g != 0 { self.gnum(g, G_NAME_LENGTH) } else { 0 };
        if len(chat_room) == 0 && len(game_room) == 0 && !force {
            return false;
        }
        self.h(Op::EvAnnounceClient, &[client, chat_room, game_room, (spec | 4) as isize]);
        true
    }
    fn peer_data(&self, r: isize, server: isize) {
        let g = self.game.get();
        if server != self.current.get() || g == 0 {
            return;
        }
        let client = self.h(Op::GroupFindClient, &[g, self.rclient(r) as isize]);
        if client == 0 || self.cid(client) == self.snum(self.current.get(), S_MY_CLIENT_ID) as u16 {
            return;
        }
        self.h(Op::HandleStaging, &[r, client]);
    }
    fn client_joined_group(&self, r: isize, server: isize) {
        let group = self.h(Op::ServerGroup, &[server, self.rgroup(r) as isize]);
        if group == 0 {
            return;
        }
        let id = self.rclient(r);
        let client = self.h(Op::ServerClient, &[server, id as isize]);
        if client == 0 {
            return;
        }
        let flags = self.rnum(r, EE_WON_RTF_MEMBER_FLAGS) as u8;
        self.h(Op::ServerAddClientToGroup, &[server, client, flags as isize, group]);
        let spec = self.room_spec(group, server);
        if spec == 6 {
            self.forget_request(id);
        }
        if spec != 0 {
            self.ev_client(client, spec as isize, 0);
        }
        self.h(Op::EvGroupChanged, &[group, server, 2]);
        self.update_friend(client);
    }
    fn client_left_group(&self, r: isize, server: isize) {
        let group = self.h(Op::ServerGroup, &[server, self.rgroup(r) as isize]);
        if group == 0 {
            return;
        }
        let client = self.hold(self.h(Op::ServerRemoveClientFromGroup, &[server, self.rclient(r) as isize, group]));
        if client.p == 0 {
            return;
        }
        let spec = self.room_spec(group, server);
        if spec != 0 {
            self.ev_client(client.p, spec as isize, 1);
            if spec & 2 != 0 {
                self.h(Op::ClientLeftGame, &[client.p]);
            }
        }
        self.h(Op::EvGroupChanged, &[group, server, 2]);
        self.update_friend(client.p);
    }
    fn group_created(&self, r: isize, server: isize) {
        let group = self.h(Op::ServerAddGroup, &[server, r]);
        if group != 0 {
            self.h(Op::EvGroupChanged, &[group, server, 0]);
        }
    }
    fn group_deleted(&self, r: isize, server: isize) {
        let group = self.hold(self.h(Op::ServerRemoveGroup, &[server, self.rgroup(r) as isize]));
        if group.p != 0 {
            self.h(Op::EvGroupChanged, &[group.p, server, 1]);
        }
    }
    fn update_friend(&self, client: isize) {
        if !self.cb(client, C_FRIEND) {
            return;
        }
        let f = self.h(Op::FindFriend, &[self.won_id(client) as isize]);
        if f == 0 {
            return;
        }
        self.fdo(f, 2, client, 0);
        self.ev_friend(f, 2);
    }
    fn announce_friend_location(&self, f: isize, spec: i32) {
        if f == 0 {
            return;
        }
        let current = self.current.get();
        if current != 0 && self.b(Op::FriendAtServer, &[f, current]) {
            let client = self.h(Op::ServerFindByWonId, &[current, self.user_id(f) as isize]);
            if client != 0 && self.announce_client_location(client, false, spec, false) {
                return;
            }
        }
        self.h(Op::EvAnnounceFriend, &[f, spec as isize, 2]);
    }
    fn client_joined_server(&self, r: isize, server: isize) {
        let client = self.h(Op::ServerAddClient, &[server, r]);
        let f = self.h(Op::FindFriend, &[self.won_id(client) as isize]);
        if f == 0 {
            return;
        }
        self.h(Op::ClientDo, &[client, 3, 1]);
        self.fdo(f, 3, server, 0);
        let anonymous = self.cnum(client, C_ANONYMOUS);
        self.fdo(f, 1, anonymous, 0);
        self.ev_friend(f, 2);
        if server != self.current.get() || self.cb(client, C_ANONYMOUS) {
            return;
        }
        if self.pref(P_CHAT_SOUND) {
            self.sound(Res::LobbyGlobal_FriendJoined_Sound);
        }
        self.h(Op::EvAnnounceFriend, &[f, 4, 0]);
    }
    fn client_left_server(&self, r: isize, server: isize) {
        let id = self.rclient(r);
        let client = self.hold(self.h(Op::ServerRemoveClient, &[server, id as isize]));
        if client.p != 0 {
            if server == self.current.get() {
                self.forget_request(id);
                self.reply_target.lock().unwrap_or_else(|e| e.into_inner()).take_if(|p| p.id.0 == id);
            }
            if !self.cb(client.p, C_FRIEND) {
                return;
            }
            let f = self.h(Op::FindFriend, &[self.won_id(client.p) as isize]);
            if f == 0 {
                return;
            }
            self.fdo(f, 4, 0, 0);
            self.ev_friend(f, 2);
            if server == self.current.get() && !self.cb(client.p, C_ANONYMOUS) {
                if self.pref(P_CHAT_SOUND) {
                    self.sound(Res::LobbyGlobal_FriendLeft_Sound);
                }
                self.h(Op::EvAnnounceFriend, &[f, 4, 1]);
            }
        }
    }
    fn group_invitation(&self, r: isize, server: isize) {
        let invited = self.rnum(r, EE_WON_RTF_ON) != 0;
        if server != self.current.get() {
            return;
        }
        let client = self.h(Op::ServerClient, &[server, self.rclient(r) as isize]);
        if client == 0 || self.cb(client, C_IGNORED) || self.cb(client, C_BLOCKED) {
            return;
        }
        let game = self.gldo(5, self.rgroup(r) as isize, 0);
        if game == 0 {
            return;
        }
        self.h(Op::GameDo, &[game, 3, invited as isize]);
        self.h(Op::EvGameChanged, &[game, 2]);
        if self.pref(P_STAGING_SOUND) {
            self.sound(Res::LobbyGlobal_InviteRecv_Sound);
        }
        self.h(Op::EvInvitationRecv, &[game, client, invited as isize, r]);
    }
    fn group_join_attempt(&self, r: isize, server: isize) {
        let g = self.game.get();
        if server != self.current.get() || g == 0 || self.rgroup(r) != self.gid(g) {
            return;
        }
        let client = self.h(Op::ServerClient, &[server, self.rclient(r) as isize]);
        if client == 0 || self.cb(client, C_IGNORED) || self.cb(client, C_BLOCKED) {
            return;
        }
        if self.pref(P_STAGING_SOUND) {
            self.sound(Res::LobbyGlobal_AskToJoinRecv_Sound);
        }
        self.h(Op::EvJoinAttempt, &[client, r]);
    }
    fn reset(&self) {
        if self.suppress_idle.get() || self.current.get() == 0 {
            return;
        }
        let last = self.h(Op::LastInputTick, &[]) as u32;
        if (self.h(Op::Tick, &[]) as u32).wrapping_sub(last) > 300000 {
            if self.idle.get() {
                return;
            }
            let conn = self.connection();
            if conn != 0 {
                self.set_client_flags(conn, AWAY, AWAY, 0, 0);
                self.idle.set(true);
            }
        } else if self.idle.get() {
            let conn = self.connection();
            if conn != 0 {
                self.set_client_flags(conn, AWAY, 0, 0, 0);
                self.idle.set(false);
            }
        }
    }
    fn peer_chat(&self, r: isize, server: isize) {
        let recipient = self.h(Op::RRecipient, &[r]);
        let flags = self.rnum(r, EE_WON_RTF_FLAGS16) as u16;
        if server != self.current.get() || (self.chat.get() == 0 && self.game.get() == 0) || recipient < 0 {
            return;
        }
        let recipient = recipient as u16 as i32;
        let sender = self.h(Op::ServerClient, &[server, self.rclient(r) as isize]);
        if sender == 0 || self.cb(sender, C_IGNORED) || self.cb(sender, C_BLOCKED) {
            return;
        }
        let mut target = 0;
        let mut spec: u32 = 4;
        if flags & 0x100 != 0 {
            if self.game.get() == 0 {
                return;
            }
            spec = 0x16;
        } else if recipient < 0x4002 {
            spec = self.room_spec_id(recipient as u16) as u32;
            if spec == 0 {
                return;
            }
        } else {
            target = self.h(Op::ServerClient, &[server, recipient as isize]);
            if target == 0 {
                return;
            }
        }
        if flags & 4 != 0 && target != 0 && self.cid(target) == self.snum(server, S_MY_CLIENT_ID) as u16 {
            if self.pref(P_CHAT_SOUND) {
                self.sound(Res::LobbyGlobal_WhisperRecv_Sound);
            }
            let parser = self.h(Op::Parser, &[]);
            if parser != 0 {
                self.h(Op::ParserSetInput, &[parser, sender]);
            }
        }
        if flags & 0x10 != 0 && self.pref(P_LOBBY_SOUND) {
            self.sound(Res::LobbyGlobal_Error_Sound);
        }
        self.h(Op::EvRecvChat, &[spec as isize, flags as isize, sender, r, target]);
    }
    fn alert(&self, r: isize, kind: isize) {
        if self.pref(P_LOBBY_SOUND) {
            self.sound(Res::LobbyGlobal_Error_Sound);
        }
        self.h(Op::EvAlert, &[kind, r]);
    }
    /// The room a moderation notice names: (spec, the server or group with its name, a group).
    fn moderated_room(&self, id: u16, server: isize) -> Option<(i32, isize, bool)> {
        if id == 0xffff {
            return Some((0, server, false));
        }
        let g = self.game.get();
        if g != 0 && id == self.gid(g) {
            return Some((2, g, true));
        }
        let c = self.chat.get();
        if c != 0 && id == self.gid(c) {
            return Some((1, c, true));
        }
        None
    }
    fn you_were_muted(&self, r: isize, server: isize) {
        let kind = if self.rnum(r, EE_WON_RTF_ON) != 0 { 2 } else { 3 };
        let id = self.rgroup(r);
        let Some((spec, name, group)) = self.moderated_room(id, server) else { return };
        let client = self.snum(server, S_MY_CLIENT);
        self.h(Op::EvModerated, &[client, (spec | 4) as isize, name, kind | (group as isize) << 8, r]);
    }
    fn leave_game(&self) {
        let g = self.game.get();
        if g == 0 {
            return;
        }
        if self.chat.get() == 0 {
            self.set_game_room(0);
            self.leave_server();
        } else {
            let conn = self.connection();
            if conn != 0 {
                self.conn_do(conn, 8, self.gid(self.game.get()) as isize);
            }
            self.set_game_room(0);
        }
        self.ev_left_room(6, false, true);
    }
    fn suspend(&self) {
        let conn = self.connection();
        if conn == 0 {
            return;
        }
        let c = self.chat.get();
        if c != 0 {
            self.conn_do(conn, 8, self.gid(c) as isize);
            self.set_chat_room(0);
            self.ev_left_room(5, false, true);
        }
        self.set_client_flags(conn, 0, 0, 0xffff_ffff, 0xfffb_ffff);
    }
    fn resume(&self) {
        let conn = self.connection();
        if conn != 0 {
            self.set_client_flags(conn, 0x40, 0x40, 0, 0);
        }
        self.lobby(L_LEAVE_GAME, 0);
        self.leave_server();
        self.join_default_room(true, |_, _| {});
    }
    fn leave_server(&self) {
        let c = self.current.get();
        if c != 0 {
            self.snum_do(c, 1, 0);
            self.lobby(L_KILL_PINGS, 0);
            self.ev_left_room(4, false, false);
        }
        let w = self.wait_op.get();
        if w != 0 {
            self.h(Op::OpKill, &[w]);
        }
        self.have_game_list.set(false);
        self.assign(&self.current, 0);
        self.set_chat_room(0);
        self.gldo(1, 0, 0);
        self.h(Op::EvSyncGameList, &[]);
        if self.game.get() != 0 {
            self.set_game_room(0);
            self.lobby(L_GAME_DISCONNECTED, 1);
        }
    }
    fn group_captain_changed(&self, r: isize, server: isize) {
        let group = self.h(Op::ServerGroup, &[server, self.rgroup(r) as isize]);
        if group == 0 {
            return;
        }
        let mut old: isize = 0;
        let captain = self.rnum(r, EE_WON_RTF_CAPTAIN_ID) as u16;
        let new = self.h(Op::GroupSetCaptain, &[group, captain as isize, &mut old as *mut isize as isize]);
        if server != self.current.get() {
            return;
        }
        let spec = self.room_spec(group, server);
        if spec == 0 {
            return;
        }
        if old != 0 {
            self.ev_client(old, spec as isize, 2);
        }
        if new != 0 {
            self.ev_client(new, spec as isize, 2);
        }
        if group == self.game.get() && old != 0 {
            self.lobby(L_GAME_DISCONNECTED, 1);
        }
    }
    fn data_object_deleted(&self, r: isize, server: isize) {
        if server != self.current.get() || !self.b(Op::RIsGameData, &[r]) {
            return;
        }
        let link = self.rnum(r, EE_WON_RTF_LINK_ID) as u16;
        let game = self.hold(self.gldo(7, link as isize, 0));
        if game.p != 0 {
            self.h(Op::EvGameChanged, &[game.p, 1]);
        }
    }
    fn data_object_created(&self, r: isize, server: isize) {
        if server != self.current.get() || !self.b(Op::RIsGameData, &[r]) {
            return;
        }
        let link = self.rnum(r, EE_WON_RTF_LINK_ID) as u16;
        let group = self.h(Op::ServerGroup, &[server, link as isize]);
        if group == 0 {
            return;
        }
        let mut existed = false;
        let game = self.gldo(8, self.gid(group) as isize, &mut existed as *mut bool as isize);
        if !self.b(Op::GameReadSummary, &[game, r]) {
            let _hold = self.take(game);
            drop(self.hold(self.gldo(7, self.gid(group) as isize, 0)));
            if existed {
                self.h(Op::EvGameChanged, &[game, 1]);
            }
            return;
        }
        if !existed {
            self.h(Op::GameDo, &[game, 4, group]);
            if self.game.get() != 0 {
                let mine = self.h(Op::MyGame, &[]);
                if mine != 0
                    && self.gmnum(mine, GM_IS_HOST) != 0
                    && self.gmnum(game, GM_GROUP_ID) as u16 == self.gmnum(mine, GM_GROUP_ID) as u16
                {
                    self.h(Op::GameDo, &[game, 3, 1]);
                }
            }
            if self.pref(P_AUTO_PING) {
                self.h(Op::PingGame, &[game]);
            }
        }
        self.h(Op::EvGameChanged, &[game, if existed { 2 } else { 0 }]);
    }
    fn you_were_banned(&self, r: isize, server: isize) {
        let banned = self.rnum(r, EE_WON_RTF_ON) != 0;
        let id = self.rgroup(r);
        if !banned {
            return;
        }
        let duration = self.rnum(r, EE_WON_RTF_TIME) as u32;
        let kind = (duration != 0 && duration < 10) as isize;
        let Some((spec, name, group)) = self.moderated_room(id, server) else { return };
        let mine = self.snum(server, S_MY_CLIENT);
        if (spec >> 1) & 1 != 0 {
            self.h(Op::ClientKicked, &[mine, (kind == 0) as isize]);
            return;
        }
        self.h(Op::EvModerated, &[mine, (spec | 4) as isize, name, kind | (group as isize) << 8, r]);
        if spec & 1 != 0 {
            if self.game.get() == 0 {
                self.leave_server();
            } else {
                self.set_chat_room(0);
                self.ev_left_room(5, false, false);
            }
        } else {
            let had_game = self.game.get() != 0;
            if had_game {
                self.lobby(L_LEAVE_GAME, 0);
            }
            self.leave_server();
            if had_game {
                self.lobby(L_SHOW_LOBBY_TAB, 0);
            }
        }
    }

    // ---- joining servers and rooms

    /// A connect attempt's body, the pending server cleared on every exit (`PendingServerCleanup`).
    fn host_game(&self, game: isize, then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static) {
        if self.pending.get() != 0 || self.game.get() != 0 {
            return then(self, false);
        }
        let mut server = self.current.get();
        if server == 0 {
            server = self.default_server();
        }
        if server == 0 {
            return then(self, false);
        }
        let done = Self::pending_then(then);
        self.connect_to_server(server, false, move |lg, connected| {
            if !connected {
                return done(lg, false);
            }
            let mut flags = 0;
            if lg.gmnum(game, GM_ASK_TO_JOIN) != 0 {
                flags = 0x100;
            }
            if lg.gmnum(game, GM_INVITE_ONLY) != 0 {
                flags |= 0x80;
            }
            let name = lg.keep_text(lg.h(Op::GameText, &[game, 0]));
            let password = lg.keep_text(lg.h(Op::GameText, &[game, 1]));
            let (n, p) = (name.p, password.p);
            lg.create_group(lg.pending.get(), n, p, flags, move |lg, id| {
                drop(password);
                drop(name);
                let Some(id) = id else { return done(lg, false) };
                lg.joined_group(id, true);
                if lg.connection() == 0 {
                    return done(lg, false);
                }
                lg.h(Op::GameDo, &[game, 1, id as isize]);
                lg.snum_do(server, 2, 0);
                let g = lg.game.get();
                if g != 0 {
                    lg.h(Op::GameDo, &[game, 2, lg.gnum(g, G_CLIENTS)]);
                }
                done(lg, true)
            });
        });
    }
    fn join_game(&self, game: isize, then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static) {
        if self.pending.get() != 0 || self.game.get() != 0 || self.current.get() == 0 || self.gmnum(game, GM_TYPE) != 2
        {
            return then(self, false);
        }
        let done = Self::pending_then(then);
        self.connect_to_server(self.current.get(), false, move |lg, connected| {
            if !connected {
                return done(lg, false);
            }
            lg.join_group(lg.pending.get(), lg.gmnum(game, GM_GROUP_ID) as u16 as i32, move |lg, joined| {
                if !joined {
                    return done(lg, false);
                }
                lg.joined_group(lg.gmnum(game, GM_GROUP_ID) as u16, true);
                let g = lg.game.get();
                if g != 0 {
                    lg.h(Op::GameDo, &[game, 2, lg.gnum(g, G_CLIENTS)]);
                }
                done(lg, true)
            });
        });
    }
    pub(crate) fn available_servers(&self) -> impl Iterator<Item = isize> + '_ {
        (0..self.h(Op::ListNum, &[0])).map(|i| self.h(Op::ListAt, &[i])).filter(|&s| s != 0)
    }

    pub(crate) fn join_server_room(&self, server: isize) {
        if self.pending.get() == 0 && server != self.current.get() {
            self.join_preferred_room(server, true, |_, _| {});
        }
    }

    fn join_default_room(&self, show_status: bool, then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static) {
        self.join_preferred_room(self.default_server(), show_status, then);
    }

    fn join_preferred_room(
        &self,
        server: isize,
        show_status: bool,
        then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static,
    ) {
        if server == 0 {
            return then(self, false);
        }
        let done = Self::pending_then(then);
        self.connect_to_server(server, show_status, move |lg, connected| {
            if !connected {
                return done(lg, false);
            }
            let mut best = 0;
            let mut i = 0;
            while i < lg.snum(server, S_GROUP_COUNT) {
                let g = lg.h(Op::ServerGroupAt, &[server, i]);
                if lg.gnum(g, G_PUBLIC_CHAT) != 0 {
                    if lg.gnum(g, G_LAST_ROOM) != 0 {
                        best = g;
                        break;
                    }
                    if best == 0
                        || (lg.gnum(g, G_NUM_CLIENTS) as i32 > lg.gnum(best, G_NUM_CLIENTS) as i32
                            && (lg.gnum(g, G_NUM_CLIENTS) as i32) < 50)
                    {
                        best = g;
                    }
                }
                i += 1;
            }
            let mut id = 0;
            if best != 0 {
                id = lg.gid(best) as i32;
            }
            lg.join_group(lg.pending.get(), id, move |lg, joined| {
                if !joined {
                    return done(lg, false);
                }
                lg.joined_group(id as u16, false);
                done(lg, true)
            });
        });
    }
    fn refresh_game_list(&self) {
        if !self.pref(P_INTERNET_SCREEN) {
            return;
        }
        self.gldo(2, 0, 0);
        while self.gldo(3, 0, 0) != 0 {
            let game = self.gldo(4, 0, 0);
            if self.gmnum(game, GM_FILTERED) == 0 {
                self.h(Op::PingGame, &[game]);
            }
        }
        self.h(Op::BroadcastLobby, &[100058]);
    }
    fn joined_group(&self, id: u16, is_game: bool) {
        let old = if is_game { self.game.get() } else { self.chat.get() };
        let p = self.pending.get();
        if p != 0 && p != self.current.get() {
            self.leave_server();
            self.idle.set(false);
            self.suppress_idle.set(false);
            self.have_game_list.set(false);
            self.assign(&self.current, self.pending.get());
            let conn = self.connection();
            if conn != 0 {
                self.conn_do(conn, 4, 0);
            }
        } else if old != 0 && self.current.get() != 0 && self.snum(self.current.get(), S_CONNECTION) != 0 {
            let conn = self.snum(self.current.get(), S_CONNECTION);
            self.conn_do(conn, 8, self.gid(old) as isize);
        }
        let current = self.current.get();
        if current == 0 {
            return;
        }
        let group = self.h(Op::ServerGroup, &[current, id as isize]);
        if is_game {
            self.set_game_room(group);
        } else {
            self.set_chat_room(group);
        }
        if group == 0 {
            return;
        }
        if self.gnum(group, G_PUBLIC_CHAT) != 0 && self.current.get() != 0 {
            self.h(Op::SetLastRoom, &[self.current.get(), group]);
        }
        let spec = (if is_game { 2 } else { 1 }) | 4;
        self.h(Op::EvJoinedRoom, &[self.current.get(), group, spec]);
    }
    fn read_game_list_complete(&self, r: isize, server: isize) {
        if server != self.current.get() {
            return;
        }
        self.gldo(1, 0, 0);
        let alert = self.pref(P_AUTO_PING);
        let mut count: isize = 0;
        let list = self.h(Op::RDataObjects, &[r, &mut count as *mut isize as isize]);
        for i in 0..count {
            let link = self.h(Op::DataObjectLink, &[list, i]);
            let group = self.h(Op::ServerGroup, &[server, link]);
            if group == 0 {
                continue;
            }
            let game = self.hold(self.h(Op::GameCreate, &[]));
            self.h(Op::GameDo, &[game.p, 4, group]);
            if !self.b(Op::GameReadDataObject, &[game.p, list, i]) {
                continue;
            }
            self.gldo(6, game.p, 0);
            if alert {
                self.h(Op::PingGame, &[game.p]);
            }
        }
        self.h(Op::EvSyncGameList, &[]);
        self.have_game_list.set(true);
        let w = self.wait_op.get();
        if w != 0 {
            self.h(Op::OpFinish, &[w]);
        }
        self.h(Op::ListFree, &[list, 1]);
    }
    fn forget_request(&self, id: u16) {
        self.join_requests.lock().unwrap_or_else(|e| e.into_inner()).retain(|r| r.client_id != id);
    }

    pub(crate) fn request_join(&self, client: isize, player: String, comment: String) {
        use std::sync::atomic::{AtomicU64, Ordering};
        static NEXT: AtomicU64 = AtomicU64::new(1);
        if self.game.get() == 0 || client == 0 {
            return;
        }
        let client_id = self.cid(client);
        let user_id = self.won_id(client);
        let request = crate::lanview::JoinRequest { key: NEXT.fetch_add(1, Ordering::Relaxed), player, comment };
        let mut requests = self.join_requests.lock().unwrap_or_else(|e| e.into_inner());
        requests.retain(|r| r.client_id != client_id);
        requests.push(PendingJoinRequest { client_id, user_id, request });
    }

    pub(crate) fn join_requests(&self) -> Vec<crate::lanview::JoinRequest> {
        self.join_requests.lock().unwrap_or_else(|e| e.into_inner()).iter().map(|r| r.request.clone()).collect()
    }

    pub(crate) fn answer_join_request(&self, key: u64, accept: bool) {
        let request = {
            let mut requests = self.join_requests.lock().unwrap_or_else(|e| e.into_inner());
            let Some(index) = requests.iter().position(|r| r.request.key == key) else { return };
            requests.remove(index)
        };
        let game = self.game.get();
        let server = self.current.get();
        if game == 0
            || server == 0
            || self.pending.get() != 0
            || self.gnum(game, G_CAPTAIN_ID) != self.snum(server, S_MY_CLIENT_ID)
        {
            return;
        }
        let conn = self.connection();
        let client = self.h(Op::ServerClient, &[server, request.client_id as isize]);
        if conn == 0
            || client == 0
            || self.won_id(client) != request.user_id
            || self.cb(client, C_IN_GAME)
            || self.cb(client, C_BLOCKED)
            || self.cb(client, C_IGNORED)
        {
            return;
        }
        self.h(Op::ConnAccept, &[conn, self.gid(game) as isize, request.client_id as isize, accept as isize]);
    }

    #[cfg(test)]
    fn accept_client(&self, event: isize) {
        let current = self.current.get();
        if current == 0 || self.game.get() == 0 {
            return;
        }
        let conn = self.snum(current, S_CONNECTION);
        if conn == 0 || self.event_num(event, E_ACCEPT_CLIENT) == 0 {
            return;
        }
        let ec = self.event_num(event, E_ACCEPT_CLIENT);
        let client = self.h(Op::ServerClient, &[current, self.cid(ec) as isize]);
        if client != self.event_num(event, E_ACCEPT_CLIENT) {
            return;
        }
        let group = self.gid(self.game.get()) as isize;
        let id = self.cid(client) as isize;
        let accepted = self.event_num(event, E_ACCEPTED);
        self.h(Op::ConnAccept, &[conn, group, id, accepted]);
    }
    fn friend_status(&self, f: isize) -> crate::lanview::FriendStatus {
        use crate::lanview::FriendStatus;
        use crate::model::{FRIEND_IN_CHAT, FRIEND_IN_GAME, FRIEND_LOCATING};

        let flags = self.fnum(f, F_FLAGS) as u8;
        if flags & FRIEND_LOCATING != 0 {
            FriendStatus::Locating
        } else if self.fnum(f, F_ANONYMOUS) != 0 || !self.b(Op::FriendAddressValid, &[f]) {
            FriendStatus::Offline
        } else if flags & FRIEND_IN_GAME != 0 {
            FriendStatus::InGame
        } else if flags & FRIEND_IN_CHAT != 0 {
            FriendStatus::InChat
        } else {
            FriendStatus::Online
        }
    }

    pub(crate) fn friends(&self) -> Vec<crate::lanview::InternetFriend> {
        (0..self.h(Op::FriendCount, &[]))
            .filter_map(|i| {
                let f = self.h(Op::FriendAt, &[i]);
                if f == 0 {
                    return None;
                }
                let user_id = self.user_id(f);
                if user_id == 0 {
                    return None;
                }
                let status = self.friend_status(f);
                use crate::lanview::FriendStatus;
                use crate::modelobj::{text, ModelText};
                let location = match status {
                    FriendStatus::Offline | FriendStatus::Locating => String::new(),
                    _ => text(f, ModelText::FriendLocation).to_string(),
                };
                Some(crate::lanview::InternetFriend {
                    user_id,
                    name: text(f, ModelText::FriendName).to_string(),
                    status,
                    location,
                })
            })
            .collect()
    }

    pub(crate) fn selected_friend_action(&self, action: crate::lanview::InternetFriendAction) {
        use crate::lanview::{FriendStatus, InternetFriendAction as Action};

        if self.pending.get() != 0 || self.connection() == 0 {
            return;
        }
        let id = match action {
            Action::Add => return self.add_friend(),
            Action::Refresh => return self.locate_friends(),
            Action::Locate(id) | Action::Remove(id) | Action::JoinRoom(id) => id,
        };
        if id == 0 {
            return;
        }
        let f = self.h(Op::FindFriend, &[id as isize]);
        if f == 0 || self.user_id(f) != id {
            return;
        }
        match action {
            Action::Locate(_) if self.friend_status(f) != FriendStatus::Locating => self.locate_friend(f, 5),
            Action::Remove(_) => self.remove_friend(f),
            Action::JoinRoom(_) if self.friend_status(f) == FriendStatus::InChat => self.join_friend(f),
            _ => {}
        }
    }

    fn remove_friend(&self, f: isize) {
        if f == 0 {
            return;
        }
        let current = self.current.get();
        if current != 0 {
            let client = self.h(Op::ServerFindByWonId, &[current, self.user_id(f) as isize]);
            if client != 0 {
                self.h(Op::ClientDo, &[client, 3, 0]);
                self.ev_client(client, 4, 2);
            }
        }
        self.ev_friend(f, 1);
        self.h(Op::RemoveFriend, &[self.user_id(f) as isize]);
    }
    #[cfg(test)]
    fn friend_action(&self, event: isize) {
        let f = self.event_num(event, E_FRIEND);
        if f == 0 {
            return;
        }
        let action = self.event_num(event, E_FRIEND_ACTION) as i32;
        let mut spec = self.event_num(event, E_FRIEND_VALUE) as i32;
        if spec == 0 {
            spec = 5;
        }
        match action {
            #[cfg(test)]
            5 | 4 => {
                if action == 5 {
                    let current = self.current.get();
                    if current != 0 {
                        let client = self.h(Op::ServerFindByWonId, &[current, self.user_id(f) as isize]);
                        if client != 0 {
                            self.show_client_options(client, spec);
                            return;
                        }
                    }
                }
                self.h(Op::FriendOptions, &[f, spec as isize]);
            }
            1 => self.locate_friend(f, spec),
            2 => self.locate_friends(),
            3 => self.remove_friend(f),
            _ => {}
        }
    }
    fn select_game(&self, game_type: i32, ping_limit: u16) -> isize {
        let config = self.h(Op::ConfigPingCeiling, &[]);
        let ceiling = routing::ping_ceiling(config >= 0, if config >= 0 { config as u16 } else { 0 });
        let mut best: Option<(u16, isize)> = None;
        self.gldo(2, 0, 0);
        while self.gldo(3, 0, 0) != 0 {
            let game = self.gldo(4, 0, 0);
            let password = self.gmnum(game, GM_PASSWORD) != 0;
            let ask = !password && self.gmnum(game, GM_ASK_TO_JOIN) != 0;
            let can_join = !password && !ask && self.gmnum(game, GM_CAN_JOIN) != 0;
            let ping = self.gmnum(game, GM_PING) as u16;
            let skill = self.gmnum(game, GM_SKILL) as i32;
            let pick = routing::quick_play_rank(password, ask, can_join, ping, skill, game_type, ping_limit, ceiling);
            if pick.action == 1 {
                let key = pick.rank as u16;
                if best.is_none_or(|(k, _)| key < k) {
                    best = Some((key, game));
                }
            } else if pick.action == 2 {
                self.h(Op::PingGame, &[game]);
            }
        }
        best.map_or(0, |(_, g)| g)
    }
    #[cfg(test)]
    fn jump_to_room(&self, event: isize) {
        let current = self.current.get();
        if self.pending.get() != 0 || current == 0 || !self.b(Op::EventAddressIs, &[event, current]) {
            return;
        }
        let group = self.h(Op::ServerGroup, &[current, self.event_num(event, E_JUMP_GROUP)]);
        if group == 0 {
            return;
        }
        if self.gnum(group, G_IS_GAME) != 0 {
            let game = self.gldo(5, self.event_num(event, E_JUMP_GROUP), 0);
            if game != 0 && self.b(Op::GameNameIsEvent, &[game, event]) {
                self.h(Op::JoinGame, &[game]);
            }
        } else {
            self.join_chat_room(self.current.get(), self.event_num(event, E_JUMP_GROUP) as u16, |_, _| {});
        }
    }
    #[cfg(test)]
    fn quick_play(&self, event: isize) {
        // the event read at each pick, as the original's (held past the waits in the game)
        self.start_quick_play(QuickPlay::Event(event));
    }

    pub(crate) fn play_skill(&self, skill: crate::lanview::QuickPlaySkill) {
        self.start_quick_play(QuickPlay::Skill(skill));
    }

    fn start_quick_play(&self, play: QuickPlay) {
        self.leave_then(move |lg, left| {
            if !left {
                return;
            }
            if lg.current.get() == 0 {
                return lg.join_default_room(false, move |lg, _| lg.quick_play_joined(play));
            }
            lg.quick_play_joined(play);
        });
    }
    /// Quick Play on a server: the game list waited for, then a game picked.
    fn quick_play_joined(&self, play: QuickPlay) {
        if self.current.get() == 0 {
            return;
        }
        if self.have_game_list.get() {
            return self.quick_play_pick(play);
        }
        let w = self.hold(self.h(Op::AsyncOpNew, &[]));
        self.assign(&self.wait_op, w.p);
        drop(w);
        let waited = WonObj::from_addr(self.wait_op.get() as usize);
        let (t, d) = (Res::RoutingLogic_GettingGameListTitle_String, Res::RoutingLogic_GettingGameListDetails_String);
        self.wait_then(waited, t, d, 1, 0, move |lg| {
            lg.assign(&lg.wait_op, 0);
            if lg.have_game_list.get() {
                lg.quick_play_pick(play);
            }
        });
    }
    /// Quick Play's pick: the best game joined, or the pings collected and the pick again, or asked to host.
    fn quick_play_pick(&self, play: QuickPlay) {
        if self.current.get() == 0 {
            return;
        }
        let skill = match &play {
            QuickPlay::Skill(skill) => *skill as i32,
            #[cfg(test)]
            QuickPlay::Event(event) => self.event_num(*event, E_QUICK_PLAY_TYPE) as i32,
        };
        let game = self.select_game(skill, 1000);
        if game != 0 {
            self.h(Op::JoinGame, &[game]);
            return;
        }
        if self.lobby(L_PINGS_TO_DO, 0) as i32 > 0 {
            let w = self.keep(self.h(Op::AsyncOpNew, &[]));
            let (t, d) =
                (Res::RoutingLogic_CollectingPingsTitle_String, Res::RoutingLogic_CollectingPingsDetails_String);
            return self.wait_then(w.obj(), t, d, 2, 1000, move |lg| {
                if lg.b(Op::OpKilled, &[w.p]) {
                    return;
                }
                drop(w);
                lg.quick_play_pick(play);
            });
        }
        let (t, d) =
            (Res::GameStagingLogic_NoQuickPlayGameTitle_String, Res::GameStagingLogic_NoQuickPlayGameDetails_String);
        self.yes_no_then(t, d, |lg, yes| {
            if yes {
                lg.lobby(L_HOST_GAME, 0);
            }
        });
    }
    fn add_client_friend(&self, client: isize) {
        if self.won_id(client) == 0 || self.cb(client, C_FRIEND) || !self.can_add_friend() {
            return;
        }
        self.h(Op::ClientDo, &[client, 3, 1]);
        self.ev_client(client, 4, 2);
        let f = self.h(Op::AddFriendOfClient, &[client]);
        if f == 0 {
            return;
        }
        let here = self.h(Op::ServerFindByWonId, &[self.current.get(), self.won_id(client) as isize]);
        if here != 0 {
            self.fdo(f, 3, self.current.get(), 0);
            self.fdo(f, 2, here, 0);
        }
        self.ev_friend(f, 0);
    }

    fn player_menu(&self, client: isize, user_id: u32, command: crate::lanview::PlayerCommand) {
        use crate::lanview::PlayerCommand as Command;
        if self.pending.get() != 0 || self.won_id(client) != user_id {
            return;
        }
        let me = self.my_client();
        if me == 0 {
            return;
        }
        if client == me {
            if let Command::Away(away) = command {
                self.suppress_idle.set(away);
                self.set_client_flags(self.connection(), AWAY, if away { AWAY } else { 0 }, 0, 0);
            }
            return;
        }
        match command {
            Command::Away(_) => {}
            Command::Block(value) => {
                self.h(Op::SetBlocked, &[client, isize::from(value)]);
            }
            Command::Ignore(value) => {
                self.h(Op::SetIgnored, &[client, isize::from(value)]);
            }
            Command::Invite(value) => {
                if self.cnum(me, C_GAME_ID) != self.cnum(client, C_GAME_ID) {
                    self.invite_client(client, value, 0);
                }
            }
            Command::Friend(true) => self.add_client_friend(client),
            Command::Friend(false) => {
                if self.cb(client, C_FRIEND) {
                    self.selected_friend_action(crate::lanview::InternetFriendAction::Remove(user_id));
                }
            }
        }
    }

    /// Actions from a selected row, after the UI thread resolves the current client.
    pub(crate) fn selected_player_action(&self, client: isize, action: crate::lanview::InternetPlayerAction) {
        if client == 0 || self.connection() == 0 {
            return;
        }
        match action {
            crate::lanview::InternetPlayerAction::Menu { user_id, command } => {
                self.player_menu(client, user_id, command)
            }
            _ if self.my_client() == client => {}
            crate::lanview::InternetPlayerAction::AddFriend => self.add_client_friend(client),
            crate::lanview::InternetPlayerAction::Moderate(input) => {
                use crate::lanview::ModerationKind;
                let mine = self.my_client();
                if mine == 0
                    || self.pending.get() != 0
                    || self.chat.get() == 0
                    || !(self.cb(mine, C_MODERATOR) || self.cb(mine, C_ADMIN))
                {
                    return;
                }
                let action = match input.kind {
                    ModerationKind::Ban => 2,
                    ModerationKind::Kick => 7,
                    ModerationKind::Mute => 8,
                    ModerationKind::Unmute => 14,
                    ModerationKind::Warn => 15,
                };
                self.admin_action_run(
                    AdminAction { action, spec: 1, client, show: true, conn: self.connection() },
                    Some(input),
                );
            }
            crate::lanview::InternetPlayerAction::Ignore(value) => {
                self.h(Op::SetIgnored, &[client, isize::from(value)]);
            }
        }
    }

    #[cfg(test)]
    fn client_action(&self, event: isize) {
        let current = self.current.get();
        if current == 0 {
            return;
        }
        let conn = self.snum(current, S_CONNECTION);
        if conn == 0 {
            return;
        }
        if self.event_num(event, E_CA_SPEC) & 4 == 0 {
            return;
        }
        let client = self.event_num(event, E_CA_CLIENT);
        if client == 0 {
            return;
        }
        match self.event_num(event, E_CA_ACTION) as i32 {
            #[cfg(test)]
            18 => self.show_client_options(client, self.event_num(event, E_CA_SPEC) as i32),
            2 | 7 | 8 | 14 | 15 => {
                let action = self.event_num(event, E_CA_ACTION) as i32;
                self.do_admin_action(action, self.event_num(event, E_CA_SPEC) as i32, client)
            }
            1 => self.add_client_friend(client),
            9 => {
                if !self.cb(client, C_FRIEND) {
                    return;
                }
                self.h(Op::ClientDo, &[client, 3, 0]);
                self.ev_client(client, 4, 2);
                let f = self.h(Op::FindFriend, &[self.won_id(client) as isize]);
                if f != 0 {
                    self.ev_friend(f, 1);
                }
                self.h(Op::RemoveFriend, &[self.won_id(client) as isize]);
            }
            3 => {
                self.h(Op::SetBlocked, &[client, 1]);
            }
            4 => {
                self.suppress_idle.set(false);
                self.set_client_flags(conn, AWAY, 0, 0, 0);
            }
            5 => {
                self.h(Op::SetIgnored, &[client, 1]);
            }
            6 => {
                self.invite_client(client, true, 0);
            }
            13 => {
                self.invite_client(client, false, 0);
            }
            10 => {
                self.suppress_idle.set(true);
                self.set_client_flags(conn, AWAY, AWAY, 0, 0);
            }
            11 => {
                self.h(Op::SetBlocked, &[client, 0]);
            }
            12 => {
                self.h(Op::SetIgnored, &[client, 0]);
            }
            16 => {
                self.h(Op::EvSetChatInput, &[client, self.event_num(event, E_CA_SPEC)]);
            }
            17 => {
                if self.cb(client, C_FRIEND) {
                    let f = self.h(Op::FindFriend, &[self.won_id(client) as isize]);
                    if f != 0 {
                        self.locate_friend(f, self.event_num(event, E_CA_SPEC) as i32);
                        return;
                    }
                }
                self.announce_client_location(client, true, self.event_num(event, E_CA_SPEC) as i32, true);
            }
            _ => {}
        }
    }
    fn invite_client(&self, client: isize, invite: bool, comment: isize) -> bool {
        if client == 0 || self.game.get() == 0 {
            return false;
        }
        let mine = self.h(Op::MyGame, &[]);
        if mine == 0 || self.gmnum(mine, GM_IS_HOST) == 0 {
            return false;
        }
        let conn = self.connection();
        if conn == 0 {
            return false;
        }
        self.h(Op::ClientDo, &[client, 4, invite as isize]);
        let group = self.gid(self.game.get()) as isize;
        let id = self.cid(client) as isize;
        self.h(Op::ConnInvite, &[conn, group, id, invite as isize, comment]);
        self.h(Op::EvInvitationSent, &[self.game.get(), client, invite as isize, comment]);
        true
    }
    pub(crate) fn prompt(&self) -> Option<(u64, crate::lanview::InternetPrompt)> {
        let state = self.prompt.lock().unwrap_or_else(|e| e.into_inner());
        state.1.clone().map(|prompt| (state.0, prompt))
    }

    fn set_prompt(&self, value: Option<crate::lanview::InternetPrompt>) {
        let mut state = self.prompt.lock().unwrap_or_else(|e| e.into_inner());
        state.0 = state.0.wrapping_add(1);
        state.1 = value;
    }

    fn room_restrictions(&self) -> std::sync::MutexGuard<'_, RoomRestrictions> {
        self.restrictions.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn moderated_chat(&self) -> Option<(isize, u16)> {
        let conn = self.connection();
        let chat = self.chat.get();
        let mine = self.my_client();
        if conn == 0
            || chat == 0
            || self.pending.get() != 0
            || mine == 0
            || !(self.cb(mine, C_MODERATOR) || self.cb(mine, C_ADMIN))
        {
            return None;
        }
        let group = self.gid(chat);
        (group != u16::MAX).then_some((conn, group))
    }

    pub(crate) fn restrictions(&self) -> Vec<crate::lanview::InternetRestriction> {
        if self.moderated_chat().is_none() {
            return Vec::new();
        }
        self.room_restrictions().rows.clone()
    }

    pub(crate) fn refresh_restrictions(&self) {
        let revision = self.room_restrictions().invalidate();
        self.request_restrictions(revision, false, false, true);
    }

    // Each operation owns its records until the completion callback. Serialize the two
    // lists because the status dialog can only own one operation at a time.
    fn request_restrictions(&self, revision: u64, muted: bool, server_wide: bool, both: bool) {
        let Some((conn, group)) = self.moderated_chat() else { return };
        let op = self.keep(self.h(Op::RNew, &[conn, RT_GET_BAD_USER_LIST]));
        if op.p == 0 {
            return;
        }
        self.rset(op.p, EE_WON_RTF_LIST_TYPE, if muted { 2 } else { 1 });
        self.rset(op.p, EE_WON_RTF_GROUP_ID, if server_wide { 0xffff } else { group as isize });
        self.rset(op.p, EE_WON_RTF_FLAGS8, 0x0f);
        let (t, d) = (Res::RoutingLogic_GetBadUsersTitle_String, Res::RoutingLogic_GetBadUsersDetails_String);
        self.wait_then(op.obj(), t, d, 1, 0, move |lg| {
            if lg.status(op.p) != 0 || lg.moderated_chat() != Some((conn, group)) {
                return;
            }
            let records = crate::dlgsplit::route_bad_users(ee_won_net::cppnet::route_op_rust(op.obj().ptr()));
            if lg.accept_restrictions(revision, muted, records) && both && !muted {
                lg.request_restrictions(revision, true, false, false);
            }
        });
    }

    fn accept_restrictions(&self, revision: u64, muted: bool, records: Vec<crate::dlgsplit::BadUserRec>) -> bool {
        use crate::lanview::{InternetRestriction, RestrictionKey};
        let mut cache = self.room_restrictions();
        if cache.revision != revision {
            return false;
        }
        let server_wide = cache.server_wide;
        cache.rows.extend(records.into_iter().filter(|r| r.user_id != 0).map(|r| InternetRestriction {
            key: RestrictionKey { revision, user_id: r.user_id, muted, server_wide },
            name: String::from_utf16_lossy(&r.name),
            reason: String::from_utf16_lossy(&r.comment),
            remaining_mins: r.expiration.div_ceil(60),
        }));
        true
    }

    pub(crate) fn remove_restriction(&self, key: crate::lanview::RestrictionKey) {
        let Some((conn, group)) = self.moderated_chat() else { return };
        let group = {
            let mut cache = self.room_restrictions();
            if cache.revision != key.revision || !cache.rows.iter().any(|r| r.key == key) {
                return;
            }
            cache.rows.retain(|r| r.key != key);
            if cache.server_wide {
                u16::MAX
            } else {
                group
            }
        };
        let action = if key.muted { Op::ConnMuteByWonId } else { Op::ConnBanByWonId };
        self.h(action, &[conn, group as isize, key.user_id as isize]);
    }

    fn set_game_room(&self, group: isize) {
        if group != self.game.get() {
            self.game_lines.lock().unwrap_or_else(|e| e.into_inner()).clear();
            self.join_requests.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        self.assign(&self.game, group);
    }

    pub(crate) fn game_lines(&self) -> Vec<crate::lanobj::LanChatLine> {
        self.game_lines.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
    }

    pub(crate) fn clear_game_chat(&self, team: bool) {
        self.game_lines.lock().unwrap_or_else(|e| e.into_inner()).retain(|line| line.team != team);
    }

    pub(crate) fn clear_room_chat(&self) {
        self.chat_lines.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }

    fn set_chat_room(&self, group: isize) {
        if group != self.chat.get() {
            self.clear_room_chat();
            self.reply_target.lock().unwrap_or_else(|e| e.into_inner()).take();
            self.room_restrictions().invalidate();
            self.set_prompt(None);
            self.assign(&self.chat, group);
        }
    }

    pub(crate) fn chat_lines(&self) -> Vec<crate::lanview::InternetChatLine> {
        self.chat_lines.lock().unwrap_or_else(|e| e.into_inner()).iter().cloned().collect()
    }

    /// RecvChat carries all four channels. Keep the staging and browser transcripts separate.
    pub(crate) fn record_chat(
        &self,
        spec: isize,
        flags: u16,
        sender: isize,
        target: Option<isize>,
        text: String,
        name: impl Fn(isize) -> String,
    ) {
        use crate::lanview::InternetChatChannel::*;
        if matches!(spec, 6 | 0x16) {
            let team = spec == 0x16;
            let game = self.game.get();
            if game == 0 || target.is_some() || flags & 4 != 0 || (flags & 0x100 != 0) != team {
                return;
            }
            // A team line is addressed to clients instead of a group. Ignore delayed
            // deliveries from a player who is not in this game anymore.
            if team && (!self.cb(sender, C_IN_GAME) || self.cnum(sender, C_GAME_ID) as u16 != self.gid(game)) {
                return;
            }
            self.push_game_line(crate::lanobj::LanChatLine {
                sender: name(sender),
                text,
                emote: flags & 2 != 0,
                team,
                ..Default::default()
            });
            return;
        }
        let channel = match (spec, flags & 4 != 0, target) {
            (5, false, None) if flags & 2 != 0 => Emote,
            (5, false, None) => Room,
            (4, true, Some(target)) => {
                let me = self.my_client();
                if me == target && me != sender {
                    let peer = crate::lanview::WhisperTarget {
                        id: crate::lanview::ClientId(self.cid(sender)),
                        user_id: self.won_id(sender),
                        name: name(sender),
                    };
                    if self.game_member(sender) {
                        self.push_game_line(crate::lanobj::LanChatLine {
                            sender: peer.name.clone(),
                            text: text.clone(),
                            whisper: Some(crate::lanview::GameWhisper::Incoming(peer.clone())),
                            ..Default::default()
                        });
                    }
                    if self.chat.get() != 0 {
                        *self.reply_target.lock().unwrap_or_else(|e| e.into_inner()) = Some(peer);
                    }
                    IncomingWhisper
                } else if me == sender {
                    if self.game_member(target) {
                        self.push_game_line(crate::lanobj::LanChatLine {
                            sender: name(sender),
                            text: text.clone(),
                            whisper: Some(crate::lanview::GameWhisper::Outgoing(name(target))),
                            ..Default::default()
                        });
                    }
                    OutgoingWhisper(name(target))
                } else {
                    return;
                }
            }
            _ => return,
        };
        if self.chat.get() != 0 {
            self.push_chat(crate::lanview::InternetChatLine { sender: name(sender), channel, text });
        }
    }

    fn game_member(&self, client: isize) -> bool {
        let game = self.game.get();
        game != 0 && self.cb(client, C_IN_GAME) && self.cnum(client, C_GAME_ID) as u16 == self.gid(game)
    }

    pub(crate) fn push_game_line(&self, line: crate::lanobj::LanChatLine) {
        let mut lines = self.game_lines.lock().unwrap_or_else(|e| e.into_inner());
        if lines.len() >= 200 {
            lines.pop_front();
        }
        lines.push_back(line);
    }

    pub(crate) fn reply_target(&self) -> Option<crate::lanview::WhisperTarget> {
        self.reply_target.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Resolve the peer once more on the routing thread. A later whisper or a
    /// replaced account must never redirect an already composed private line.
    pub(crate) fn reply_to_whisper(&self, target: &crate::lanview::WhisperTarget, text: &str) {
        if self.reply_target().as_ref() != Some(target) || self.current.get() == 0 {
            return;
        }
        self.private_line(target, text, false);
    }

    pub(crate) fn send_game_whisper(&self, target: &crate::lanview::WhisperTarget, text: &str) {
        if self.current.get() != 0 {
            self.private_line(target, text, true);
        }
    }

    fn private_line(&self, target: &crate::lanview::WhisperTarget, text: &str, game: bool) {
        let client = self.h(Op::ServerClient, &[self.current.get(), target.id.0 as isize]);
        if client == 0
            || (game && !self.game_member(client))
            || self.won_id(client) != target.user_id
            || self.cb(client, C_BLOCKED)
            || self.cb(client, C_IGNORED)
        {
            return;
        }
        self.send_chat_line(text, Some(target.id.0));
    }

    pub(crate) fn invitation_notice(&self, text: String) {
        if self.chat.get() != 0 {
            self.push_chat(crate::lanview::InternetChatLine {
                sender: String::new(),
                channel: crate::lanview::InternetChatChannel::System,
                text,
            });
        }
    }

    fn push_chat(&self, line: crate::lanview::InternetChatLine) {
        let mut lines = self.chat_lines.lock().unwrap_or_else(|e| e.into_inner());
        if lines.len() >= 200 {
            lines.pop_front();
        }
        lines.push_back(line);
    }

    /// The game room uses the group's id. Team chat uses only teammates' client
    /// ids, as in the text command parser. Never send an empty team to the group.
    pub(crate) fn send_game_line(&self, text: &str, team: bool) -> bool {
        let game = self.game.get();
        if game == 0 || self.pending.get() != 0 || text.trim().is_empty() || text.chars().count() > 256 {
            return false;
        }
        let conn = self.connection();
        if conn == 0 {
            return false;
        }
        let recipients = if team {
            let mine = self.my_client();
            if mine == 0 {
                return false;
            }
            let ids = self.teammates(mine, self.gnum(game, G_CLIENTS));
            if ids.is_empty() {
                return false;
            }
            Some(ids)
        } else {
            None
        };
        let value = ee_won_core::text::WonText::from_utf16(&text.encode_utf16().collect::<Vec<_>>());
        let gui = crate::lobbytext::gstring_of_units(value.units());
        if let Some(ids) = recipients {
            self.h(Op::ConnSendChatTo, &[conn, gui, 0x100, ids.len() as isize, ids.as_ptr() as isize]);
        } else {
            self.h(Op::ConnSendChat, &[conn, gui, 0, self.gid(game) as isize]);
        }
        crate::lobbytext::gstring_free(gui);
        true
    }

    fn teammates(&self, mine: isize, clients: isize) -> Vec<u16> {
        let mut ids = Vec::new();
        let it = self.h(Op::IterNew, &[clients]);
        while self.h(Op::IterHasMore, &[it]) != 0 {
            let c = self.h(Op::IterNext, &[it]);
            if self.b(Op::ClientIsTeammate, &[mine, c]) {
                ids.push(self.cid(c));
            }
        }
        self.h(Op::ListFree, &[it, 3]);
        ids
    }

    /// Use the same single-recipient routing request as the parser's room and whisper commands.
    pub(crate) fn send_chat_line(&self, text: &str, recipient: Option<u16>) {
        let group = self.chat.get();
        if (group == 0 && (recipient.is_none() || self.game.get() == 0))
            || self.pending.get() != 0
            || text.trim().is_empty()
            || text.chars().count() > 256
        {
            return;
        }
        let conn = self.connection();
        if conn == 0 {
            return;
        }
        let (flags, id) = match recipient {
            Some(id) if id >= 0x4002 && self.h(Op::ServerClient, &[self.current.get(), id as isize]) != 0 => (4, id),
            Some(_) => return,
            None => (0, self.gid(group)),
        };
        let value = ee_won_core::text::WonText::from_utf16(&text.encode_utf16().collect::<Vec<_>>());
        let gui = crate::lobbytext::gstring_of_units(value.units());
        self.h(Op::ConnSendChat, &[conn, gui, flags, id as isize]);
        crate::lobbytext::gstring_free(gui);
    }

    // the original's switch, a command's target checked in its case
    #[allow(clippy::collapsible_match)]
    pub(crate) fn chat_input(&self, target: isize) {
        let current = self.current.get();
        if current == 0 {
            return;
        }
        let conn = self.snum(current, S_CONNECTION);
        if conn == 0 {
            return;
        }
        let parser = self.h(Op::Parser, &[]);
        if parser == 0 || self.h(Op::ParserNum, &[parser, 0]) & 4 == 0 {
            return;
        }
        let group = self.group_of_spec(self.h(Op::ParserNum, &[parser, 0]) as i32);
        if group == 0 {
            return;
        }
        let gid = self.gid(group) as isize;
        let who = self.h(Op::ParserNum, &[parser, 3]);
        let duration = || self.h(Op::ParserNum, &[parser, 2]) as u32 as isize;
        let text = || self.text(self.h(Op::ParserText, &[parser]));
        let room_flags = || self.h(Op::ParserNum, &[parser, 0]) as u32 as i32;
        let mute = |group: isize, on: bool| {
            let d = duration();
            let t = text();
            self.h(Op::ConnMute, &[conn, group | (on as isize) << 16, d, t.p, self.cid(who) as isize]);
        };
        let ban = |group: isize| {
            let d = duration();
            let t = text();
            self.h(Op::ConnBan, &[conn, group | 1 << 16, d, t.p, self.cid(who) as isize]);
        };
        let admin = || {
            let mine = self.snum(self.current.get(), S_MY_CLIENT);
            mine != 0 && self.cb(mine, C_ADMIN)
        };
        match self.h(Op::ParserNum, &[parser, 1]) as i32 {
            1 | 3 => {
                let flags = if self.h(Op::ParserNum, &[parser, 1]) == 3 { 2 } else { 0 };
                if self.h(Op::ParserNum, &[parser, 0]) & 0x10 != 0 {
                    let mine = self.h(Op::MyClient, &[]);
                    if mine == 0 {
                        return;
                    }
                    let ids = self.teammates(mine, self.h(Op::ParserNum, &[parser, 4]));
                    let t = text();
                    self.h(Op::ConnSendChatTo, &[conn, t.p, flags | 0x100, ids.len() as isize, ids.as_ptr() as isize]);
                    drop(t);
                } else {
                    let t = text();
                    self.h(Op::ConnSendChat, &[conn, t.p, flags, gid]);
                }
            }
            2 => {
                if who != 0 {
                    let t = text();
                    self.h(Op::ConnSendChat, &[conn, t.p, 4, self.cid(who) as isize]);
                }
            }
            6 => {
                let mine = self.snum(self.current.get(), S_MY_CLIENT);
                if mine == 0 {
                    return;
                }
                self.suppress_idle.set(!self.cb(mine, C_AWAY));
                self.set_client_flags(conn, AWAY, if self.suppress_idle.get() { 8 } else { 0 }, 0, 0);
            }
            16 | 17 => {
                if who != 0 {
                    let invite = self.h(Op::ParserNum, &[parser, 1]) == 16;
                    let t = text();
                    if !self.invite_client(who, invite, t.p) {
                        drop(t);
                        self.h(Op::EvNotCaptain, &[target]);
                    }
                }
            }
            7 => {
                let mine = self.snum(self.current.get(), S_MY_CLIENT);
                if mine == 0 {
                    return;
                }
                self.want_moderator.set(!self.cb(mine, C_MODERATOR));
                self.conn_do(conn, 7, self.want_moderator.get() as isize);
            }
            10 => {
                if who != 0 {
                    mute(gid, true);
                }
            }
            8 => {
                if who != 0 {
                    mute(0xffff, true);
                }
            }
            11 => {
                if who != 0 {
                    ban(gid);
                }
            }
            9 => {
                if who != 0 {
                    ban(0xffff);
                }
            }
            12 => {
                if who != 0 {
                    mute(gid, false);
                } else {
                    self.edit_bad_user_list(true, false, room_flags());
                }
            }
            13 => {
                if who != 0 {
                    mute(0xffff, false);
                } else {
                    self.edit_bad_user_list(true, true, room_flags());
                }
            }
            5 => {
                if who != 0 {
                    self.h(Op::SetIgnored, &[who, !self.cb(who, C_IGNORED) as isize]);
                }
            }
            4 => {
                if who != 0 {
                    self.h(Op::SetBlocked, &[who, !self.cb(who, C_BLOCKED) as isize]);
                }
            }
            14 => self.edit_bad_user_list(false, false, room_flags()),
            15 => self.edit_bad_user_list(false, true, room_flags()),
            22 => {
                if admin() {
                    let t = text();
                    self.h(Op::ConnAlert, &[conn, t.p]);
                }
            }
            23 => {
                if admin() {
                    let t = text();
                    let d = duration();
                    self.h(Op::ConnStartShutdown, &[conn, t.p, d]);
                }
            }
            24 => {
                if admin() {
                    self.conn_do(conn, 6, 0);
                }
            }
            25 => {
                if who != 0 {
                    let t = text();
                    self.h(Op::ConnSendChat, &[conn, t.p, 0x10, self.cid(who) as isize]);
                }
            }
            _ => {}
        }
    }
    fn connection_closed(&self, op: isize) {
        let socket = self.h(Op::OpSocket, &[op]);
        if socket != self.connection() {
            return;
        }
        self.ev_left_room(4, true, true);
        if self.game.get() != 0 {
            self.lobby(L_GAME_DISCONNECTED, 0);
        }
        self.leave_server();
        self.message_box(Res::RoutingLogic_DisconnectedTitle_String, Res::RoutingLogic_DisconnectedDetails_String);
    }
    #[cfg(test)]
    fn create_room(&self, event: isize) {
        #[cfg(test)]
        if !self.model {
            return self.replay_create_room(event);
        }
        let server = self.h(Op::EventServer, &[event]);
        if self.pending.get() == 0 && (server == 0 || server == self.current.get()) {
            self.set_prompt(Some(crate::lanview::InternetPrompt::CreateRoom));
        }
    }

    #[cfg(test)]
    fn replay_create_room(&self, event: isize) {
        self.h(Op::DialogReset, &[D_CREATE_ROOM, 0]);
        // the event's server read after the dialog, as the original's
        self.ask_then(RouteDialog::CreateRoom, move |lg, answer| {
            if answer.accepted && lg.pending.get() == 0 {
                lg.create_room_answered(event);
            }
        });
    }
    /// The create room dialog's OK: its room made on the event's server and joined.
    #[cfg(test)]
    fn create_room_answered(&self, event: isize) {
        let name = self.keep_text(self.h(Op::DialogText, &[1]));
        let password = self.keep_text(self.h(Op::DialogText, &[2]));
        if self.h(Op::TextLength, &[name.p]) == 0 {
            return;
        }
        let mut server = self.h(Op::EventServer, &[event]);
        if server == 0 {
            server = self.current.get();
        }
        if server == 0 {
            server = self.default_server();
        }
        if server == 0 {
            return;
        }
        self.create_chat_group(server, name, password);
    }

    /// The iced dialog has already collected both fields. Only the server can assign the new group id.
    pub(crate) fn create_current_room(&self, name: &str, password: Option<&str>) {
        let server = self.current.get();
        let name = name.trim();
        if server == 0
            || self.pending.get() != 0
            || name.is_empty()
            || name.contains('\0')
            || name.chars().count() > 32
            || password.is_some_and(|p| p.trim().is_empty() || p.contains('\0') || p.chars().count() > 24)
        {
            return;
        }
        let field = |text: &str| {
            let value = ee_won_core::text::WonText::from_utf16(&text.encode_utf16().collect::<Vec<_>>());
            self.keep_text(crate::lobbytext::gstring_of_units(value.units()))
        };
        self.create_chat_group(server, field(name), field(password.unwrap_or_default()));
    }

    fn create_chat_group(&self, server: isize, name: Kept, password: Kept) {
        let done = Self::pending_then(|_, ()| {});
        self.connect_to_server(server, false, move |lg, connected| {
            if !connected {
                done(lg, ());
                drop(password);
                drop(name);
                return;
            }
            let (n, p) = (name.p, password.p);
            lg.create_group(lg.pending.get(), n, p, 0x800, move |lg, id| {
                if let Some(id) = id {
                    lg.joined_group(id, false);
                }
                done(lg, ());
                drop(password);
                drop(name);
            });
        });
    }
    fn join_chat_room(&self, server: isize, id: u16, then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static) {
        if server == 0 {
            return then(self, false);
        }
        let done = Self::pending_then(then);
        self.connect_to_server(server, false, move |lg, connected| {
            if !connected {
                return done(lg, false);
            }
            let chat = lg.chat.get();
            if chat != 0 && server == lg.current.get() && id == lg.gid(chat) {
                lg.message_box(Res::RoutingLogic_AlreadyJoinedTitle_String, Res::RoutingLogic_AlreadyInRoom_String);
                return done(lg, false);
            }
            lg.join_group(lg.pending.get(), id as i32, move |lg, joined| {
                if !joined {
                    return done(lg, false);
                }
                lg.joined_group(id, false);
                done(lg, true)
            });
        });
    }
    #[cfg(test)]
    fn join_room(&self, event: isize) {
        if self.pending.get() != 0 {
            return;
        }
        let server = self.h(Op::EventServer, &[event]);
        if server == 0 {
            return;
        }
        let mut id = self.event_num(event, E_JOIN_GROUP) as u32;
        if id == 0xffff {
            id = 0;
        }
        self.join_selected_room(server, id as u16);
    }

    pub(crate) fn join_selected_room(&self, server: isize, id: u16) {
        if self.pending.get() != 0 {
            return;
        }
        self.join_chat_room(server, id, |_, _| {});
    }
    #[cfg(test)]
    fn join_friends_room(&self, event: isize) {
        if self.pending.get() != 0 {
            return;
        }
        self.join_friend(self.event_num(event, E_JOIN_FRIEND));
    }

    fn join_friend(&self, f: isize) {
        if f == 0 {
            return;
        }
        if !self.b(Op::FriendAddressValid, &[f]) {
            return;
        }
        let server = self.h(Op::FriendServer, &[f]);
        if server == 0 {
            return;
        }
        // The friends list may change while the server connection is pending.
        let user_id = self.model.then(|| self.user_id(f));
        let done = Self::pending_then(|_, ()| {});
        self.connect_to_server(server, false, move |lg, connected| {
            if !connected {
                return done(lg, ());
            }
            // Scripted hosts perform the lookup only after a successful connection.
            let user_id = user_id.unwrap_or_else(|| lg.user_id(f));
            let client = lg.h(Op::ServerFindByWonId, &[server, user_id as isize]);
            if client == 0 {
                return done(lg, ());
            }
            let mut id: u16 = 0;
            if lg.cb(client, C_IN_CHAT) {
                id = lg.cnum(client, C_CHAT_ID) as u16;
            }
            let chat = lg.chat.get();
            if chat != 0 && server == lg.current.get() && id == lg.gid(chat) {
                lg.message_box(Res::RoutingLogic_AlreadyJoinedTitle_String, Res::RoutingLogic_AlreadyInRoom_String);
                return done(lg, ());
            }
            lg.join_group(server, id as i32, move |lg, joined| {
                if joined {
                    lg.joined_group(id, false);
                }
                done(lg, ())
            });
        });
    }
    fn create_group(
        &self,
        server: isize,
        name: isize,
        password: isize,
        flags: i32,
        then: impl FnOnce(&EeWonRouteLogic, Option<u16>) + Send + 'static,
    ) {
        if server == 0 {
            return then(self, None);
        }
        let conn = self.keep_taken(self.snum(server, S_CONNECTION));
        if conn.p == 0 {
            drop(conn);
            return then(self, None);
        }
        let op = self.keep(self.h(Op::RNew, &[conn.p, RT_CREATE_GROUP]));
        self.rtext(op.p, EE_WON_RTT_PASSWORD, password);
        self.rtext(op.p, EE_WON_RTT_NAME, name);
        self.rset(op.p, EE_WON_RTF_GROUP_FLAGS, flags as u32 as isize);
        self.rset(op.p, EE_WON_RTF_JOIN_FLAGS, 1);
        self.rset(op.p, EE_WON_RTF_LEAVE_ON_CANCEL, 1);
        let (t, d) = (Res::RoutingLogic_CreateGroupTitle_String, Res::RoutingLogic_CreateGroupDetails_String);
        self.wait_then(op.obj(), t, d, 1, 0, move |lg| {
            let id = (lg.status(op.p) == 0).then(|| lg.rgroup(op.p));
            drop(op);
            drop(conn);
            then(lg, id)
        });
    }
    fn ask_password(&self, then: impl FnOnce(&EeWonRouteLogic, Option<Kept>) + Send + 'static) {
        self.h(Op::DialogReset, &[D_PASSWORD]);
        self.ask_then(RouteDialog::Password, move |lg, answer| {
            if !answer.accepted {
                return then(lg, None);
            }
            let text = lg.answer_text(&answer, 3);
            then(lg, Some(text))
        });
    }
    fn join_group(&self, server: isize, id: i32, then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static) {
        if server == 0 {
            return then(self, false);
        }
        let conn = self.keep_taken(self.snum(server, S_CONNECTION));
        if conn.p == 0 {
            drop(conn);
            return then(self, false);
        }
        let group = self.keep_taken(self.h(Op::ServerGroup, &[server, id as isize]));
        if group.p == 0 {
            self.h(Op::ErrorDialog, &[res(Res::RoutingLogic_JoinGroupTitle_String), -2520]);
            drop(group);
            drop(conn);
            return then(self, false);
        }
        if self.gnum(group.p, G_PASSWORD) != 0 {
            return self.ask_password(move |lg, password| match password {
                Some(password) => lg.join_group_with(conn, group, password, id, then),
                None => {
                    drop(group);
                    drop(conn);
                    then(lg, false)
                }
            });
        }
        let password = self.keep_text(0);
        self.join_group_with(conn, group, password, id, then);
    }
    /// JoinGroup with its password: the join op made, then run until it is joined or fails.
    fn join_group_with(
        &self,
        conn: Kept,
        group: Kept,
        password: Kept,
        id: i32,
        then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static,
    ) {
        if self.conn_do(conn.p, 5, 0) == 0 {
            drop(password);
            drop(group);
            drop(conn);
            return then(self, false);
        }
        let op = self.keep(self.h(Op::RNew, &[conn.p, RT_JOIN_GROUP]));
        self.rset(op.p, EE_WON_RTF_GROUP_ID, id as u16 as isize);
        self.rtext(op.p, EE_WON_RTT_PASSWORD, password.p);
        self.join_group_run(JoinRun { conn, group, password, op, id }, Box::new(then));
    }
    /// One run of JoinGroup's op behind its status box; then joined, failed, or run again with a new password.
    fn join_group_run(&self, run: JoinRun, then: Then) {
        let (t, d) = if run.group.p != 0 && self.gnum(run.group.p, G_ASK_TO_JOIN) != 0 {
            (Res::RoutingLogic_AskingCaptainTitle_String, Res::RoutingLogic_AskingCaptainDetails_String)
        } else {
            (Res::RoutingLogic_JoinGroupTitle_String, Res::RoutingLogic_JoinGroupDetails_String)
        };
        self.wait_then(run.op.obj(), t, d, 1, 0, move |lg| {
            let (op, conn) = (run.op.p, run.conn.p);
            if lg.status(op) == 0 {
                return run.end(lg, true, then);
            }
            if lg.conn_do(conn, 5, 0) == 0 {
                return run.end(lg, false, then);
            }
            if lg.b(Op::OpKilled, &[op]) {
                lg.conn_do(conn, 9, run.id as u16 as isize);
                return run.end(lg, false, then);
            }
            if lg.status(op) == -2524 {
                return lg.ask_password(move |lg, password| {
                    let Some(password) = password else { return run.end(lg, false, then) };
                    lg.rtext(run.op.p, EE_WON_RTT_PASSWORD, password.p);
                    drop(password);
                    lg.join_group_run(run, then);
                });
            }
            let joined = lg.status(op) == -2504;
            run.end(lg, joined, then)
        });
    }
    #[cfg(test)]
    fn show_client_options(&self, client: isize, spec: i32) {
        let current = self.current.get();
        if current == 0 || client == 0 {
            return;
        }
        let mine = self.snum(current, S_MY_CLIENT);
        if mine == 0 {
            return;
        }
        self.h(Op::ClientOptions, &[client, mine, spec as isize]);
    }
    fn set_moderation_target(&self, op: isize, here: isize, client: isize) {
        if here != 0 {
            self.rset(op, EE_WON_RTF_CLIENT_ID, self.cid(here) as isize);
            self.rset(op, EE_WON_RTF_BY_WON_ID, 0);
            return;
        }
        let mut id = self.cnum(client, C_CDKEY_ID) as u32;
        if id == 0 {
            id = self.won_id(client);
        }
        if id == 0 {
            return;
        }
        self.rset(op, EE_WON_RTF_WON_ID, id as isize);
        self.rset(op, EE_WON_RTF_BY_WON_ID, 1);
        self.rset(op, EE_WON_RTF_IS_CDKEY, 1);
    }
    #[cfg(test)]
    fn do_admin_action(&self, action: i32, spec: i32, client: isize) {
        let conn = self.connection();
        if conn == 0 {
            return;
        }
        let mine = self.snum(self.current.get(), S_MY_CLIENT);
        if mine == 0 {
            return;
        }
        let show = self.cb(mine, C_MODERATOR) || self.cb(mine, C_ADMIN);
        if !show {
            return self.admin_action_run(AdminAction { action, spec, client, show, conn }, None);
        }
        #[cfg(test)]
        if !self.model {
            return self.replay_admin(action, spec, client);
        }
        use crate::lanview::{InternetPrompt, ModerationKind};
        let kind = match action {
            2 => ModerationKind::Ban,
            7 => ModerationKind::Kick,
            8 => ModerationKind::Mute,
            14 => ModerationKind::Unmute,
            15 => ModerationKind::Warn,
            _ => return,
        };
        if self.moderated_chat().is_some() && client != mine {
            let target = crate::lanview::internet_player(client, mine);
            self.set_prompt(Some(InternetPrompt::Moderate { id: target.id, name: target.name, kind }));
        }
    }

    #[cfg(test)]
    fn replay_admin(&self, action: i32, spec: i32, client: isize) {
        let show = true;
        self.h(Op::DialogReset, &[D_ADMIN, action as isize, client]);
        self.ask_then(RouteDialog::AdminAction, move |lg, answer| {
            if !answer.accepted {
                return;
            }
            let conn = lg.connection();
            if conn == 0 {
                return;
            }
            lg.admin_action_run(AdminAction { action, spec, client, show, conn }, None);
        });
    }
    /// The admin action after its dialog (a moderator's) or at once: its op made, run behind its status box when
    /// the dialog was shown.
    fn admin_action_run(&self, a: AdminAction, input: Option<crate::lanview::Moderation>) {
        let AdminAction { action, spec, client, show, conn } = a;
        let here = self.h(Op::ServerFindByWonId, &[self.current.get(), self.won_id(client) as isize]);
        let mut group: i32 = 0xffff;
        if spec & 2 != 0 {
            let g = self.game.get();
            if g == 0 {
                return;
            }
            group = self.gid(g) as i32;
        } else if spec & 1 != 0 {
            let c = self.chat.get();
            if c == 0 {
                return;
            }
            group = self.gid(c) as i32;
        }
        let mut explanation = self.text(0);
        let seconds: u32;
        if let Some(input) = input {
            if here != client || group == 0xffff {
                return;
            }
            let text = ee_won_core::text::WonText::from_utf16(&input.comment.encode_utf16().collect::<Vec<_>>());
            explanation = self.text(crate::lobbytext::gstring_of_units(text.units()));
            seconds = input.duration_mins.saturating_mul(60);
        } else if show {
            #[cfg(not(test))]
            return;
            #[cfg(test)]
            {
                if self.h(Op::DialogNum, &[1]) != 0 {
                    group = 0xffff;
                } else if group == 0xffff && action != 15 {
                    return;
                }
                explanation = self.text(self.h(Op::DialogText, &[4]));
                seconds = self.h(Op::DialogNum, &[2]) as u32;
            }
        } else {
            if group == 0xffff {
                return;
            }
            seconds = (action == 7) as u32;
        }
        let mut title = Res::RoutingLogic_BanClientTitle_String;
        let op = match action {
            2 | 7 => {
                if !show && spec & 2 != 0 {
                    self.h(Op::KickClient, &[client, (action == 2) as isize]);
                    return;
                }
                let ban = self.keep(self.h(Op::RNew, &[conn, RT_BAN_CLIENT]));
                if action == 2 {
                    self.rtext(ban.p, EE_WON_RTT_COMMENT, explanation.p);
                    self.rset(ban.p, EE_WON_RTF_TIME, seconds as isize);
                } else {
                    self.rset(ban.p, EE_WON_RTF_TIME, 1);
                    title = Res::RoutingLogic_KickClientTitle_String;
                }
                self.rset(ban.p, EE_WON_RTF_GROUP_ID, group as u16 as isize);
                self.set_moderation_target(ban.p, here, client);
                ban
            }
            8 | 14 => {
                let mute = self.keep(self.h(Op::RNew, &[conn, RT_MUTE_CLIENT]));
                self.rtext(mute.p, EE_WON_RTT_COMMENT, explanation.p);
                self.rset(mute.p, EE_WON_RTF_TIME, seconds as isize);
                self.rset(mute.p, EE_WON_RTF_GROUP_ID, group as u16 as isize);
                self.set_moderation_target(mute.p, here, client);
                if action == 14 {
                    title = Res::RoutingLogic_UnmuteClientTitle_String;
                    self.rset(mute.p, EE_WON_RTF_ON, 0);
                } else {
                    title = Res::RoutingLogic_MuteClientTitle_String;
                    self.rset(mute.p, EE_WON_RTF_ON, 1);
                }
                mute
            }
            15 => {
                if here != 0 {
                    self.h(Op::ConnSendChat, &[conn, explanation.p, 0x10, self.cid(here) as isize]);
                }
                return;
            }
            _ => return,
        };
        if show {
            let waited = op.obj();
            // the original's locals end with its wait: the explanation after the op
            self.wait_then(waited, title, Res::RoutingLogic_ModerateDetails_String, 1, 0, move |_| drop(op));
        } else {
            self.h(Op::RunOp, &[op.p]);
        }
    }
    fn edit_bad_user_list(&self, muted: bool, server_wide: bool, spec: i32) {
        #[cfg(test)]
        if !self.model {
            return self.replay_bad_user_list(muted, server_wide, spec);
        }
        if self.moderated_chat().is_none() || (!server_wide && self.group_of_spec(spec) != self.chat.get()) {
            return;
        }
        let revision = {
            let mut cache = self.room_restrictions();
            let revision = cache.invalidate();
            cache.server_wide = server_wide;
            revision
        };
        self.set_prompt(Some(crate::lanview::InternetPrompt::Restrictions));
        self.request_restrictions(revision, muted, server_wide, false);
    }

    #[cfg(test)]
    fn replay_bad_user_list(&self, muted: bool, server_wide: bool, spec: i32) {
        let conn = self.connection();
        if conn == 0 {
            return;
        }
        let mine = self.snum(self.current.get(), S_MY_CLIENT);
        if mine == 0 {
            return;
        }
        let moderator = self.cb(mine, C_MODERATOR) || self.cb(mine, C_ADMIN);
        let list_type: isize = if muted { 2 } else { 1 };
        let mut group: u16 = 0xffff;
        if !server_wide {
            let g = self.group_of_spec(spec);
            if g == 0 {
                return;
            }
            group = self.gid(g);
        }
        let op = self.keep(self.h(Op::RNew, &[conn, RT_GET_BAD_USER_LIST]));
        self.rset(op.p, EE_WON_RTF_LIST_TYPE, list_type);
        self.rset(op.p, EE_WON_RTF_GROUP_ID, group as isize);
        self.rset(op.p, EE_WON_RTF_FLAGS8, 0x0f);
        let (t, d) = (Res::RoutingLogic_GetBadUsersTitle_String, Res::RoutingLogic_GetBadUsersDetails_String);
        self.wait_then(op.obj(), t, d, 1, 0, move |lg| {
            if lg.status(op.p) != 0 {
                return;
            }
            lg.h(Op::BadUserSet, &[op.p, !moderator as isize]);
            lg.ask_then(RouteDialog::BadUser, move |lg, answer| {
                if !answer.accepted {
                    return drop(op);
                }
                let conn = lg.connection();
                if conn == 0 {
                    return drop(op);
                }
                let mut ids: Vec<u64> = Vec::new();
                lg.h(Op::BadUserIds, &[&mut ids as *mut Vec<u64> as isize]);
                for id in ids {
                    if list_type == 1 {
                        lg.h(Op::ConnBanByWonId, &[conn, group as isize, id as isize]);
                    } else if list_type == 2 {
                        lg.h(Op::ConnMuteByWonId, &[conn, group as isize, id as isize]);
                    }
                }
                drop(op);
            });
        });
    }
    fn locate_friend(&self, f: isize, spec: i32) {
        if f == 0 {
            return;
        }
        if !self.should_locate_friend(f, self.h(Op::Now, &[]) as u32) {
            if self.fnum(f, F_FLAGS) & 4 == 0 {
                self.announce_friend_location(f, spec);
            }
            return;
        }
        let manager = self.h(Op::UdpManager, &[]);
        if manager == 0 {
            return;
        }
        let mut count: i32 = 0;
        let mut i = 0;
        while i < self.h(Op::ListNum, &[0]) {
            let current = self.current.get();
            if current != 0 && self.b(Op::ListAddressIs, &[i, current]) {
                i += 1;
                continue;
            }
            let op = self.hold(self.h(Op::StatusOpNew, &[i, manager]));
            self.h(Op::StatusOpAddId, &[op.p, self.user_id(f) as isize]);
            self.h(Op::StatusOpRun, &[op.p]);
            count += 1;
            i += 1;
        }
        if count <= 0 {
            return;
        }
        self.fdo(f, 5, spec as isize, 0);
        self.fdo(f, 6, count as isize, 0);
        self.ev_friend(f, 2);
    }
    fn user_status_done(&self, op: isize) {
        let server = self.h(Op::StatusOpServer, &[op]);
        let now = self.h(Op::Now, &[]) as u32;
        let last = SyncCell::new(0);
        let mut changed = 0;
        let mut statuses: Vec<u64> = Vec::new();
        self.h(Op::StatusOpMap, &[op, &mut statuses as *mut Vec<u64> as isize]);
        for pair in statuses.chunks(2) {
            let (id, status) = (pair[0], pair[1] as u8);
            let f = self.h(Op::FindFriend, &[id as isize]);
            if f == 0 || self.fnum(f, F_FLAGS) & 4 == 0 {
                continue;
            }
            let mut found = false;
            if status != 0 && server != 0 {
                self.fdo(f, 3, server, status as isize);
                found = true;
            }
            let searches = (self.fnum(f, F_LAST_SEARCH) as u32).wrapping_sub(1);
            self.fdo(f, 6, searches as isize, 0);
            let remaining = self.fnum(f, F_LAST_SEARCH) as u32 as i32;
            if remaining > 0 && !found {
                continue;
            }
            self.assign(&last, f);
            changed += 1;
            self.fdo(f, 7, now as isize, 0);
            if self.fnum(f, F_SEARCH_START) != 0 {
                let start = self.fnum(f, F_SEARCH_START);
                self.h(Op::EvAnnounceFriend, &[f, start, 2]);
            }
        }
        if changed > 1 {
            self.h(Op::BroadcastLobby, &[100056]);
        } else if changed == 1 && last.get() != 0 {
            self.ev_friend(last.get(), 2);
        }
        self.assign(&last, 0);
    }
    fn locate_friends(&self) {
        let manager = self.h(Op::UdpManager, &[]);
        if manager == 0 {
            return;
        }
        let now = self.h(Op::Now, &[]) as u32;
        let others = || {
            let mut list = Vec::new();
            let mut i = 0;
            while i < self.h(Op::ListNum, &[0]) {
                let current = self.current.get();
                if !(current != 0 && self.b(Op::ListAddressIs, &[i, current])) {
                    list.push(i);
                }
                i += 1;
            }
            list
        };
        let count = others().len();
        if count == 0 {
            return;
        }
        let mut requested: Vec<u32> = Vec::new();
        let mut i = 0;
        while i < self.h(Op::FriendCount, &[]) {
            let f = self.h(Op::FriendAt, &[i]);
            if self.should_locate_friend(f, now) {
                self.fdo(f, 5, 0, 0);
                self.fdo(f, 6, count as isize, 0);
                let id = self.user_id(f);
                if let Err(at) = requested.binary_search(&id) {
                    requested.insert(at, id);
                }
            }
            i += 1;
        }
        if requested.is_empty() {
            return;
        }
        let mut i = 0;
        while i < self.h(Op::ListNum, &[0]) {
            let current = self.current.get();
            if current != 0 && self.b(Op::ListAddressIs, &[i, current]) {
                i += 1;
                continue;
            }
            let op = self.hold(self.h(Op::StatusOpNew, &[i, manager]));
            self.h(Op::StatusOpSetMap, &[op.p, requested.as_ptr() as isize, requested.len() as isize]);
            self.h(Op::StatusOpRun, &[op.p]);
            i += 1;
        }
        self.h(Op::BroadcastLobby, &[100056]);
    }
    fn connect_to_server(&self, server: isize, flag: bool, then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static) {
        if server == 0 {
            return then(self, false);
        }
        self.assign(&self.pending, server);
        if server == self.current.get() && self.snum(server, S_CONNECTED) != 0 {
            return then(self, true);
        }
        if self.game.get() != 0 {
            return self.leave_then(move |lg, left| {
                if !left {
                    return then(lg, false);
                }
                lg.connect_new(server, flag, then);
            });
        }
        self.connect_new(server, flag, then);
    }
    /// ConnectToServer's new connection: connected, registered and the server's rooms read, each behind its
    /// status box.
    fn connect_new(&self, server: isize, flag: bool, then: impl FnOnce(&EeWonRouteLogic, bool) + Send + 'static) {
        let conn = self.keep(self.h(Op::ConnNew, &[]));
        self.snum_do(server, 8, conn.p);
        let auth = self.h(Op::AuthContext, &[]);
        if auth == 0 {
            drop(conn);
            return then(self, false);
        }
        self.conn_do(conn.p, 1, auth);
        self.conn_do(conn.p, 2, 0);
        let connect = self.keep(self.h(Op::ConnectOpNew, &[conn.p, server]));
        let (t, d) = (Res::RoutingLogic_ConnectTitle_String, Res::RoutingLogic_ConnectDetails_String);
        self.wait_then(connect.obj(), t, d, 1, 0, move |lg| {
            if lg.status(connect.p) != 0 {
                drop(connect);
                drop(conn);
                return then(lg, false);
            }
            let register_flags = if lg.want_moderator.get() { 0x1d } else { 0x15 };
            let register = lg.keep(lg.h(Op::RNew, &[conn.p, RT_REGISTER_CLIENT]));
            lg.rset(register.p, EE_WON_RTF_REGISTER_FLAGS, register_flags);
            let reconnect = lg.h(Op::ReconnectId, &[server]) as u32;
            lg.rset(register.p, EE_WON_RTF_RECONNECT_ID, reconnect as isize);
            let mut client_flags = 0;
            if !lg.pref(P_FILTER) {
                client_flags = 4;
            }
            if lg.pref(P_ANONYMOUS) || flag {
                client_flags |= 0x40;
            }
            lg.rset(register.p, EE_WON_RTF_CLIENT_FLAGS, client_flags);
            let (t, d) = (Res::RoutingLogic_RegisterTitle_String, Res::RoutingLogic_RegisterDetails_String);
            lg.wait_then(register.obj(), t, d, 1, 0, move |lg| {
                if lg.status(register.p) != 0 {
                    drop(register);
                    drop(connect);
                    drop(conn);
                    return then(lg, false);
                }
                let reconnect = lg.rnum(register.p, EE_WON_RTF_RECONNECT_ID) as u32;
                lg.h(Op::SetReconnectId, &[server, reconnect as isize]);
                lg.h(Op::ServerSyncClients, &[server, register.p]);
                lg.snum_do(server, 7, lg.rclient(register.p) as isize);
                lg.conn_do(conn.p, 3, 0);
                if flag && !lg.pref(P_ANONYMOUS) {
                    lg.set_client_flags(conn.p, 0x40, 0, 0, 0);
                }
                let groups = lg.keep(lg.h(Op::RNew, &[conn.p, RT_GET_GROUP_LIST]));
                lg.rset(groups.p, EE_WON_RTF_FLAGS16, 0xff);
                let (t, d) = (Res::RoutingLogic_QueryGroupsTitle_String, Res::RoutingLogic_QueryGroupsDetails_String);
                lg.wait_then(groups.obj(), t, d, 1, 0, move |lg| {
                    let ok = lg.status(groups.p) == 0;
                    if ok {
                        lg.h(Op::ServerSyncGroups, &[server, groups.p, 1]);
                        lg.h(Op::EvServerChanged, &[server, 2]);
                        lg.snum_do(server, 3, 0);
                        lg.h(Op::BroadcastLobby, &[100056]);
                    }
                    drop(groups);
                    drop(register);
                    drop(connect);
                    drop(conn);
                    then(lg, ok)
                });
            });
        });
    }
    fn add_friend(&self) {
        if !self.can_add_friend() {
            return;
        }
        self.h(Op::DialogReset, &[D_ADD_FRIEND]);
        self.ask_then(RouteDialog::AddFriend, |lg, answer| {
            if answer.accepted {
                lg.add_friend_named(&answer);
            }
        });
    }
    /// The add friend dialog's OK: the name's user id looked up, then the friend added.
    fn add_friend_named(&self, answer: &DialogAnswer) {
        let servers = self.h(Op::AccountServers, &[]);
        if servers == 0 {
            return;
        }
        let name = self.answer_text(answer, 5);
        if !self.model {
            let mut status: i32 = 0;
            let id = self.h(Op::UserIdLookup, &[servers, name.p, &mut status as *mut i32 as isize]) as u32;
            return self.friend_found(&name, id, status);
        }
        // the lookup's op behind the add-friend status box (netlogicops' composition in a driver-less run)
        let n = self.h(Op::TextUnits, &[name.p, 0]).max(0) as usize;
        let mut units = vec![0u32; n];
        if n != 0 {
            self.h(Op::TextUnits, &[name.p, units.as_mut_ptr() as isize]);
        }
        let bytes = utf16le(&units);
        let op = self.keep(self.h(Op::UserIdOpNew, &[bytes.as_ptr() as isize, bytes.len() as isize, servers]));
        let (t, d) = (Res::AddFriendDialog_StatusTitle_String, Res::AddFriendDialog_StatusDetails_String);
        self.wait_then(op.obj(), t, d, 1, 0, move |lg| {
            let id = lg.h(Op::OpUserId, &[op.p]) as u32;
            let status = lg.status(op.p);
            drop(op);
            lg.friend_found(&name, id, status);
        });
    }
    /// The add friend lookup's end: the friend added when it was found.
    fn friend_found(&self, name: &Kept, id: u32, status: i32) {
        if status != 0 || id == 0 {
            return;
        }
        let f = self.h(Op::AddFriendNamed, &[name.p, id as isize]);
        if f != 0 {
            let current = self.current.get();
            if current != 0 {
                let client = self.h(Op::ServerFindByWonId, &[current, self.user_id(f) as isize]);
                if client != 0 {
                    self.h(Op::ClientDo, &[client, 3, 1]);
                    self.fdo(f, 3, self.current.get(), 0);
                    self.fdo(f, 2, client, 0);
                    self.ev_client(client, 4, 2);
                }
            }
            self.ev_friend(f, 0);
        }
    }
    fn query_server_groups_done(&self, op: isize, preview: bool) {
        let servers = self.h(Op::LobbyServerList, &[]);
        if servers == 0 {
            return;
        }
        let server = self.h(Op::ServerListFind, &[servers, op]);
        if server == 0 {
            return;
        }
        self.snum_do(server, 5, 0);
        // An older directory preview must not overwrite the connected server's
        // authoritative group list or one being installed by a new connection.
        if preview && (server == self.current.get() || server == self.pending.get()) {
            return;
        }
        if self.status(op) != 0 {
            self.last_server_refresh.set(0);
            self.snum_do(server, 6, 0);
        }
        self.h(Op::SyncGroupsOfQuery, &[server, op]);
        self.h(Op::EvServerChanged, &[server, 2]);
    }
    #[cfg(test)]
    fn handle_query_server_groups(&self, event: isize) {
        self.request_server_groups(self.h(Op::EventServer, &[event]));
    }

    pub(crate) fn query_server_groups(&self, server: isize) {
        if self.pending.get() == 0 && server != self.current.get() {
            self.request_server_groups(server);
        }
    }

    fn request_server_groups(&self, server: isize) {
        if server == 0 {
            return;
        }
        let now = self.h(Op::Now, &[]) as i64;
        if self.snum(server, S_CONNECTED) != 0
            || self.snum(server, S_QUERYING) != 0
            || ((now as u32).wrapping_sub(self.snum(server, S_LAST_PING) as u32) as i32) < 30
        {
            return;
        }
        self.snum_do(server, 4, 0);
        self.h(Op::EvServerChanged, &[server, 2]);
        self.snum_do(server, 5, 1);
        self.snum_do(server, 6, now as u32 as isize);
        self.h(Op::GroupQueryRun, &[server]);
    }
    fn refresh_server_list(&self, then: impl FnOnce(&EeWonRouteLogic) + Send + 'static) {
        let context = self.keep(self.h(Op::RoomDirServers, &[]));
        let config = self.b(Op::HasConfig, &[]);
        if context.p == 0 || !config {
            drop(context);
            return then(self);
        }
        let refresh = self.h(Op::Now, &[]) as i64;
        if ((refresh as u32).wrapping_sub(self.last_server_refresh.get() as u32) as i32) >= 300
            || self.h(Op::ListNum, &[1]) != 0
        {
            return self.dir_op_then(context.p, move |lg, op| {
                if lg.status(op.p) != 0 {
                    drop(op);
                    drop(context);
                    return then(lg);
                }
                let mut empty: isize = 0;
                let entities = lg.h(Op::DirEntities, &[op.p, &mut empty as *mut isize as isize]);
                if empty != 0 {
                    lg.h(Op::DirNotifyFailed, &[context.p, op.p]);
                }
                lg.h(Op::DirUpdate, &[entities]);
                lg.h(Op::ListFree, &[entities, 2]);
                lg.last_server_refresh.set(refresh);
                drop(op);
                lg.ping_servers();
                drop(context);
                then(lg)
            });
        }
        self.ping_servers();
        drop(context);
        then(self)
    }
    /// The room directory's op of the context `context` run behind the getting-rooms status box: `then` gets it.
    fn dir_op_then(&self, context: isize, then: impl FnOnce(&EeWonRouteLogic, Kept) + Send + 'static) {
        if !self.model {
            let op = self.keep(self.h(Op::DirOpRun, &[context]));
            return then(self, op);
        }
        let dir = crate::lobbyconf::current().map(|c| c.product_directory.clone()).unwrap_or_default();
        let op = self.keep(self.h(Op::DirOpNew, &[context, dir.as_ptr() as isize, dir.len() as isize]));
        let (t, d) = (Res::LobbyContainer_GettingRoomsTitle_String, Res::LobbyContainer_GettingRoomsDetails_String);
        self.wait_then(op.obj(), t, d, 1, 0, move |lg| then(lg, op));
    }
    /// The servers not connected and not pinged for 30 s pinged, then the server list's change told.
    fn ping_servers(&self) {
        let now = self.h(Op::Now, &[]) as i64;
        let mut i = 0;
        while i < self.h(Op::ListNum, &[0]) {
            let s = self.h(Op::ListAt, &[i]);
            if self.snum(s, S_CONNECTED) == 0
                && ((now as u32).wrapping_sub(self.snum(s, S_LAST_PING) as u32) as i32) >= 30
            {
                self.snum_do(s, 4, 0);
            }
            i += 1;
        }
        self.h(Op::BroadcastLobby, &[100053]);
    }
    /// An explicit refresh from an open room picker must not reopen it if the
    /// user cancels before the directory answers.
    pub(crate) fn refresh_rooms(&self) {
        if self.pending.get() == 0 {
            self.refresh_server_list(|_| {});
        }
    }

    fn room_list_ready(&self) {
        if self.model {
            self.set_prompt(Some(crate::lanview::InternetPrompt::ChooseRoom));
        }
        #[cfg(test)]
        if !self.model {
            self.dialog_do(6);
        }
    }

    fn enter_internet_screen(&self, join: bool) {
        self.refresh_server_list(move |lg| {
            if lg.h(Op::ListNum, &[1]) != 0 {
                lg.message_box(Res::RoutingLogic_NoServersTitle_String, Res::RoutingLogic_NoServersDetails_String);
                return;
            }
            if !join {
                lg.room_list_ready();
                return lg.internet_entered();
            }
            lg.join_default_room(false, |lg, joined| {
                if joined {
                    return lg.internet_entered();
                }
                if lg.pref(P_CANCELLED) {
                    lg.lobby(L_LOGOUT, 0);
                    return;
                }
                lg.room_list_ready();
                lg.internet_entered();
            });
        });
    }
    /// EnterInternetScreen's end: the Internet screen shown, the logon sound played.
    fn internet_entered(&self) {
        self.lobby(L_SHOW_INTERNET, 0);
        if self.pref(P_LOBBY_SOUND) && !self.pref(P_LOBBY_MUSIC) {
            self.sound(Res::LobbyGlobal_SierraLogon_Sound);
        }
    }
    fn client_flag_setting(&self, dirty_words: bool) {
        let conn = self.connection();
        if conn == 0 {
            return;
        }
        let (mask, flags) = if dirty_words {
            routing::dirty_word_flags(self.pref(P_FILTER))
        } else {
            routing::anonymous_flags(self.pref(P_ANONYMOUS))
        };
        self.set_client_flags(conn, mask as isize, flags as isize, 0, 0);
    }
    fn can_add_friend(&self) -> bool {
        if !routing::can_add_friend(self.h(Op::FriendCount, &[]) as usize) {
            self.message_box(
                Res::RoutingLogic_TooManyFriendsTitle_String,
                Res::RoutingLogic_TooManyFriendsDetails_String,
            );
            return false;
        }
        true
    }
    fn logout(&self) {
        let auth = self.h(Op::AuthContext, &[]);
        if auth != 0 {
            self.h(Op::AuthStopRefresh, &[auth]);
        }
        self.want_moderator.set(false);
        self.set_prompt(None);
        #[cfg(test)]
        self.h(Op::DialogReset, &[D_CREATE_ROOM, 1]);
        self.clear_pending();
        self.leave_server();
    }
    fn control(&self, which: isize) {
        match which {
            1 => self.refresh_server_list(Self::room_list_ready),
            2 => self.add_friend(),
            3 => self.client_flag_setting(false),
            4 => self.client_flag_setting(true),
            5 => self.locate_friends(),
            6 => self.refresh_game_list(),
            _ => {}
        }
    }
    fn notify(&self, code: isize, op: isize) {
        if self.b(Op::Killed, &[]) || self.b(Op::OpKilled, &[op]) {
            return;
        }
        let server = self.server_of_op(op);
        if server == 0 {
            return;
        }
        match code {
            N_CLIENT_JOINED_SERVER => self.client_joined_server(op, server),
            N_CLIENT_LEFT_SERVER => self.client_left_server(op, server),
            N_CLIENT_JOINED_GROUP => self.client_joined_group(op, server),
            N_CLIENT_LEFT_GROUP => self.client_left_group(op, server),
            N_PEER_CHAT => self.peer_chat(op, server),
            N_PEER_DATA => self.peer_data(op, server),
            N_CLIENT_FLAGS => self.client_flags_changed(op, server),
            N_MEMBER_FLAGS => self.member_flags_changed(op, server),
            N_GROUP_CREATED => self.group_created(op, server),
            N_GROUP_DELETED => self.group_deleted(op, server),
            N_CAPTAIN => self.group_captain_changed(op, server),
            N_DATA_CREATED => self.data_object_created(op, server),
            N_DATA_DELETED => self.data_object_deleted(op, server),
            N_INVITATION => self.group_invitation(op, server),
            N_JOIN_ATTEMPT => self.group_join_attempt(op, server),
            N_BANNED => self.you_were_banned(op, server),
            N_MUTED => self.you_were_muted(op, server),
            N_ALERT => self.alert(op, 0),
            N_SHUTDOWN_STARTED => self.alert(op, 1),
            N_SHUTDOWN_ABORTED => self.alert(op, 2),
            N_GAME_LIST => self.read_game_list_complete(op, server),
            _ => {}
        }
    }

    pub fn call(&self, call: Call, a: isize, b: isize) -> isize {
        match call {
            Call::HostGame => {
                self.answer_after(|lg, then| lg.host_game(a, then), crate::stagingobj::EeWonStaging::net_host_finished)
            }
            Call::JoinGame => {
                self.answer_after(|lg, then| lg.join_game(a, then), crate::stagingobj::EeWonStaging::net_join_finished)
            }
            Call::ClientList => self.client_list(),
            Call::MyClient => self.my_client(),
            Call::SendToCaptain => {
                self.send_data(a, None, true);
                0
            }
            Call::BroadcastToGame => {
                self.send_data(a, None, false);
                0
            }
            Call::SendToClient => {
                self.send_data(b, Some(a), false);
                0
            }
            Call::Advertise => {
                self.advertise(a);
                0
            }
            Call::RemoveAdvertisement => {
                self.remove_advertisement();
                0
            }
            Call::KickClient => {
                self.kick_client(a, b != 0);
                0
            }
            Call::SetGameInProgress => {
                self.set_game_in_progress(a != 0);
                0
            }
            Call::Reset => {
                self.reset();
                0
            }
            Call::LeaveGame => {
                self.leave_game();
                0
            }
            Call::Suspend => {
                self.suspend();
                0
            }
            Call::Resume => {
                self.resume();
                0
            }
            Call::Logout => {
                self.logout();
                0
            }
            Call::EnterInternet => {
                self.enter_internet_screen(a != 0);
                0
            }
            Call::Control => {
                self.control(a);
                0
            }
            Call::Notify => {
                self.notify(a, b);
                0
            }
            Call::UserStatusDone => {
                self.user_status_done(a);
                0
            }
            Call::GroupsDone => {
                // Only model requests are previews. The original replay also queries active servers.
                self.query_server_groups_done(a, self.model);
                0
            }
            Call::ConnectionClosed => {
                self.connection_closed(a);
                0
            }
            Call::Field => match a {
                0 => self.current.get(),
                1 => self.chat.get(),
                2 => self.pending.get(),
                3 => self.game.get(),
                4 => self.wait_op.get(),
                5 => self.suppress_idle.get() as isize,
                6 => self.idle.get() as isize,
                7 => self.have_game_list.get() as isize,
                8 => self.want_moderator.get() as isize,
                9 => self.last_server_refresh.get() as isize,
                _ => 0,
            },
        }
    }

    /// The members' references given back (the destructor's), the game room's first as the original's.
    fn release_all(&self) {
        self.set_game_room(0);
        self.set_chat_room(0);
        for cell in [&self.pending, &self.current, &self.wait_op] {
            self.assign(cell, 0);
        }
    }
}

/// The routing connection's requests the game's logic makes in Rust since WONLobby round 14 (RoutingLogic.cpp's
/// cases for them are gone, and with them `RoutingConnection`'s helpers): an op's request kind (`EE_WON_RTQ_*`)
/// and its values in the helper's parameter order, as the C++ case's helper built them from the host's arguments
/// (`g`: the connection and the op's four arguments; `text` reads a `GUIString*` as UTF-16 little-endian bytes, 0
/// the empty text). The buffers' ops (`ConnSendData`, `ConnAdvertise`) and the connection's own calls stay the
/// host's. An `unsigned long` is 32 bits, as in the original.
pub(crate) fn conn_request(op: Op, g: [isize; 5], text: &dyn Fn(isize) -> Vec<u8>) -> Option<(i32, Vec<Value>)> {
    use ee_won_net::routecpp::*;
    let n = |x: i64| Value { num: x, bytes: Vec::new() };
    let w = |p: isize| Value { num: 0, bytes: if p == 0 { Vec::new() } else { text(p) } };
    let ids = |v: &[u16]| Value { num: 0, bytes: v.iter().flat_map(|i| i.to_le_bytes()).collect() };
    let s = |x: isize| n(i64::from(x as u16));
    let ul = |x: isize| n(i64::from(x as u32));
    let on = |x: isize| n(i64::from(x != 0));
    let [_, b, c, d, e] = g;
    Some(match op {
        Op::ConnDo => match b {
            6 => (EE_WON_RTQ_ABORT_SHUTDOWN, vec![]),
            7 => (EE_WON_RTQ_MODERATOR, vec![on(c)]),
            8 => (EE_WON_RTQ_LEAVE, vec![s(c)]),
            9 => (EE_WON_RTQ_CANCEL_JOIN, vec![s(c), n(1)]),
            // the logic's game data type, "G" from the constructor, and an empty name
            10 => (EE_WON_RTQ_DELETE_DATA, vec![s(c), Value { num: 0, bytes: b"G".to_vec() }, w(0)]),
            _ => return None,
        },
        Op::ConnSetClientFlags => (EE_WON_RTQ_SET_CLIENT_FLAGS, vec![ul(b), ul(c), ul(d), ul(e)]),
        Op::ConnSetGroupFlags => (EE_WON_RTQ_SET_GROUP_FLAGS, vec![s(b), ul(c), ul(d), n(0), n(0)]),
        Op::ConnBan | Op::ConnMute => {
            let kind = if op == Op::ConnBan { EE_WON_RTQ_BAN } else { EE_WON_RTQ_MUTE };
            (kind, vec![s(b), on(b >> 16), ul(c), w(d), s(e)])
        }
        Op::ConnBanByWonId | Op::ConnMuteByWonId => {
            let kind = if op == Op::ConnBanByWonId { EE_WON_RTQ_BAN_WON_ID } else { EE_WON_RTQ_MUTE_WON_ID };
            (kind, vec![s(b), n(0), n(0), w(0), ul(c)])
        }
        Op::ConnAccept => (EE_WON_RTQ_ACCEPT, vec![s(b), s(c), on(d), w(0)]),
        Op::ConnInvite => (EE_WON_RTQ_INVITE, vec![s(b), s(c), on(d), w(e)]),
        // SendChat(text, flags, recipient): SendChatTo with the flags cut to 16 bits and a list of one
        Op::ConnSendChat => (EE_WON_RTQ_CHAT, vec![w(b), s(c), ids(&[d as u16])]),
        Op::ConnSendChatTo => {
            let v: Vec<u16> = if e == 0 || d <= 0 {
                Vec::new()
            } else {
                // SAFETY: the logic passes `d` ids at `e`, live for the call
                unsafe { std::slice::from_raw_parts(e as *const u16, d as usize) }.to_vec()
            };
            (EE_WON_RTQ_CHAT, vec![w(b), s(c), ids(&v)])
        }
        Op::ConnAlert => (EE_WON_RTQ_ALERT, vec![w(b)]),
        Op::ConnStartShutdown => (EE_WON_RTQ_START_SHUTDOWN, vec![w(b), ul(c)]),
        _ => return None,
    })
}

/// A `wchar_t` text's units (16-bit units on Windows, code points elsewhere) as UTF-16 little-endian bytes, as
/// `WideAppendUtf16LE` makes them.
pub(crate) fn utf16le(units: &[u32]) -> Vec<u8> {
    let v: Vec<u16> = if cfg!(windows) {
        units.iter().map(|&u| u as u16).collect()
    } else {
        ee_won_net::text::utf16_from_utf32(units)
    };
    ee_won_net::text::utf16_to_le_bytes(&v)
}

// ---- sink helper

/// Pushes a number to a sink an op was given (`BadUserIds`, `StatusOpMap`).
///
/// # Safety
/// `sink` is the pointer the op was given.
pub(crate) unsafe fn ee_won_routelogic_push(sink: *mut c_void, value: u64) {
    // SAFETY: the caller's: the sink is a `Vec<u64>` of the op's caller.
    unsafe { (*(sink as *mut Vec<u64>)).push(value) };
}

#[cfg(test)]
#[path = "routelogic_tests.rs"]
mod tests;
