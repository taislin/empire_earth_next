//! The lobby's three options popups as one Rust object (R6 WONLobby round 3): ClientOptionsPopup (a player's menu:
//! whisper, invite, friends, ignore, block, AFK, the captain's and moderator's actions), GameOptionsPopup (a game's
//! menu: join, ping, details, remove) and FriendOptionsPopup (a friend's menu: locate, refresh, remove). Each was a
//! `Container` holding a `PopupMenu`, its subject (the client, game or friend) and the room's flags; `Init` filled the
//! menu by rules and `HandleComponentEvent` turned a left click on an entry into the subject's action event.
//!
//! The C++ keeps one shell, `LobbyRustPopup : Container` (HandleComponentEvent forwards here), and the three class
//! names with their `Init` forwarders, so their creators (LanLogic's and StagingLogic's hosts, RoutingLogic) did not
//! change. Every call on the menu, the popup, its subject, a font, the lobby's config or an event is one op of the host
//! given to `ee_won_lobbypopup_new` (`LobbyPopupHost` in `WONLobby/LobbyDialogHost.cpp`), the original's statements
//! with no decision between them. What the original held by `SmartPtr` (the menu, the subject, Init's two local fonts)
//! is held by reference through `AddRef`/`Release` ops in the original's order.

use std::ffi::c_void;
use std::ops::Deref;
use std::sync::Arc;

use ee_won_core::handles::SyncCell;

/// The popup kinds.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyPopupKind {
    Client = 0,
    Game = 1,
    Friend = 2,
}

/// The menu entries' texts (the lobby's resource strings).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyPopupString {
    Whisper = 0,
    Invite,
    Uninvite,
    /// `FriendOptionsCtrl_Locate_String` (the client menu's and the friend menu's)
    Locate,
    AddToFriends,
    RemoveFromFriends,
    ClearAfk,
    SetAfk,
    Ignore,
    Unignore,
    Block,
    Unblock,
    Warn,
    UnMute,
    Mute,
    Kick,
    Ban,
    GameJoin,
    GamePing,
    GameQueryDetails,
    GameHideDetails,
    GameShowDetails,
    GameRemove,
    FriendRefreshList,
    /// `FriendOptionsCtrl_RemoveFromFriends_String`
    FriendRemove,
}

/// The event an inward `Event` carries (the C++ shell maps the `ComponentEvent`'s type).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyPopupEvent {
    Other = 0,
    /// `ComponentEvent_ListItemUpClicked` (a `ListItemClickedEvent`)
    ItemUpClicked = 1,
}

