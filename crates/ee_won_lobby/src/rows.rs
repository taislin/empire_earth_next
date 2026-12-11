//! The lobby's list rows as Rust rows (R6 WONLobby round 16): RoomListItem (the room tree's servers and rooms),
//! FriendsListItem (the friends list), UserListItem (a room's users), GameUserListItem (the game room's players) and
//! ServerDetailsItem with the EE game's EELobbyServerDetailsItem (the game lists' rows, whose virtuals were already
//! forwards to their control, srvlistctl.rs).
//! Each was a C++ `ListItem` or `TextListItem` subclass with a few members and its own Paint, CalcDimensions and
//! Compare; each is now ee_won_gui's generic shell (`RustRow` or `RustTextRow`, rowobj.rs) over a state here, made by
//! the controls' row ops (`RoomItemServer`, `FriendRowNew`, `ItemNew`, ...), which this module answers in the game
//! (`ctl_op`, reached from lobbyctl.rs after the model's answers).
//!
//! What stays C++: the shells, the `TextListItem` base (its text, colour, font and image, which the room, friend and
//! user rows keep there: the controls' generic text-row ops write them, and the lists read them) and every call on a
//! graphics context, a list, a font, an image or a text: one op each of the controls' host (`EeWonLobbyCtlOp`,
//! given with `ee_won_lobby_rows_host_register`: LobbyCtrlHost.cpp's, called with no control), the original's
//! statement with no decision. The model's reads and the addresses are modelobj.rs's and ipobj.rs's in the game; a driver's world
//! (`ee_won_lobby_rows_host_world`) answers them as host ops too.
//!
//! The states are `Cell`s: a host op may re-enter the row (a paint never does, but nothing is borrowed across one).

use std::cell::Cell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};

use ee_won_gui::rowobj::{self, EeWonRowCall, EeWonRowTable};

use crate::lobbyctl::{
    EeWonLobbyCtlClientTest as Test, EeWonLobbyCtlImage as Icon, EeWonLobbyCtlItemField as F, EeWonLobbyCtlOp as LOp,
};
use crate::modelobj::{EeWonModelCall as MC, EeWonModelField as MF};
use crate::resource::EeWonLobbyRes as R;

#[cfg(test)]
use crate::lobbyctl::EeWonLobbyCtlHostFn;
use LOp as Op;

#[cfg(test)]
thread_local! {
    static WORLD_HOST: Cell<EeWonLobbyCtlHostFn> = const { Cell::new(None) };
}

/// A test world on this thread (`None` removes it): every op, the model's and the addresses' too, goes to it.
#[cfg(test)]
pub(crate) fn ee_won_lobby_rows_host_world(host: EeWonLobbyCtlHostFn) {
    WORLD_HOST.with(|h| h.set(host));
}

fn world() -> bool {
    #[cfg(test)]
    {
        WORLD_HOST.with(|h| h.get()).is_some()
    }
    #[cfg(not(test))]
    {
        false
    }
}

/// A row op (the rows' host: the game's controls' host, or a driver's world).
pub(crate) fn ctl(op: Op, a: isize, b: isize, c: isize) -> isize {
    h(op, a, b, c)
}

/// The rows' shells, Rust-made in the game (R6 WON round 52: the C++ RustRow and RustTextRow went): `RowShellNew`.
fn shell_op(op: Op, _a: isize, b: isize) -> Option<isize> {
    match op {
        Op::RowShellNew => Some(ee_won_gui::compmade::new_row_item(b != 0)),
        _ => None,
    }
}

fn h(op: Op, a: isize, b: isize, c: isize) -> isize {
    #[cfg(test)]
    if let Some(f) = WORLD_HOST.with(|h| h.get()) {
        return f(std::ptr::null_mut(), op, a, b, c);
    }
    if let Some(r) = shell_op(op, a, b) {
        return r;
    }
    // the game's: the widget ops are the widgets' Rust objects (no control: a row's ops name their list)
    if let Some(r) = text_row_op(op, a, b, c) {
        return r;
    }
    if let Some(r) = crate::widgets::ctl_op(0, op, a, b, c) {
        return r;
    }
    if let Some(r) = crate::ctlgame::ctl_op(0, op, a, b, c) {
        return r;
    }
    if let Some(r) = crate::lobbytext::ctl_op(op, a, b, c) {
        return r;
    }
    if let Some(r) = crate::hostops::game_ctl_op(op, a, b, c, &h) {
        return r;
    }
    0
}

/// A text row's TextListItem virtuals in the game (`aText->TextListItem::Paint` ..: ee_won_gui itemobj.rs, R6 WON
/// GUI round 43).
fn text_row_op(op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    use ee_won_gui::itemobj;
    match op {
        Op::RowTextPaint => itemobj::text_paint(a, b, c),
        Op::RowTextCalc => itemobj::text_calc(a, b),
        Op::RowTextCompare => return Some(itemobj::text_compare(a, b) as isize),
        _ => return None,
    }
    Some(0)
}

fn pt(x: i32, y: i32) -> isize {
    crate::lobbyctl::pack(x, y)
}

fn mget(obj: isize, f: MF) -> isize {
    if world() {
        return h(Op::MGet, obj, f as isize, 0);
    }
    crate::modelobj::ctl_op(LOp::MGet, obj, f as isize, 0).unwrap_or(0)
}

