//! ChatCtrl's link (LobbyNetCtrlHost.cpp's ChatLink, R6 WON round 33): the constructor's body, the original's five
//! constructors by kind (a room, an Accept or Reject, a client, a friend, a friend's location), in Rust over
//! one-statement C++ ops (`ChatLinkHost`), in the original's order. The members stay the C++ link's.
//!
//! Reach: the LAN game makes no chat link (round 32's probe); the kinds run in won_lobby33_test's golden cases.

use crate::chatctl::EeWonLobbyCtlLink;
use std::ffi::c_void;

/// The host's ops: each one statement.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonChatLinkOp {
    /// `k->mClient = (LobbyClient*)a`.
    SetClient = 1,
    /// `k->mText = k->mClient->GetName()`.
    TextClientName,
    /// `k->mText = Txt(a)`.
    SetText,
    /// `k->mGroupId = (unsigned short)a`.
    SetGroupId,
    /// `k->mAddress = ((LobbyServer*)a)->GetAddress()`.
    AddressOfServer,
    /// `k->mFriend = (LobbyFriend*)a`.
    SetFriend,
    /// `k->mText = k->mFriend->GetName()`.
    TextFriendName,
    /// `k->mAddress = IPAddr::FromValue(ee_won_ipaddr_clone((const EeWonIpAddr*)a))`.
    AddressClone,
    /// `k->mColor = (int)a`.
    SetColor,
    /// `k->mFont = (Font*)a`.
    SetFont,
    /// `k->mEnabled = true`.
    SetEnabled,
    /// `k->mPrevious = NULL`.
    ClearPrevious,
}

use EeWonChatLinkOp as Op;

fn init(l: &EeWonLobbyCtlLink, op: &dyn Fn(Op, isize) -> isize) {
    match l.kind {
        3 => {
            op(Op::SetClient, l.obj);
            op(Op::TextClientName, 0);
        }
        0 => {
            op(Op::SetText, l.text);
            op(Op::SetGroupId, l.id as isize);
            if l.addr != 0 {
                op(Op::AddressOfServer, l.addr);
            }
        }
        4 => {
            op(Op::SetFriend, l.obj);
            op(Op::TextFriendName, 0);
        }
        5 => {
            op(Op::SetFriend, l.obj);
            op(Op::AddressClone, l.addr);
            op(Op::SetText, l.text);
        }
        _ => {
            op(Op::SetClient, l.obj);
            op(Op::SetText, l.text);
        }
    }
    op(Op::SetColor, l.color as isize);
    op(Op::SetFont, l.font);
    op(Op::SetEnabled, 0);
    op(Op::ClearPrevious, 0);
}

/// A `SmartPtr` (or GUIString) member's assignment: the new object held, then the old one released.
fn assign(slot: &mut isize, v: isize) {
    // SAFETY: live RefCount objects (the callers')
    unsafe {
        if v != 0 {
            ee_won_net::rc::add(v as *mut c_void);
        }
        let old = std::mem::replace(slot, v);
        if old != 0 {
            ee_won_net::rc::release(old as *mut c_void);
        }
    }
}

/// A text's data, the empty text's for none (`GUIString()`).
fn text_or_empty(data: isize) -> isize {
    if data != 0 {
        data
    } else {
        ee_won_gui::guistrobj::ee_won_gstr_empty() as isize
    }
}

/// `new ChatLink(l)` in the game (R6 WON round 55: no C++ class; ChatLinkHost's statements on the Rust-made link,
/// ee_won_gui compmade.rs). No reference to it yet.
fn new_link(l: &EeWonLobbyCtlLink) -> isize {
    let p = ee_won_gui::compmade::new_link(l.kind);
    let op = |o: Op, a: isize| {
        // SAFETY: the new link, borrowed for this statement
        let k = unsafe { &mut *p };
        match o {
            Op::SetClient => assign(&mut k.client, a),
            Op::TextClientName => {
                let name = crate::lobbytext::GuiText::new(&crate::modelobj::name_of(k.client, true, false));
                assign(&mut k.text, name.data());
            }
            Op::SetText => assign(&mut k.text, text_or_empty(a)),
            Op::SetGroupId => k.group_id = a as u16,
            Op::AddressOfServer | Op::AddressClone => {
                let v = if o == Op::AddressOfServer {
                    Box::into_raw(Box::new(crate::modelobj::server_address(a)))
                } else {
                    // SAFETY: the record's live address
                    unsafe { ee_won_net::ipobj::ee_won_ipaddr_clone(a as *const _) }
                };
                // SAFETY: the link's own address, replaced
                unsafe { ee_won_net::ipobj::ee_won_ipaddr_free(std::mem::replace(&mut k.address, v)) };
            }
            Op::SetFriend => assign(&mut k.friend, a),
            Op::TextFriendName => {
                let name = crate::lobbytext::GuiText::new(&crate::modelobj::name_of(k.friend, false, false));
                assign(&mut k.text, name.data());
            }
            Op::SetColor => k.color = a as i32,
            Op::SetFont => assign(&mut k.font, a),
            Op::SetEnabled => k.enabled = true,
            Op::ClearPrevious => k.previous = 0,
        }
        0
    };
    init(l, &op);
    p as isize
}