/// The ops (`a`, `b`, `c` as documented; "the popup" is the C++ popup this object belongs to).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyPopupOp {
    /// `new PopupMenu` (no reference added).
    MenuNew = 1,
    /// `a->AddRef()` (a `SmartPtr`'s reference: the menu, the subject, a font).
    AddRef,
    /// `a->Release()`.
    Release,
    /// `this->AddChild((Component*)a)`.
    AddChild,
    /// `((PopupMenu*)a)->Clear(false)`.
    MenuClear,
    /// `((PopupMenu*)a)->mFont.get()` with a reference added (the original's local `SmartPtr`), or NULL.
    MenuFont,
    /// `this->GetFontMod((Font*)a, 1, 0)` with a reference added.
    PopupFontMod,
    /// `((PopupMenu*)a)->GetFontMod((Font*)b, 1, 0)` with a reference added.
    MenuFontMod,
    /// `((PopupMenu*)a)->SetFont((Font*)b)`.
    MenuSetFont,
    /// `((PopupMenu*)a)->mFont = (Font*)b`.
    MenuAssignFont,
    /// `((PopupMenu*)a)->AddItem(((LobbyClient*)b)->GetName(), 0)->mSelectable = false`.
    MenuTitleClient,
    /// `((PopupMenu*)a)->AddItem(((LobbyGame*)b)->GetName(), 0)->mSelectable = false`.
    MenuTitleGame,
    /// `((PopupMenu*)a)->AddItem(((LobbyFriend*)b)->GetName(), 0)->mSelectable = false`.
    MenuTitleFriend,
    /// `sprintf(aBuffer, "%d", b); ((PopupMenu*)a)->AddItem(GUIString(aBuffer), 0)->mSelectable = false`.
    MenuTitleNumber,
    /// `((PopupMenu*)a)->AddItem(the string b, NULL, NULL, c)`.
    MenuAddItem,
    /// `((PopupMenu*)a)->AddSeperator()`.
    MenuAddSeparator,
    /// `((Component*)a)->Width()`.
    Width,
    /// `((Component*)a)->Height()`.
    Height,
    /// `this->SetSize(a, b)`.
    SetSize,
    /// `((LobbyClient*)a)->IsModerator()` (0 or 1).
    ClientIsModerator,
    /// `((LobbyClient*)a)->IsCaptain(b != 0)` (0 or 1).
    ClientIsCaptain,
    /// `((LobbyClient*)a)->GetClientId()`.
    ClientId,
    /// `((LobbyClient*)a)->GetWONUserId()`.
    ClientWonUserId,
    /// `((LobbyClient*)a)->GetGameGroupId()`.
    ClientGameGroupId,
    /// `((LobbyClient*)a)->IsInvited()` (0 or 1).
    ClientIsInvited,
    /// `((LobbyClient*)a)->IsFriend()` (0 or 1).
    ClientIsFriend,
    /// `((LobbyClient*)a)->IsAway()` (0 or 1).
    ClientIsAway,
    /// `((LobbyClient*)a)->IsIgnored()` (0 or 1).
    ClientIsIgnored,
    /// `((LobbyClient*)a)->IsBlocked()` (0 or 1).
    ClientIsBlocked,
    /// `((LobbyClient*)a)->IsMuted(b != 0)` (0 or 1).
    ClientIsMuted,
    /// `((LobbyGame*)a)->CanJoin()` (0 or 1).
    GameCanJoin,
    /// `((LobbyGame*)a)->IsInProgress()` (0 or 1).
    GameInProgress,
    /// `((LobbyGame*)a)->GetGameType()`.
    GameType,
    /// `((LobbyGame*)a)->GetShowDetails()` (0 or 1).
    GameShowDetails,
    /// `GetLobbyConfig()`.
    Config,
    /// `((LobbyConfig*)a)->GetNoPingInProgress()` (0 or 1).
    ConfigNoPingInProgress,
    /// `Container::HandleComponentEvent(a)` on the popup.
    BaseEvent,
    /// `((ListItemClickedEvent*)a)->mItem.get()`.
    EventItem,
    /// `((ListItemClickedEvent*)a)->mButton`.
    EventButton,
    /// `((MenuItem*)a)->mMenuId`.
    ItemMenuId,
    /// `this->DeliverEvent(new ClientActionEvent(a, c, (LobbyClient*)b), false)`.
    DeliverClient,
    /// `this->DeliverEvent(new GameActionEvent(a, (LobbyGame*)b), false)`.
    DeliverGame,
    /// `this->DeliverEvent(new FriendActionEvent(a, (LobbyFriend*)b, c), false)`.
    DeliverFriend,
    /// `this->GetRoot()->ClosePopup(this)`.
    ClosePopup,
    /// `((PopupMenu*)a)->AddItem(gLobbyResources[b].mString, NULL, NULL, c)` (R6 WONLobby round 17: `MenuAddItem`'s
    /// string as its resource row in the game).
    MenuAddRes,
}