/// The model text member `t` of `obj` as a text argument (a driver's world: its `MGet`, borrowed).
fn mtext(obj: isize, t: crate::modelobj::ModelText) -> crate::lobbytext::TextArg {
    if world() {
        return crate::lobbytext::TextArg::Borrowed(h(Op::MGet, obj, t.field() as isize, 0));
    }
    crate::lobbytext::TextArg::model(obj, t)
}

fn mcall(obj: isize, c: MC, a: isize) -> isize {
    if world() {
        return h(Op::MCall, obj, c as isize, a);
    }
    crate::modelobj::ctl_op(LOp::MCall, obj, c as isize, a).unwrap_or(0)
}

fn addr_clone(a: isize) -> isize {
    if world() {
        return h(Op::AddrClone, a, 0, 0);
    }
    crate::modelobj::ctl_op(LOp::AddrClone, a, 0, 0).unwrap_or(0)
}

fn addr_free(a: isize) {
    if world() {
        h(Op::AddrFree, a, 0, 0);
    } else {
        crate::modelobj::ctl_op(LOp::AddrFree, a, 0, 0);
    }
}

fn get(item: isize, f: F) -> isize {
    h(Op::ItemGet, item, f as isize, 0)
}

fn set(item: isize, f: F, v: isize) {
    h(Op::ItemSet, item, f as isize, v);
}

/// A `SmartPtr` member assigned: the old object released, the new one referenced (when they differ).
fn assign(slot: &Cell<isize>, p: isize) {
    let old = slot.get();
    if old != p {
        if old != 0 {
            h(Op::Release, old, 0, 0);
        }
        if p != 0 {
            h(Op::AddRef, p, 0, 0);
        }
        slot.set(p);
    }
}

/// A `SmartPtr` member's end.
fn drop_ref(slot: &Cell<isize>) {
    let p = slot.replace(0);
    if p != 0 {
        h(Op::Release, p, 0, 0);
    }
}

/// `(a - b) / 2` in `int`s.
fn half(a: isize, b: isize) -> i32 {
    (a as i32).wrapping_sub(b as i32) / 2
}

// ---- the kinds

/// RoomListItem's own members (the text, colour, font and image are its `TextListItem` base's).
struct Room {
    loading: bool,
    /// `mAddress` (an `EeWonIpAddr` copy, owned)
    address: Cell<isize>,
    /// `mGroupId` (0xffff on a server row)
    group_id: Cell<u32>,
}

/// FriendsListItem's members.
struct Friend {
    friend: Cell<isize>,
    separator: Cell<bool>,
    sort_group: Cell<i8>,
}

/// UserListItem's members.
struct User {
    client: Cell<isize>,
    sort_key: Cell<i8>,
    show_separator: Cell<bool>,
}

/// GameUserListItem's members.
struct GameUser {
    client: Cell<isize>,
    image: Cell<isize>,
    font: Cell<isize>,
}

macro_rules! table {
    ($name:ident, $ty:ty, $call:ident) => {
        static $name: EeWonRowTable = EeWonRowTable {
            call: |s, c, item, list, a, b, cc| {
                // SAFETY: the state this table was made with
                let s = unsafe { &*(s as *const $ty) };
                $call(s, c, item as isize, list as isize, a, b, cc)
            },
            free: |s| {
                // SAFETY: the state this table was made with, freed once
                let s = unsafe { Box::from_raw(s as *mut $ty) };
                s.end();
            },
        };
    };
}

table!(ROOM, Room, room_call);
table!(FRIEND, Friend, friend_call);
table!(USER, User, user_call);
table!(GAME_USER, GameUser, game_user_call);
table!(SERVER, Server, server_call);

/// A row of a kind over its state, its shell made (a text row or not) and bound.
fn make<T>(table: &'static EeWonRowTable, state: T, text: bool) -> (isize, *const T) {
    let s = Box::into_raw(Box::new(state));
    let row = rowobj::new(table, s as *mut c_void);
    let item = h(Op::RowShellNew, row.id() as isize, text as isize, 0);
    rowobj::bind(row, item as *mut c_void);
    (item, s)
}