/// The chat links' ops in the game (WONLobbyPrv.cpp's ChatOp cases until R6 WON round 55): a new link (held), an
/// event's link, a link's members and its jump event delivered by the control `ctl`.
pub(crate) fn ctl_op(ctl: isize, op: crate::lobbyctl::EeWonLobbyCtlOp, a: isize, b: isize) -> Option<isize> {
    use crate::lobbyctl::EeWonLobbyCtlOp as O;
    if !ee_won_core::game::is_game() {
        return None;
    }
    if op == O::ChatLinkNew {
        // SAFETY: the op's record
        let p = new_link(unsafe { &*(a as *const EeWonLobbyCtlLink) });
        // SAFETY: the new link
        unsafe { ee_won_net::rc::add(p as *mut c_void) };
        return Some(p);
    }
    if op == O::EvTlaLink {
        // SAFETY: a live ComponentEvent: its record at `mEv`
        let r = unsafe {
            *((a as usize + ee_won_gui::compobj::EE_WON_COMP_EVENT_AT) as *const ee_won_gui::compobj::EeWonCompEventRec)
        };
        return Some(ee_won_gui::compmade::link_of(r.item) as isize);
    }
    if !matches!(
        op,
        O::LinkGetKind
            | O::LinkGetClient
            | O::LinkGetFriend
            | O::LinkGetNext
            | O::LinkGetPrevious
            | O::LinkSetColor
            | O::LinkSetEnabled
            | O::LinkSetNext
            | O::LinkSetPrevious
            | O::DeliverJumpToRoom
    ) {
        return None;
    }
    // SAFETY: the op's live link (the original dereferenced it too)
    let k = unsafe { &mut *(a as *mut ee_won_gui::compmade::EeWonMadeLink) };
    Some(match op {
        O::LinkGetKind => k.link_kind as isize,
        O::LinkGetClient => k.client,
        O::LinkGetFriend => k.friend,
        O::LinkGetNext => k.next,
        O::LinkGetPrevious => k.previous,
        O::LinkSetColor => {
            k.color = b as i32;
            0
        }
        O::LinkSetEnabled => {
            k.enabled = b != 0;
            0
        }
        O::LinkSetNext => {
            assign(&mut k.next, b);
            0
        }
        O::LinkSetPrevious => {
            k.previous = b;
            0
        }
        // `inCtl->DeliverEvent(JumpToRoomEvent(aLink->mText, aLink->mGroupId, aLink->mAddress), false)`
        _ => {
            let e = crate::ctlgame::new_event(
                crate::lobbyids::LobbyEvent_JumpToRoom,
                crate::lobbyevt::EeWonLobbyEvtKind::JumpToRoom,
                &[k.text, k.group_id as isize, k.address as isize],
            );
            crate::widgets::kcall(ctl, ee_won_gui::compobj::EeWonCompCall::Deliver, e, 0);
            0
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn the_five_constructors_by_kind() {
        let run = |l: EeWonLobbyCtlLink| {
            let log = RefCell::new(Vec::new());
            init(&l, &|o, a| {
                log.borrow_mut().push(format!("{o:?} {a}"));
                0
            });
            log.into_inner()
        };
        let l = EeWonLobbyCtlLink { kind: 0, text: 7, id: 3, addr: 0, color: 5, font: 9, ..Default::default() };
        assert_eq!(run(l)[..3], ["SetText 7", "SetGroupId 3", "SetColor 5"]);
        let l = EeWonLobbyCtlLink { kind: 5, obj: 2, addr: 4, text: 7, ..Default::default() };
        assert_eq!(run(l)[..3], ["SetFriend 2", "AddressClone 4", "SetText 7"]);
        let l = EeWonLobbyCtlLink { kind: 1, obj: 2, text: 7, ..Default::default() };
        assert_eq!(run(l)[..2], ["SetClient 2", "SetText 7"]);
        assert_eq!(run(EeWonLobbyCtlLink { kind: 3, obj: 2, ..Default::default() }).len(), 6);
    }

    /// The Rust-made link (R6 WON round 55): a room's link and a friend's location, as ChatLinkHost filled the
    /// C++ one; the chain's members; `dynamic_cast<ChatLink*>` by its kind.
    #[test]
    fn the_rust_made_link() {
        use ee_won_gui::compmade::{link_of, EeWonMadeLink};
        use ee_won_gui::guistrobj::{ee_won_gstr_empty, gstr_from_units, gstring_units};
        let units = |k: &EeWonMadeLink| unsafe { gstring_units(&k.text as *const isize as *const c_void) };
        let text = gstr_from_units(&[u32::from(b'R'), u32::from(b'1')]) as isize;
        let font = gstr_from_units(&[]) as isize; // (any RefCount stands in for the font)
        let room = new_link(&EeWonLobbyCtlLink { kind: 0, text, id: 7, color: 0x112233, font, ..Default::default() });
        // SAFETY: the new links, live for the test
        let k = unsafe { &mut *(room as *mut EeWonMadeLink) };
        assert_eq!((k.link_kind, k.group_id, k.color, k.font, k.enabled, k.previous), (0, 7, 0x112233, font, true, 0));
        assert_eq!((k.down_color, k.pressed, k.line_break), (0xff0000, false, false));
        assert_eq!(units(k), [u32::from(b'R'), u32::from(b'1')]);
        assert_eq!(link_of(room) as isize, room);
        assert!(link_of(text).is_null() && link_of(0).is_null());
        let addr = ee_won_net::ipobj::ee_won_ipaddr_new();
        let l = EeWonLobbyCtlLink { kind: 5, addr: addr as isize, text: 0, ..Default::default() };
        let place = new_link(&l);
        let p = unsafe { &mut *(place as *mut EeWonMadeLink) };
        assert_eq!((p.link_kind, p.text), (5, ee_won_gstr_empty() as isize));
        assert!(!p.address.is_null() && p.address != addr);
        // the chain: the next link held, the previous one borrowed
        assign(&mut k.next, place);
        p.previous = room;
        assert_eq!(unsafe { *((place as usize + 8) as *const i32) }, 1);
        assign(&mut k.next, 0);
        assert_eq!(unsafe { *((place as usize + 8) as *const i32) }, 0);
        unsafe { ee_won_net::ipobj::ee_won_ipaddr_free(addr) };
    }
}