/// The resource row of a menu string (LobbyDialogHost.cpp's `PopupString` as it was).
pub(crate) fn string_row(s: isize) -> Option<crate::resource::EeWonLobbyRes> {
    use crate::resource::EeWonLobbyRes as R;
    use EeWonLobbyPopupString as S;
    const T: [(S, R); 25] = [
        (S::Whisper, R::ClientOptionsCtrl_Whisper_String),
        (S::Invite, R::ClientOptionsCtrl_Invite_String),
        (S::Uninvite, R::ClientOptionsCtrl_Uninvite_String),
        (S::Locate, R::FriendOptionsCtrl_Locate_String),
        (S::AddToFriends, R::ClientOptionsCtrl_AddToFriends_String),
        (S::RemoveFromFriends, R::ClientOptionsCtrl_RemoveFromFriends_String),
        (S::ClearAfk, R::ClientOptionsCtrl_ClearAFK_String),
        (S::SetAfk, R::ClientOptionsCtrl_SetAFK_String),
        (S::Ignore, R::ClientOptionsCtrl_Ignore_String),
        (S::Unignore, R::ClientOptionsCtrl_Unignore_String),
        (S::Block, R::ClientOptionsCtrl_Block_String),
        (S::Unblock, R::ClientOptionsCtrl_Unblock_String),
        (S::Warn, R::ClientOptionsCtrl_Warn_String),
        (S::UnMute, R::ClientOptionsCtrl_UnMute_String),
        (S::Mute, R::ClientOptionsCtrl_Mute_String),
        (S::Kick, R::ClientOptionsCtrl_Kick_String),
        (S::Ban, R::ClientOptionsCtrl_Ban_String),
        (S::GameJoin, R::GameOptionsPopup_Join_String),
        (S::GamePing, R::GameOptionsPopup_Ping_String),
        (S::GameQueryDetails, R::GameOptionsPopup_QueryDetails_String),
        (S::GameHideDetails, R::GameOptionsPopup_HideDetails_String),
        (S::GameShowDetails, R::GameOptionsPopup_ShowDetails_String),
        (S::GameRemove, R::GameOptionsPopup_Remove_String),
        (S::FriendRefreshList, R::FriendOptionsCtrl_RefreshList_String),
        (S::FriendRemove, R::FriendOptionsCtrl_RemoveFromFriends_String),
    ];
    T.iter().find(|(k, _)| *k as isize == s).map(|&(_, r)| r)
}

/// The op that sends a string op's string as its resource row in the game.
fn game_string_op(op: EeWonLobbyPopupOp) -> Option<EeWonLobbyPopupOp> {
    match op {
        EeWonLobbyPopupOp::MenuAddItem => Some(EeWonLobbyPopupOp::MenuAddRes),
        _ => None,
    }
}

/// The inward calls.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonLobbyPopupCall {
    /// The constructor's body: the menu made, held and added.
    Construct = 1,
    /// ClientOptionsPopup: `Init((LobbyClient*)a, (LobbyClient*)b, c)`; GameOptionsPopup: `Init((LobbyGame*)a)`;
    /// FriendOptionsPopup: `Init((LobbyFriend*)a, b)`.
    Init,
    /// `HandleComponentEvent(a)`: `b` the `EeWonLobbyPopupEvent`.
    Event,
    /// a member: 0 the menu, 1 the subject, 2 the room flags.
    Field,
    /// `HandleComponentEvent(a)` with `b` the event's `mType` (evmap.rs chooses the kind).
    RawEvent,
}

/// The host: `(popup, op, a, b, c) -> result`.
pub type EeWonLobbyPopupHostFn =
    Option<fn(popup: *mut c_void, op: EeWonLobbyPopupOp, a: isize, b: isize, c: isize) -> isize>;

use EeWonLobbyPopupKind as Kind;
use EeWonLobbyPopupOp as Op;
use EeWonLobbyPopupString as S;

/// One options popup's Rust half.
pub struct EeWonLobbyPopup {
    popup: usize,
    host: EeWonLobbyPopupHostFn,
    /// the model's ops answered by its Rust objects (modelobj.rs; the game's), not the host
    model: SyncCell<bool>,
    kind: Kind,
    /// `mPopupMenu`.
    menu: SyncCell<isize>,
    /// `mClient`, `mGame` or `mFriend`.
    subject: SyncCell<isize>,
    /// `mRoomSpecFlags` (Client and Friend; the constructor left it unset: 0 here).
    room_flags: SyncCell<i32>,
}

/// Typed shared reference to an options popup object.
#[derive(Clone)]
pub struct LobbyPopupRef(Arc<EeWonLobbyPopup>);

impl Deref for LobbyPopupRef {
    type Target = EeWonLobbyPopup;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl LobbyPopupRef {
    /// Creates a new options popup object.
    #[cfg(test)]
    pub fn new(popup: *mut c_void, kind: Kind, host: EeWonLobbyPopupHostFn) -> Self {
        Self(Arc::new(EeWonLobbyPopup::new(popup, kind, host)))
    }

    /// Creates a new options popup object with the model's ops answered by its Rust objects.
    pub fn new_model(popup: *mut c_void, kind: Kind, host: EeWonLobbyPopupHostFn) -> Self {
        let p = EeWonLobbyPopup::new(popup, kind, host);
        p.model.set(true);
        Self(Arc::new(p))
    }

    /// Releases the members (reverse member order).
    #[cfg(test)]
    pub fn free(&self) {
        self.0.release_all();
    }
}

impl EeWonLobbyPopup {
    pub fn new(popup: *mut c_void, kind: Kind, host: EeWonLobbyPopupHostFn) -> Self {
        Self {
            popup: popup as usize,
            host,
            model: SyncCell::new(false),
            kind,
            menu: SyncCell::new(0),
            subject: SyncCell::new(0),
            room_flags: SyncCell::new(0),
        }
    }