fn state_of<T>(item: isize, table: &'static EeWonRowTable) -> Option<&'static T> {
    // SAFETY: a row of this table holds a `T` until its shell's destructor frees it
    rowobj::of(item as *mut c_void, table).map(|s| unsafe { &*(s as *const T) })
}

/// The friend, user and game list rows' own fields (`EeWonLobbyCtlItemField`).
fn row_field(f: isize) -> Option<F> {
    [F::FriendSeparator, F::FriendSortGroup, F::UserSortKey, F::UserShowSeparator, F::IconId, F::SummaryHeight]
        .into_iter()
        .find(|x| *x as isize == f)
}

/// The other row's state in a Compare (its `EeWonRow*`).
fn other_of<T>(row: isize, table: &'static EeWonRowTable) -> Option<&'static T> {
    // SAFETY: the shell passes its own row id
    rowobj::state(row as usize, table).map(|s| unsafe { &*(s as *const T) })
}

// ---- RoomListItem

impl Room {
    fn end(&self) {
        let a = self.address.replace(0);
        if a != 0 {
            addr_free(a);
        }
    }
}

/// `new RoomListItem(server, loading)`.
fn room_server(server: isize, loading: bool) -> isize {
    let (item, s) = make(&ROOM, Room { loading, address: Cell::new(0), group_id: Cell::new(0xffff) }, true);
    // SAFETY: the new row's state
    let s = unsafe { &*s };
    s.address.set(addr_clone(mget(server, MF::ServerAddress)));
    room_update(item, s, server, 0);
    item
}

/// `new RoomListItem(group, server)`.
fn room_group(group: isize, server: isize) -> isize {
    let (item, s) = make(&ROOM, Room { loading: false, address: Cell::new(0), group_id: Cell::new(0) }, true);
    // SAFETY: the new row's state
    let s = unsafe { &*s };
    s.address.set(addr_clone(mget(server, MF::ServerAddress)));
    s.group_id.set(mget(group, MF::GroupId) as u16 as u32);
    room_update(item, s, server, group);
    item
}

/// `UpdateText(server, group)`: 'querying server', or the room or server name with its player count; the lock icon.
fn room_update(item: isize, s: &Room, server: isize, group: isize) {
    if s.loading {
        h(Op::ItemSetTextRes, item, R::RoomCtrl_QueryingServer_String as isize, 0);
    } else if group != 0 {
        let count = mget(group, MF::GroupNumClients) as u32;
        let name = mtext(group, crate::modelobj::ModelText::GroupName);
        let shown = mget(group, MF::GroupNumClients) as u32 as i32 > 0;
        h(Op::ItemSetTextCount, item, name.data(), crate::lobbyctl::pack(count as i32, shown as i32));
    } else if server != 0 {
        let count = mcall(server, MC::ServerNumClientsNow, 0) as i32;
        let name = mtext(server, crate::modelobj::ModelText::ServerName);
        let shown = mcall(server, MC::ServerNumClientsNow, 0) as i32 != 0;
        h(Op::ItemSetTextCount, item, name.data(), crate::lobbyctl::pack(count, shown as i32));
    } else {
        h(Op::ItemTextErase, item, 0, 0);
    }
    if group != 0 && mcall(group, MC::GroupKind, 0) & 1 != 0 {
        h(Op::ItemSetImageRes, item, R::RoomCtrl_Password_Image as isize, 0);
    } else {
        h(Op::ItemSetImageRes, item, -1, 0);
    }
}

fn room_call(s: &Room, c: EeWonRowCall, item: isize, list: isize, a: isize, b: isize, _: isize) -> isize {
    match c {
        // Orders room tree entries by their text, ignoring case
        EeWonRowCall::Compare => h(Op::ItemTextCompare, item, b, 0) as i32 as isize,
        // Measures the entry: server entries use a bold font, and the lock icon adds width and height
        EeWonRowCall::CalcDimensions => {
            if h(Op::ItemFont, item, 0, 0) == 0 {
                if s.group_id.get() == 0xffff && !s.loading {
                    let f = h(Op::FontMod, list, h(Op::ListFont, list, 0, 0), 1);
                    h(Op::ItemSetFont, item, f, 0);
                } else {
                    h(Op::ItemSetFont, item, h(Op::ListFont, list, 0, 0), 0);
                }
            }
            if (get(item, F::Color) as i32) < 0 {
                set(item, F::Color, h(Op::ListTextColor, list, 0, 0) as i32 as isize);
            }
            let font = h(Op::ItemFont, item, 0, 0);
            set(item, F::Width, (h(Op::ItemTextWidth, item, font, 0) as i32).wrapping_add(2) as isize);
            set(item, F::Height, h(Op::FontHeight, font, 0, 0) as i32 as isize);
            let image = h(Op::ItemImage, item, 0, 0);
            if image != 0 {
                let w = (get(item, F::Width) as i32).wrapping_add(h(Op::ImageWidth, image, 0, 0) as i32 + 2);
                set(item, F::Width, w as isize);
                let ih = h(Op::ImageHeight, image, 0, 0) as i32;
                if ih > get(item, F::Height) as i32 {
                    set(item, F::Height, ih as isize);
                }
            }
            0
        }
        // Draws the entry with its selection highlight, lock icon and text
        EeWonRowCall::Paint => {
            let g = a;
            let mut color = get(item, F::Color) as i32;
            let height = get(item, F::Height);
            if get(item, F::Selected) != 0 {
                h(Op::GfxSetColor, g, h(Op::GfxSelBack, g, list, 0), 0);
                let mut width = h(Op::ListPaintWidth, list, 0, 0) as i32;
                if h(Op::ListFlagSet, list, 0x10, 0) == 0 {
                    width = get(item, F::Width) as i32;
                }
                h(Op::GfxFillRect, g, pt(0, 0), pt(width, height as i32));
                color = h(Op::GfxSelFore, g, list, get(item, F::Color) as i32 as isize) as i32;
            }
            let mut x = 2;
            let image = h(Op::ItemImage, item, 0, 0);
            if image != 0 {
                let ih = h(Op::ImageHeight, image, 0, 0);
                h(Op::GfxDrawImage, g, image, pt(x, half(height, ih)));
                x = (h(Op::ImageWidth, image, 0, 0) as i32) + 4;
            }
            h(Op::GfxSetColor, g, color as isize, 0);
            let font = h(Op::ItemFont, item, 0, 0);
            h(Op::GfxSetFont, g, font, 0);
            let fh = h(Op::FontHeight, font, 0, 0);
            h(Op::ItemTextDraw, item, g, pt(x, half(height, fh)));
            0
        }
        // the shells keep ListItem's CanSelect and MouseDown
        EeWonRowCall::CanSelect | EeWonRowCall::MouseDown => 0,
    }
}

// ---- FriendsListItem and UserListItem

impl Friend {
    fn end(&self) {
        drop_ref(&self.friend);
    }
}

impl User {
    fn end(&self) {
        drop_ref(&self.client);
    }
}

/// A separator's size (8 pixels high when shown, else 1).
fn separator_size(item: isize, shown: bool) {
    set(item, F::Width, 1);
    set(item, F::Height, if shown { 8 } else { 1 });
}

/// A shown separator: a line across the list.
fn separator_paint(item: isize, g: isize, list: isize) {
    let mut width = (h(Op::ListTotalWidth, list, 0, 0) as i32).wrapping_add(10);
    let pw = h(Op::ListPaintWidth, list, 0, 0) as i32;
    if pw > width {
        width = pw;
    }
    let y = (get(item, F::Height) as i32) >> 2;
    h(Op::GfxSetSysColor, g, 14, 0); // StandardColor_Text
    h(Op::GfxDrawLine, g, pt(0, y), pt(width, y));
}

fn friend_call(s: &Friend, c: EeWonRowCall, item: isize, list: isize, a: isize, b: isize, _: isize) -> isize {
    match c {
        // Sizes a separator (8 pixels high when shown, else 1) or a friend's text entry
        EeWonRowCall::CalcDimensions => {
            if s.friend.get() == 0 {
                separator_size(item, s.separator.get());
            } else {
                h(Op::RowTextCalc, item, list, 0);
            }
            0
        }
        // Orders entries by sort group, highest first (online friends, separator, others), then by text
        EeWonRowCall::Compare => {
            let other = other_of::<Friend>(a, &FRIEND).map_or(0, |o| o.sort_group.get() as i32);
            let r = other - s.sort_group.get() as i32;
            if r != 0 {
                return r as isize;
            }
            h(Op::RowTextCompare, item, b, list) as i32 as isize
        }
        // Draws a shown separator as a line across the list, or a friend's text entry
        EeWonRowCall::Paint => {
            if s.friend.get() == 0 {
                if s.separator.get() {
                    separator_paint(item, a, list);
                }
            } else {
                h(Op::RowTextPaint, item, a, list);
            }
            0
        }
        EeWonRowCall::CanSelect | EeWonRowCall::MouseDown => 0,
    }
}

fn user_call(s: &User, c: EeWonRowCall, item: isize, list: isize, a: isize, b: isize, _: isize) -> isize {
    match c {
        // Orders entries by sort key, highest first (admins, moderators, separator, friends, separator, others), then
        // text
        EeWonRowCall::Compare => {
            let other = other_of::<User>(a, &USER).map_or(0, |o| o.sort_key.get() as i32);
            let r = other - s.sort_key.get() as i32;
            if r != 0 {
                return r as isize;
            }
            h(Op::RowTextCompare, item, b, list) as i32 as isize
        }
        // Sizes a separator (8 pixels high when shown, else 1) or a client's text entry
        EeWonRowCall::CalcDimensions => {
            if s.client.get() == 0 {
                separator_size(item, s.show_separator.get());
            } else {
                h(Op::RowTextCalc, item, list, 0);
            }
            0
        }
        // Draws a shown separator as a line across the list, or a client's text entry
        EeWonRowCall::Paint => {
            if s.client.get() == 0 {
                if s.show_separator.get() {
                    separator_paint(item, a, list);
                }
            } else {
                h(Op::RowTextPaint, item, a, list);
            }
            0
        }
        EeWonRowCall::CanSelect | EeWonRowCall::MouseDown => 0,
    }
}

// ---- GameUserListItem

impl GameUser {
    fn end(&self) {
        // the members in reverse order: the font, the image, the client
        drop_ref(&self.font);
        drop_ref(&self.image);
        drop_ref(&self.client);
    }
}

/// `new GameUserListItem(client)` with a reference added (the original's local `SmartPtr`).
fn game_user_new(client: isize) -> isize {
    let (item, s) = make(&GAME_USER, GameUser { client: Cell::new(0), image: Cell::new(0), font: Cell::new(0) }, false);
    // SAFETY: the new row's state
    assign(unsafe { &(*s).client }, client);
    h(Op::AddRef, item, 0, 0);
    item
}

/// The client test numbered `t`.
fn test_of(t: isize) -> Option<Test> {
    [
        Test::IsIgnored,
        Test::IsBlocked,
        Test::IsMuted,
        Test::IsAway,
        Test::IsAdmin,
        Test::IsModerator,
        Test::IsCaptain,
        Test::HasPlayer,
    ]
    .into_iter()
    .find(|x| *x as isize == t)
}

/// LobbyCtrlHost.cpp's `ClientIs`.
fn client_is(client: isize, test: isize) -> bool {
    let call = |c: MC, a: isize| mcall(client, c, a) != 0;
    let Some(t) = test_of(test) else {
        return false;
    };
    match t {
        Test::IsIgnored => mget(client, MF::ClientIgnored) != 0,
        Test::IsBlocked => mget(client, MF::ClientBlocked) != 0,
        Test::IsMuted => call(MC::ClientMuted, 1),
        Test::IsAway => call(MC::ClientAway, 0),
        Test::IsAdmin => call(MC::ClientAdmin, 0),
        Test::IsModerator => call(MC::ClientModerator, 0),
        Test::IsCaptain => call(MC::ClientIsCaptain, 1),
        Test::HasPlayer => call(MC::ClientHasPlayer, 0),
    }
}

/// The player list's icon images (LobbyCtrlHost.cpp's `CtlImage`).
pub(crate) fn icon_res(icon: isize) -> R {
    match icon {
        i if i == Icon::Ignored as isize => R::UserListCtrl_Ignored_Image,
        i if i == Icon::Blocked as isize => R::UserListCtrl_Blocked_Image,
        i if i == Icon::Muted as isize => R::UserListCtrl_Muted_Image,
        i if i == Icon::Away as isize => R::UserListCtrl_Away_Image,
        i if i == Icon::Admin as isize => R::UserListCtrl_Admin_Image,
        i if i == Icon::Moderator as isize => R::UserListCtrl_Moderator_Image,
        i if i == Icon::Captain as isize => R::UserListCtrl_Captain_Image,
        i if i == Icon::Firewall as isize => R::LobbyGlobal_Firewall_Image,
        i if i == Icon::Searching as isize => R::LobbyGlobal_Searching_Image,
        // Icon::Normal and any other value
        _ => R::UserListCtrl_Normal_Image,
    }
}

fn game_user_call(s: &GameUser, c: EeWonRowCall, item: isize, list: isize, a: isize, _: isize, _: isize) -> isize {
    match c {
        // Sizes the entry to the list font's height, or the icon's if taller
        EeWonRowCall::CalcDimensions => {
            assign(&s.font, h(Op::ListFont, list, 0, 0));
            set(item, F::Height, h(Op::FontHeight, s.font.get(), 0, 0) as i32 as isize);
            let image = s.image.get();
            if image != 0 {
                let ih = h(Op::ImageHeight, image, 0, 0) as i32;
                if ih > get(item, F::Height) as i32 {
                    set(item, F::Height, ih as isize);
                }
            }
            0
        }
        // Orders the game captain first, then players by name ignoring case
        EeWonRowCall::Compare => {
            let other = other_of::<GameUser>(a, &GAME_USER).map_or(0, |o| o.client.get());
            let mine = (mcall(s.client.get(), MC::ClientIsCaptain, 1) != 0) as i32;
            let theirs = (mcall(other, MC::ClientIsCaptain, 1) != 0) as i32;
            if mine != theirs {
                return (theirs - mine) as isize;
            }
            let n1 = mtext(s.client.get(), crate::modelobj::ModelText::ClientName);
            let n2 = mtext(other, crate::modelobj::ModelText::ClientName);
            h(Op::TextCompareNoCase, n1.data(), n2.data(), 0) as i32 as isize
        }
        // Draws one column of the entry: selection background, status icon, ready mark, name or ping bars (the ready
        // mark is centred by the status icon's height, not its own, as in the original)
        EeWonRowCall::Paint => {
            let g = a;
            let column = h(Op::ListPaintColumn, list, 0, 0) as i32;
            let mut color = h(Op::GfxStandardColor, g, 14, 0); // StandardColor_Text
            let selected = get(item, F::Selected) != 0;
            if selected {
                color = h(Op::GfxSelFore, g, list, color as u32 as isize);
            }
            h(Op::GfxSetColor, g, color as u32 as isize, 0);
            h(Op::GfxSetFont, g, s.font.get(), 0);
            let height = get(item, F::Height);
            match column {
                -1 => {
                    if selected {
                        h(Op::GfxSetColor, g, h(Op::GfxSelBack, g, list, 0), 0);
                        let w = h(Op::ListPaintWidth, list, 0, 0) as i32;
                        h(Op::GfxFillRect, g, pt(0, 0), pt(w, height as i32));
                    }
                }
                0 => {
                    let image = s.image.get();
                    let ih = h(Op::ImageHeight, image, 0, 0);
                    h(Op::GfxDrawImage, g, image, pt(0, half(height, ih)));
                }
                1 => {
                    if mcall(s.client.get(), MC::ClientIsReady, 0) != 0 {
                        let ih = h(Op::ImageHeight, s.image.get(), 0, 0);
                        h(Op::GfxDrawResImage, g, R::GameUserListCtrl_Ready_Image as isize, pt(0, half(height, ih)));
                    }
                }
                2 => {
                    h(Op::GfxSetFont, g, s.font.get(), 0);
                    let name = mtext(s.client.get(), crate::modelobj::ModelText::ClientName);
                    let fh = h(Op::FontHeight, s.font.get(), 0, 0);
                    h(Op::GfxDrawText, g, name.data(), pt(0, half(height, fh)));
                }
                3 => {
                    let ping = mcall(s.client.get(), MC::ClientPing, 0) as u16;
                    h(Op::GfxDrawPing, g, ping as isize, (height as i32 - 2) as isize);
                }
                _ => {}
            }
            0
        }
        EeWonRowCall::CanSelect => (get(item, F::Selectable) != 0) as isize,
        EeWonRowCall::MouseDown => 0,
    }
}

// ---- ServerDetailsItem (the game list's rows: their virtuals are their control's, srvlistctl.rs, as the
// original's forwards were)

/// ServerDetailsItem's members.
struct Server {
    game: Cell<isize>,
    /// `mIPAddrStr` (a held `GUIStringData*`; 0 until it is set)
    addr_text: Cell<isize>,
    icon_id: Cell<i32>,
    summary_height: Cell<u8>,
}

impl Server {
    fn end(&self) {
        // the members in reverse order: the address text, the game
        drop_ref(&self.addr_text);
        drop_ref(&self.game);
    }
}

/// Whether the game list's rows are the EE game's (`EELobbyServerDetailsItem`, whose details eeglue.rs measures and
/// paints): set with the glue's factories.
static EE_DETAILS: AtomicBool = AtomicBool::new(false);

/// The game list's rows are the EE game's from now on (the glue's `SetFactories`).
pub(crate) fn ee_won_lobby_rows_ee_details() {
    EE_DETAILS.store(true, Ordering::Relaxed);
}

/// A row's virtual, forwarded to the list's control (the list's grandparent), as the original's forwards did.
fn server_call(_: &Server, c: EeWonRowCall, item: isize, list: isize, a: isize, b: isize, cc: isize) -> isize {
    use crate::srvlistctl::EeWonLobbyCtlRowCall as RC;
    let (call, args) = match c {
        EeWonRowCall::Paint => (RC::Paint, [a, list, 0]),
        EeWonRowCall::CalcDimensions => (RC::CalcDimensions, [list, 0, 0]),
        EeWonRowCall::Compare => (RC::Compare, [b, list, cc]),
        EeWonRowCall::CanSelect => (RC::CanSelect, [list, pt(a as i32, b as i32), 0]),
        EeWonRowCall::MouseDown => (RC::MouseDown, [list, pt(a as i32, b as i32), cc]),
    };
    let ctl = h(Op::ListOwnerCtl, list, 0, 0);
    let r = crate::lobbyctl::lookup(ctl)
        .map_or(0, |c| c.call(crate::lobbyctl::EeWonLobbyCtlCall::Row, call as isize, item, args.as_ptr() as isize));
    match c {
        EeWonRowCall::Compare => r as i32 as isize,
        EeWonRowCall::CanSelect => (r != 0) as isize,
        _ => 0,
    }
}

// ---- BadUserItem (R6 WON round 34: BadUserDialog's rows, LobbyDialogHost.cpp's C++ class as it was; Internet only)

/// BadUserItem's members: the six column texts (held `GUIStringData*`: name, WON id, expiry, moderator, moderator's
/// WON id, comment), the sort keys (only the WON id 1, expiry 2 and moderator id 4 are set; the original left the
/// others uninitialised and never read them), whether the row is the simple list's, the list's font (`mFont`), and
/// the dialog host that compares two texts (`GUIStringData::Compare`).
pub(crate) struct BadUser {
    pub(crate) strings: [Cell<isize>; 6],
    pub(crate) values: [Cell<u32>; 6],
    pub(crate) simple: bool,
    font: Cell<isize>,
    host: crate::lobbydlg::EeWonLobbyDlgHostFn,
}

impl BadUser {
    fn end(&self) {
        // the members in reverse order: the texts from the last, the font
        for s in self.strings.iter().rev() {
            drop_ref(s);
        }
        drop_ref(&self.font);
    }

    fn compare_texts(&self, a: isize, b: isize) -> i32 {
        match self.host {
            Some(f) => f(std::ptr::null_mut(), crate::lobbydlg::EeWonLobbyDlgOp::TextCompare, a, b, 0) as i32,
            None => 0,
        }
    }
}

table!(BAD_USER, BadUser, bad_user_call);

/// `new BadUserItem(record, simple)`'s row: its texts (held `GUIStringData*`) and keys set after by the caller
/// (dlgsplit.rs), as the constructor's body did.
pub(crate) fn bad_user_new(simple: bool, host: crate::lobbydlg::EeWonLobbyDlgHostFn) -> isize {
    let s = BadUser { strings: Default::default(), values: Default::default(), simple, font: Cell::new(0), host };
    make(&BAD_USER, s, false).0
}

/// A bad user row's state (`None` for another row).
pub(crate) fn bad_user_of(item: isize) -> Option<&'static BadUser> {
    state_of::<BadUser>(item, &BAD_USER)
}

fn bad_user_call(s: &BadUser, c: EeWonRowCall, item: isize, list: isize, a: isize, b: isize, _: isize) -> isize {
    match c {
        // Takes the list's font and makes the row one text line high
        EeWonRowCall::CalcDimensions => {
            assign(&s.font, h(Op::ListFont, list, 0, 0));
            set(item, F::Height, h(Op::FontHeight, s.font.get(), 0, 0) as i32 as isize);
            0
        }
        // Draws the selection background and the text of the column being painted (the name in the simple list)
        EeWonRowCall::Paint => {
            let g = a;
            let mut color = h(Op::ListTextColor, list, 0, 0) as u32;
            let selected = get(item, F::Selected) != 0;
            if selected {
                color = h(Op::GfxSelFore, g, list, color as isize) as u32;
            }
            let mut column = 0;
            if !s.simple {
                column = h(Op::ListPaintColumn, list, 0, 0) as i32;
            }
            if (s.simple || column == -1) && selected {
                h(Op::GfxSetColor, g, h(Op::GfxSelBack, g, list, 0) as u32 as isize, 0);
                let width = h(Op::ListPaintWidth, list, 0, 0) as i32;
                let height = h(Op::FontHeight, s.font.get(), 0, 0) as i32;
                h(Op::GfxFillRect, g, pt(0, 0), pt(width, height));
                if !s.simple {
                    return 0;
                }
            }
            if !(0..=5).contains(&column) {
                return 0;
            }
            h(Op::GfxSetColor, g, color as isize, 0);
            h(Op::GfxSetFont, g, s.font.get(), 0);
            h(Op::GfxDrawText, g, s.strings[column as usize].get(), pt(0, 0));
            0
        }
        // Orders two rows by the sort column: numerically for the ids and expiry, else by text
        EeWonRowCall::Compare => {
            let column = h(Op::ListSortColumn, list, 0, 0) as i32;
            if !(0..=5).contains(&column) {
                return (item < b) as isize;
            }
            let Some(o) = other_of::<BadUser>(a, &BAD_USER) else {
                return 0;
            };
            let i = column as usize;
            match column {
                1 | 2 | 4 => s.values[i].get().wrapping_sub(o.values[i].get()) as i32 as isize,
                _ => s.compare_texts(s.strings[i].get(), o.strings[i].get()) as isize,
            }
        }
        EeWonRowCall::CanSelect => (get(item, F::Selectable) != 0) as isize,
        EeWonRowCall::MouseDown => 0,
    }
}

// ---- ConnectListItem (R6 WON round 34: the EE connect dialog's player lines, LobbyDialogHost.cpp's C++ class as
// it was: a TextListItem with the slot's number)

/// ConnectListItem's own member (the text and the picture are its `TextListItem` base's).
struct Connect {
    slot: u8,
}

impl Connect {
    fn end(&self) {}
}

table!(CONNECT, Connect, connect_call);

/// `new ConnectListItem(name, image, slot)`'s row: its text and picture set after by the caller (dlgsplit.rs), as
/// the base's constructor set them.
pub(crate) fn connect_new(slot: u8) -> isize {
    make(&CONNECT, Connect { slot }, true).0
}

/// A connect line's slot number (`None` for another row).
pub(crate) fn connect_slot(item: isize) -> Option<u8> {
    state_of::<Connect>(item, &CONNECT).map(|s| s.slot)
}

/// TextListItem's own virtuals (ConnectListItem had none of its own).
fn connect_call(_: &Connect, c: EeWonRowCall, item: isize, list: isize, a: isize, b: isize, _: isize) -> isize {
    match c {
        EeWonRowCall::Paint => h(Op::RowTextPaint, item, a, list),
        EeWonRowCall::CalcDimensions => h(Op::RowTextCalc, item, list, 0),
        EeWonRowCall::Compare => h(Op::RowTextCompare, item, b, list) as i32 as isize,
        EeWonRowCall::CanSelect | EeWonRowCall::MouseDown => 0,
    }
}

// ---- FilterListItem (the game list's filter combos' add/remove row; LobbyNetCtrlHost.cpp's C++ class until R6 WON
// lobby and network round 39: a TextListItem with no new virtuals)

/// FilterListItem's own members: whether the row adds the typed text (false: removes it), the typed text's position
/// in the combo list, the typed text and the column the combo filters (held `GUIStringData*`; 0 for an empty text).
struct Filter {
    is_add: Cell<bool>,
    sel_pos: Cell<i32>,
    text: Cell<isize>,
    column: Cell<isize>,
}

impl Filter {
    fn end(&self) {
        // the members in reverse order: the column, the typed text
        drop_ref(&self.column);
        drop_ref(&self.text);
    }
}

table!(FILTER, Filter, filter_call);

/// TextListItem's own virtuals (FilterListItem had none of its own).
fn filter_call(_: &Filter, c: EeWonRowCall, item: isize, list: isize, a: isize, b: isize, _: isize) -> isize {
    match c {
        EeWonRowCall::Paint => h(Op::RowTextPaint, item, a, list),
        EeWonRowCall::CalcDimensions => h(Op::RowTextCalc, item, list, 0),
        EeWonRowCall::Compare => h(Op::RowTextCompare, item, b, list) as i32 as isize,
        EeWonRowCall::CanSelect | EeWonRowCall::MouseDown => 0,
    }
}

/// A filter row's state (`None` for another row: a driver's world answers its own).
fn filter_of(item: isize) -> Option<&'static Filter> {
    state_of::<Filter>(item, &FILTER)
}