    fn op(&self, op: Op, a: isize, b: isize, c: isize) -> isize {
        let (mut op, mut b) = (op, b);
        if self.model.get() {
            match op {
                // the references (ee_won_net rc.rs, R6 WON lobby and network round 44)
                Op::AddRef | Op::Release => return crate::hostops::rc(op == Op::AddRef, a).unwrap_or(0),
                Op::Config => return crate::lobbyconf::ee_won_lobbyconf_current() as isize,
                Op::ConfigNoPingInProgress => {
                    return crate::lobbyconf::num_of(a, crate::lobbyconf::EeWonLobbyConfNum::NoPingInProgress)
                }
                _ => {}
            }
            if let Some(r) = crate::modelobj::popup_op(op, a, b) {
                return r;
            }
            if let Some(r) = crate::widgets::popup_op(self.popup as isize, op, a, b) {
                return r;
            }
            if let Some(r) = crate::ctlgame::popup_op(self.popup as isize, op, a, b, c) {
                return r;
            }
            if let Some(r) = crate::lobbytext::popup_op(op, a) {
                return r;
            }
            if let (Some(res), Some(r)) = (game_string_op(op), string_row(b)) {
                (op, b) = (res, r as isize);
            }
        }
        match self.host {
            Some(f) => f(self.popup as *mut c_void, op, a, b, c),
            None => 0,
        }
    }

    fn ask(&self, op: Op, a: isize) -> bool {
        self.op(op, a, 0, 0) != 0
    }

    /// A `SmartPtr` member's assignment: nothing for the same pointer, else the old one released, the new one held.
    fn assign(&self, member: &SyncCell<isize>, new: isize) {
        let old = member.get();
        if old == new {
            return;
        }
        if old != 0 {
            self.op(Op::Release, old, 0, 0);
        }
        member.set(new);
        if new != 0 {
            self.op(Op::AddRef, new, 0, 0);
        }
    }

    fn release(&self, p: isize) {
        if p != 0 {
            self.op(Op::Release, p, 0, 0);
        }
    }

    fn add(&self, s: S, action: i32) {
        self.op(Op::MenuAddItem, self.menu.get(), s as isize, action as isize);
    }

    fn separator(&self) {
        self.op(Op::MenuAddSeparator, self.menu.get(), 0, 0);
    }

    fn size_to_menu(&self) {
        let w = self.op(Op::Width, self.menu.get(), 0, 0);
        let h = self.op(Op::Height, self.menu.get(), 0, 0);
        self.op(Op::SetSize, w, h, 0);
    }

    fn construct(&self) {
        let menu = self.op(Op::MenuNew, 0, 0, 0);
        self.assign(&self.menu, menu);
        self.op(Op::AddChild, self.menu.get(), 0, 0);
    }