// ---- the controls' row ops

/// The controls' row ops answered here in the game (lobbyctl.rs, after the model's answers); `None` for the rest.
pub(crate) fn ctl_op(op: LOp, a: isize, b: isize, c: isize) -> Option<isize> {
    Some(match op {
        LOp::RoomItemServer => room_server(a, b != 0),
        LOp::RoomItemGroup => room_group(a, b),
        LOp::RoomItemUpdate => {
            let s = state_of::<Room>(a, &ROOM)?;
            room_update(a, s, b, c);
            0
        }
        LOp::RoomItemAddr => state_of::<Room>(a, &ROOM)?.address.get(),
        LOp::RoomItemGroupId => state_of::<Room>(a, &ROOM)?.group_id.get() as isize,
        LOp::FriendRowNew => {
            let s = Friend { friend: Cell::new(0), separator: Cell::new(true), sort_group: Cell::new(0) };
            make(&FRIEND, s, true).0
        }
        LOp::UserRowNew => {
            let s = User { client: Cell::new(0), sort_key: Cell::new(0), show_separator: Cell::new(true) };
            make(&USER, s, true).0
        }
        // `((ComboBox*)a)->InsertItem(new FilterListItem(GUIString(b), (Font*)c), -1)`: an empty text with the
        // combo's font, not adding, at position 0, the column named
        LOp::ComboInsertFilterRow => {
            let s =
                Filter { is_add: Cell::new(false), sel_pos: Cell::new(0), text: Cell::new(0), column: Cell::new(0) };
            assign(&s.column, b);
            let item = make(&FILTER, s, true).0;
            h(Op::ItemSetFont, item, c, 0);
            crate::widgets::combo_insert(a, item, -1)?;
            0
        }
        LOp::FilterIsAdd => isize::from(filter_of(a)?.is_add.get()),
        LOp::FilterSelPos => filter_of(a)?.sel_pos.get() as isize,
        LOp::FilterText => filter_of(a)?.text.get(),
        LOp::FilterColumn => filter_of(a)?.column.get(),
        LOp::FilterSetSelPos => {
            filter_of(a)?.sel_pos.set(b as i32);
            0
        }
        LOp::FilterSetIsAdd => {
            filter_of(a)?.is_add.set(b != 0);
            0
        }
        LOp::FilterSetText => {
            assign(&filter_of(a)?.text, b);
            0
        }
        // `mFilterText = GUIString("")`: an empty text (0 here; every reader takes it as one)
        LOp::FilterClearText => {
            drop_ref(&filter_of(a)?.text);
            0
        }
        LOp::ItemFriend => state_of::<Friend>(a, &FRIEND)?.friend.get(),
        LOp::ItemSetFriend => {
            assign(&state_of::<Friend>(a, &FRIEND)?.friend, b);
            0
        }
        LOp::ItemUserClient => state_of::<User>(a, &USER)?.client.get(),
        LOp::ItemSetUserClient => {
            assign(&state_of::<User>(a, &USER)?.client, b);
            0
        }
        LOp::ItemGet | LOp::ItemSet => {
            let set = op == LOp::ItemSet;
            match row_field(b)? {
                F::FriendSeparator => {
                    let s = state_of::<Friend>(a, &FRIEND)?;
                    if set {
                        s.separator.set(c != 0);
                    }
                    s.separator.get() as isize
                }
                F::FriendSortGroup => {
                    let s = state_of::<Friend>(a, &FRIEND)?;
                    if set {
                        s.sort_group.set(c as i8);
                    }
                    s.sort_group.get() as isize
                }
                F::UserSortKey => {
                    let s = state_of::<User>(a, &USER)?;
                    if set {
                        s.sort_key.set(c as i8);
                    }
                    s.sort_key.get() as isize
                }
                F::UserShowSeparator => {
                    let s = state_of::<User>(a, &USER)?;
                    if set {
                        s.show_separator.set(c != 0);
                    }
                    s.show_separator.get() as isize
                }
                F::IconId => {
                    let s = state_of::<Server>(a, &SERVER)?;
                    if set {
                        s.icon_id.set(c as i32);
                    }
                    s.icon_id.get() as isize
                }
                F::SummaryHeight => {
                    let s = state_of::<Server>(a, &SERVER)?;
                    if set {
                        s.summary_height.set(c as u8);
                    }
                    s.summary_height.get() as isize
                }
                _ => return None,
            }
        }
        LOp::RowNew => {
            let s = Server {
                game: Cell::new(0),
                addr_text: Cell::new(0),
                icon_id: Cell::new(0),
                summary_height: Cell::new(0),
            };
            let (item, _) = make(&SERVER, s, false);
            h(Op::AddRef, item, 0, 0);
            item
        }
        LOp::RowGame => state_of::<Server>(a, &SERVER)?.game.get(),
        LOp::RowSetGame => {
            assign(&state_of::<Server>(a, &SERVER)?.game, b);
            0
        }
        LOp::RowSetAddrText => {
            let s = state_of::<Server>(a, &SERVER)?;
            // `mIPAddrStr = mGame->GetAddress().GetHostAndPortString(true)`: the new text held, the old given back
            let text = h(Op::GameAddrText, s.game.get(), 0, 0);
            let old = s.addr_text.replace(text);
            if old != 0 {
                h(Op::Release, old, 0, 0);
            }
            0
        }
        LOp::RowAddrText => state_of::<Server>(a, &SERVER)?.addr_text.get(),
        // the EE game's rows' hooks (EELobbyServerDetailsItem: eeglue.rs), else ServerDetailsItem's empty ones
        LOp::RowDetailsHeight => {
            state_of::<Server>(a, &SERVER)?;
            if !EE_DETAILS.load(Ordering::Relaxed) {
                return Some(0);
            }
            // SAFETY: the list is the row's live list
            let height =
                unsafe { crate::eeglue::ee_won_eeglue_call(crate::eeglue::EeWonEeGlueCall::DetailsHeight, b, 0, 0) };
            height as i32 as isize
        }
        LOp::RowPaintDetails => {
            state_of::<Server>(a, &SERVER)?;
            if EE_DETAILS.load(Ordering::Relaxed) {
                // SAFETY: the row and the graphics context are live
                unsafe { crate::eeglue::ee_won_eeglue_call(crate::eeglue::EeWonEeGlueCall::PaintDetails, a, b, 0) };
            }
            0
        }
        LOp::ItemNew => game_user_new(a),
        LOp::ItemClient => state_of::<GameUser>(a, &GAME_USER)?.client.get(),
        LOp::ItemClientIs => client_is(state_of::<GameUser>(a, &GAME_USER)?.client.get(), b) as isize,
        LOp::ItemSetImage => {
            let s = state_of::<GameUser>(a, &GAME_USER)?;
            let res = icon_res(b);
            // `mImage = LOBBY_IMAGE(...)`: the resource's image (a ResImage read through the host)
            assign(&s.image, h(Op::ResImage, res as isize, 0, 0));
            0
        }
        _ => return None,
    })
}

#[cfg(test)]
#[path = "rows_tests.rs"]
mod tests;