    fn client_init(&self, client: isize, me: isize, spec: i32) {
        if client == 0 || me == 0 {
            return;
        }
        self.assign(&self.subject, client);
        self.room_flags.set(spec);
        let menu = self.menu.get();
        self.op(Op::MenuClear, menu, 0, 0);
        let lan = spec & 2 != 0;
        let game = spec & 4 != 0;
        let moderator = self.ask(Op::ClientIsModerator, me);
        let captain = self.op(Op::ClientIsCaptain, me, lan as isize, 0) != 0;
        let my_id = self.op(Op::ClientId, me, 0, 0);
        let is_self = my_id == self.op(Op::ClientId, client, 0, 0);
        let old_font = self.op(Op::MenuFont, menu, 0, 0);
        let bold = self.op(Op::PopupFontMod, old_font, 0, 0);
        self.op(Op::MenuSetFont, menu, bold, 0);
        self.op(Op::MenuTitleClient, menu, client, 0);
        if moderator {
            let id = self.op(Op::ClientWonUserId, client, 0, 0);
            self.op(Op::MenuTitleNumber, menu, id, 0);
        }
        self.op(Op::MenuAssignFont, menu, old_font, 0);
        self.add(S::Whisper, 16);
        if !is_self && self.op(Op::ClientIsCaptain, me, 1, 0) != 0 && {
            let theirs = self.op(Op::ClientGameGroupId, client, 0, 0);
            theirs != self.op(Op::ClientGameGroupId, me, 0, 0)
        } {
            if !self.ask(Op::ClientIsInvited, self.subject.get()) {
                self.add(S::Invite, 6);
            } else {
                self.add(S::Uninvite, 13);
            }
        }
        if game {
            if !is_self {
                self.add(S::Locate, 17);
            }
            if !self.ask(Op::ClientIsFriend, client) {
                self.add(S::AddToFriends, 1);
            } else {
                self.add(S::RemoveFromFriends, 9);
            }
            self.separator();
        }
        if is_self && game {
            if self.ask(Op::ClientIsAway, client) {
                self.add(S::ClearAfk, 4);
            } else {
                self.add(S::SetAfk, 10);
            }
        } else {
            if !self.ask(Op::ClientIsIgnored, client) {
                self.add(S::Ignore, 5);
            } else {
                self.add(S::Unignore, 12);
            }
            if game {
                if !self.ask(Op::ClientIsBlocked, client) {
                    self.add(S::Block, 3);
                } else {
                    self.add(S::Unblock, 11);
                }
            }
        }
        if game {
            if moderator || captain {
                self.separator();
                if moderator {
                    self.add(S::Warn, 15);
                }
                if self.op(Op::ClientIsMuted, client, lan as isize, 0) != 0 {
                    self.add(S::UnMute, 14);
                } else {
                    self.add(S::Mute, 8);
                }
                if !is_self {
                    self.add(S::Kick, 7);
                    self.add(S::Ban, 2);
                }
            }
        } else if captain && !is_self {
            self.separator();
            self.add(S::Kick, 7);
        }
        self.size_to_menu();
        // the locals' SmartPtrs, in reverse order
        self.release(bold);
        self.release(old_font);
    }

    fn game_init(&self, game: isize) {
        let menu = self.menu.get();
        self.op(Op::MenuClear, menu, 0, 0);
        self.assign(&self.subject, game);
        let old_font = self.op(Op::MenuFont, menu, 0, 0);
        let bold = self.op(Op::MenuFontMod, menu, old_font, 0);
        self.op(Op::MenuSetFont, menu, bold, 0);
        self.op(Op::MenuTitleGame, menu, game, 0);
        self.op(Op::MenuSetFont, menu, old_font, 0);
        self.separator();
        if self.ask(Op::GameCanJoin, game) {
            self.add(S::GameJoin, 1);
        }
        let mut allow_ping = true;
        if self.ask(Op::GameInProgress, game) {
            let config = self.op(Op::Config, 0, 0, 0);
            if config != 0 {
                allow_ping = !self.ask(Op::ConfigNoPingInProgress, config);
            }
        }
        if allow_ping {
            if self.op(Op::GameType, game, 0, 0) != 1 {
                self.add(S::GamePing, 2);
            }
            self.add(S::GameQueryDetails, 3);
        }
        if self.ask(Op::GameShowDetails, game) {
            self.add(S::GameHideDetails, 5);
        } else {
            self.add(S::GameShowDetails, 4);
        }
        if self.op(Op::GameType, game, 0, 0) == 3 {
            self.separator();
            self.add(S::GameRemove, 6);
        }
        self.size_to_menu();
        self.release(bold);
        self.release(old_font);
    }

    fn friend_init(&self, friend: isize, spec: i32) {
        if friend == 0 {
            return;
        }
        self.assign(&self.subject, friend);
        self.room_flags.set(spec);
        let menu = self.menu.get();
        self.op(Op::MenuClear, menu, 0, 0);
        let old_font = self.op(Op::MenuFont, menu, 0, 0);
        let bold = self.op(Op::PopupFontMod, old_font, 0, 0);
        self.op(Op::MenuSetFont, menu, bold, 0);
        self.op(Op::MenuTitleFriend, menu, friend, 0);
        self.op(Op::MenuSetFont, menu, old_font, 0);
        self.separator();
        self.add(S::Locate, 1);
        self.add(S::FriendRefreshList, 2);
        self.separator();
        self.add(S::FriendRemove, 3);
        self.size_to_menu();
        self.release(bold);
        self.release(old_font);
    }

    /// HandleComponentEvent: a left click on an entry sends its action for the subject and closes the popup.
    fn event(&self, event: isize, kind: u32) {
        if kind != EeWonLobbyPopupEvent::ItemUpClicked as u32 {
            self.op(Op::BaseEvent, event, 0, 0);
            return;
        }
        let item = self.op(Op::EventItem, event, 0, 0);
        if item == 0 || self.op(Op::EventButton, event, 0, 0) != 0 {
            return;
        }
        let action = self.op(Op::ItemMenuId, item, 0, 0);
        if action != 0 {
            let subject = self.subject.get();
            let flags = self.room_flags.get() as isize;
            match self.kind {
                Kind::Client => self.op(Op::DeliverClient, action, subject, flags),
                Kind::Game => self.op(Op::DeliverGame, action, subject, 0),
                Kind::Friend => self.op(Op::DeliverFriend, action, subject, flags),
            };
        }
        self.op(Op::ClosePopup, 0, 0, 0);
    }

    /// One inward call.
    pub fn call(&self, call: EeWonLobbyPopupCall, a: isize, b: isize, c: isize) -> isize {
        use EeWonLobbyPopupCall as C;
        match call {
            C::Construct => self.construct(),
            C::Init => match self.kind {
                Kind::Client => self.client_init(a, b, c as i32),
                Kind::Game => self.game_init(a),
                Kind::Friend => self.friend_init(a, b as i32),
            },
            C::Event => self.event(a, b as u32),
            C::RawEvent => self.event(a, crate::evmap::popup_event_of(b as i32) as u32),
            C::Field => {
                return match a {
                    0 => self.menu.get(),
                    1 => self.subject.get(),
                    2 => self.room_flags.get() as isize,
                    _ => 0,
                }
            }
        }
        0
    }

    /// The destructor: the `SmartPtr` members in reverse order (GameOptionsPopup's menu was its second member).
    fn release_all(&self) {
        let (first, second) = match self.kind {
            Kind::Game => (&self.subject, &self.menu),
            Kind::Client | Kind::Friend => (&self.menu, &self.subject),
        };
        self.release(second.replace(0));
        self.release(first.replace(0));
    }
}

/// The options popup's layer on its Rust-made Container.
fn popup_layer(
    _me: isize,
    popup: &EeWonLobbyPopup,
    k: ee_won_gui::compobj::EeWonCompCall,
    [a, _b, _c]: [isize; 3],
    done: &mut bool,
) -> isize {
    if k != ee_won_gui::compobj::EeWonCompCall::HandleEvent {
        *done = false;
        return 0;
    }
    // SAFETY: a live ComponentEvent: its record at `mEv`
    let r = unsafe {
        *((a as usize + ee_won_gui::compobj::EE_WON_COMP_EVENT_AT) as *const ee_won_gui::compobj::EeWonCompEventRec)
    };
    popup.call(EeWonLobbyPopupCall::RawEvent, a, r.kind as isize, 0);
    0
}

/// The popup's free at its component's end: its layer popped, then its Rust object.
fn popup_sub_free(c: isize, popup: Arc<EeWonLobbyPopup>) {
    ee_won_gui::compkind::pop_arc::<EeWonLobbyPopup>(c);
    popup.release_all();
}

/// `new LobbyRustPopup(kind)`: a Rust-made Container with the kind's Rust object over `host`.
pub(crate) fn ee_won_lobbypopup_make(kind: EeWonLobbyPopupKind, host: EeWonLobbyPopupHostFn) -> *mut c_void {
    let c = ee_won_gui::compmade::ee_won_comp_made_new(ee_won_gui::compmade::EeWonMadeClass::Container, 0);
    let p = LobbyPopupRef::new_model(c, kind, host);
    ee_won_gui::compmade::set_sub_arc(c as isize, Arc::clone(&p.0), popup_sub_free);
    ee_won_gui::compkind::push_arc(c as isize, &p.0, popup_layer);
    p.call(EeWonLobbyPopupCall::Construct, 0, 0, 0);
    c
}

/// The options popup's Rust object of the component `c`, `None` for any other component.
pub(crate) fn ee_won_lobbypopup_of(c: *const c_void) -> Option<LobbyPopupRef> {
    ee_won_gui::compmade::sub_of_arc::<EeWonLobbyPopup>(c as isize).map(LobbyPopupRef)
}

#[cfg(test)]
#[path = "lobbypopup_tests.rs"]
mod tests;
