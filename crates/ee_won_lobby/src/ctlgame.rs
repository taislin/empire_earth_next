//! The lobby controls', dialogs' and popups' host cases answered in Rust in the game (R6 WON lobby and network round
//! 45): LobbyNetCtrlHost.cpp's statements on the WONGUI widgets (each a one-line forward to the widget's Rust
//! object), the saved settings, the resource and EE strings, the addresses and the glue, and the lobby events the
//! controls deliver, made in Rust ([`new_event`]). Each answer is the C++ case's statements in
//! order; an op that is not one, or not in the real game (a driver's world answers it with its own host), is `None`.

use ee_won_gui::comboobj::EeWonComboCall as CC;
use ee_won_gui::compobj::{is_real_game, EeWonCompCall as K};
use ee_won_gui::listobj::EeWonListCall as L;
use ee_won_net::ipobj::EeWonIpAddr;

use crate::lobbyctl::EeWonLobbyCtlOp as Op;
use crate::lobbydlg::EeWonLobbyDlgOp as DOp;
use crate::lobbyevt::EeWonLobbyEvtKind as EK;
use crate::lobbyids::*;
use crate::lobbypopup::EeWonLobbyPopupOp as POp;
use crate::lobbytext as lt;
use crate::persistobj::EeWonPersistCall as PC;
use crate::prefsobj::EeWonPrefsText as PT;
use crate::resource::EeWonLobbyRes as R;
use crate::widgets::{self as w, kcall, kcall3};

/// The game's references of a Rust-made event's objects (`AddRef`, `Release`).
fn game_refs(op: crate::lobbyevt::EeWonLobbyEvtRef, obj: isize) {
    crate::hostops::rc(op == crate::lobbyevt::EeWonLobbyEvtRef::AddRef, obj);
}

/// A Rust-made event's end: its Rust event freed (and unbound).
fn free_made(evt: isize) {
    crate::lobbyevt::ee_won_lobbyevt_free(evt as usize);
}

/// A new lobby event of type `ty` and class `kind` over its maker's values, made in Rust in the game: the lobby's
/// event (lobbyevt.rs) in a component event the controls deliver.
pub(crate) fn new_event(ty: i32, kind: EK, args: &[isize]) -> isize {
    let evt = crate::lobbyevt::ee_won_lobbyevt_new(kind, args, Some(game_refs));
    let e = ee_won_gui::compobj::new_comp_event_ext(0, ty, 0, evt as isize, Some(free_made));
    crate::lobbyevt::ee_won_lobbyevt_bind(evt, e as usize);
    e
}

/// A `GUIString` argument over the text `data` (one text pointer), for a widget call taking `const GUIString*`.
fn gs(data: &isize) -> isize {
    data as *const isize as isize
}

/// `ctl->DeliverEvent(e, now)` of a new event `e` (Component's former virtual, its layers').
fn deliver(ctl: isize, e: isize, now: bool) -> isize {
    kcall(ctl, K::Deliver, e, now as isize);
    0
}

/// A held text given to `f`, then released (the C++ temporary `GUIString`).
fn with_held(t: isize, f: impl FnOnce(isize) -> Option<isize>) -> Option<isize> {
    let r = f(t);
    lt::release(t);
    r
}

/// A resource string's text (`gLobbyResources[r].mString`).
fn res(r: R) -> isize {
    lt::res(r as isize)
}

/// The EE lobby string named `name` (`EE_LOBBY_STRING(name)`), its text.
fn ee_string(name: &std::ffi::CStr) -> isize {
    // SAFETY: a NUL-terminated name of the table
    lt::of(crate::eeresource::named(name) as isize)
}

/// `LobbyFormatStringN(format, texts..)`: a new held text (`format`, `texts` texts; NULL the empty one).
fn format(f: isize, texts: &[isize]) -> isize {
    let p = |t: isize| if t == 0 { ee_won_gui::guistrobj::ee_won_gstr_empty() as isize } else { t };
    let f = p(f);
    let v: Vec<isize> = texts.iter().map(|&t| p(t)).collect();
    let arg = |i: usize| v.get(i).map_or(std::ptr::null(), |x| x as *const isize as *const std::ffi::c_void);
    // SAFETY: GUIStrings (each one live text pointer) for the call
    let r = unsafe {
        ee_won_gui::localize::ee_won_gui_localize(
            (&f as *const isize).cast(),
            arg(0),
            arg(1),
            arg(2),
            texts.len() as i32,
        )
    };
    lt::held(r)
}

/// The adapters' list of the dialog's fill (AdaptersGet's).
/// `LobbyGetNetAddresses(aList, true)`: this machine's adapters, each its name and address (host order). TEST ONLY:
/// in the test profile, `EE_TEST_FAKE_ADAPTER=<name>,<a.b.c.d>` adds one adapter after them (the UI fixture's
/// adapter dialog shows the same rows on every run and machine; tools/harness/lan_game.py sets it for both ends).
pub(crate) fn adapter_list() -> Vec<(Vec<u8>, u32)> {
    #[allow(unused_mut)]
    let mut list = ee_won_net::ipaddr::local_addresses(true);
    #[cfg(feature = "test_profile")]
    if let Some(fake) = std::env::var("EE_TEST_FAKE_ADAPTER").ok().as_deref().and_then(fake_adapter) {
        list.push(fake);
    }
    list
}

/// `<name>,<a.b.c.d>` -> the adapter's name and host-order address.
#[cfg(any(test, feature = "test_profile"))]
fn fake_adapter(spec: &str) -> Option<(Vec<u8>, u32)> {
    let (name, address) = spec.rsplit_once(',')?;
    let ip: std::net::Ipv4Addr = address.trim().parse().ok()?;
    Some((name.trim().as_bytes().to_vec(), u32::from(ip)))
}

fn adapters<'a>(a: isize) -> &'a [(Vec<u8>, u32)] {
    // SAFETY: a live list AdaptersGet made
    unsafe { &*(a as *const Vec<(Vec<u8>, u32)>) }
}

/// `ee_won_multi_made_set_string(multi, row, column, &GUIString(text), NULL)` (`text` a text's data).
fn row_text(multi: isize, row: isize, column: i32, text: isize) {
    // SAFETY: the dialog's live list, a live text
    unsafe {
        ee_won_gui::compmade::ee_won_multi_made_set_string(
            multi as *mut std::ffi::c_void,
            row as i32,
            column,
            (&text as *const isize).cast(),
            std::ptr::null_mut(),
        )
    };
}

/// [`row_text`] in the list's newest row (`NumItems() - 1`).
fn last_row_text(multi: isize, column: i32, text: isize) {
    let n = w::list_call(multi, L::NumItems, 0, 0).unwrap_or(0);
    row_text(multi, n - 1, column, text);
}

/// `WONMenuAddItem(menu, GUIString(text), 0, 0, false)`: an unselectable title row of the text `t` (a text's data,
/// NULL: empty).
fn menu_title(menu: isize, t: isize) {
    let t = if t == 0 { ee_won_gui::guistrobj::ee_won_gstr_empty() as isize } else { t };
    crate::hostops::rc(true, t);
    ee_won_gui::compmade::ee_won_popup_menu_add_item(
        menu as *const std::ffi::c_void,
        (&t as *const isize).cast(),
        0,
        0,
        false,
    );
    crate::hostops::rc(false, t);
}

/// `p` with a reference the Rust gives back (NULL stays NULL: the host's `HeldOrNull`).
fn held_or_null(p: isize) -> isize {
    if p != 0 {
        crate::hostops::rc(true, p);
    }
    p
}

/// The texts at `(const intptr_t*)c` (`n` of them).
fn texts_at(c: isize, n: usize) -> Vec<isize> {
    // SAFETY: the op's array of `n` texts
    (0..n).map(|i| unsafe { *(c as *const isize).add(i) }).collect()
}

/// A narrow text's new held `GUIString` data (`GUIString(std::string)`).
fn narrow_held(b: &[u8]) -> isize {
    lt::held(lt::narrow_new(b.as_ptr() as isize, b.len()))
}

/// The input box `input`'s text (`GetText()`: its real text's data).
fn input_text(input: isize) -> Option<isize> {
    Some(lt::of(w::input(input)?.real_text_ptr() as isize))
}

/// A text's units as a `std::wstring`'s bytes (`wchar_t` each).
fn wide_bytes(data: isize) -> Vec<u8> {
    let u = lt::units(data);
    if ee_won_gui::guistrobj::EE_WON_GSTR_WCHAR == 2 {
        u.iter().flat_map(|&c| (c as u16).to_ne_bytes()).collect()
    } else {
        u.iter().flat_map(|&c| c.to_ne_bytes()).collect()
    }
}

/// `(std::string)GUIString(data)`.
fn narrow_bytes(data: isize) -> Vec<u8> {
    ee_won_core::guistring::narrow(&lt::units(data), ee_won_gui::guistrobj::EE_WON_GSTR_WCHAR as u32)
}

/// `*(SmartPtr<T>*)(obj + at) = p`: the new pointer referenced, then the old one released.
fn assign_ref(obj: isize, at: usize, p: isize) {
    let slot = (obj as usize + at) as *mut isize;
    // SAFETY: the caller's live object, a SmartPtr member at `at`
    let old = unsafe { *slot };
    if old == p {
        return;
    }
    if p != 0 {
        crate::hostops::rc(true, p);
    }
    // SAFETY: as above
    unsafe { *slot = p };
    if old != 0 {
        crate::hostops::rc(false, old);
    }
}

/// An address value's text (`GetHostString(true)`), a held narrow text; the value freed when `own`.
fn addr_text(a: *mut EeWonIpAddr, own: bool, with_port: bool) -> isize {
    // SAFETY: a live address
    let r = unsafe { &*a };
    let t = narrow_held(&if with_port { r.host_and_port_string(true) } else { r.host_string(true) });
    if own {
        // SAFETY: the caller's own address
        unsafe { ee_won_net::ipobj::ee_won_ipaddr_free(a) };
    }
    t
}

/// The browser's Rust record and its call.
fn browser(
    b: isize,
    call: ee_won_gui::browserobj::EeWonBrowserCall,
    a: isize,
    bb: isize,
    c: isize,
    d: isize,
    e: isize,
) -> isize {
    ee_won_gui::browserobj::lookup(b).map_or(0, |br| br.call(call, a, bb, c, d, e))
}

/// `((BrowserComponent*)b)->Go(text)`.
fn browser_go(b: isize, data: isize) -> isize {
    // SAFETY: a live text (or NULL: the empty one)
    let (p, n) = if data == 0 {
        (0, 0)
    } else {
        unsafe { ((*(data as *const ee_won_gui::guistrobj::EeWonGstr)).buf.text as isize, lt::len(data)) }
    };
    browser(b, ee_won_gui::browserobj::EeWonBrowserCall::Go, p, n, 0, 0, 0)
}

/// `ComponentConfig::GetResourceFile(path)`'s bytes.
fn resource_file(path: &str) -> Vec<u8> {
    ee_won_gui::compcfg::resource_file(path.as_bytes())
}

/// The controls' host cases answered in Rust in the game (`ctl` the C++ control, 0 for a row's op).
pub(crate) fn ctl_op(ctl: isize, op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    if !is_real_game() {
        return None;
    }
    use ee_won_gui::browserobj::EeWonBrowserCall as BC;
    let on_ctl = matches!(
        op,
        Op::DeliverFriendAction
            | Op::DeliverJoinFriendsRoom
            | Op::DeliverAcceptClient
            | Op::DeliverQueryGroups
            | Op::DeliverQuickPlay
            | Op::DeliverLogin
            | Op::DeliverUpdateAccount
            | Op::DeliverLostPassword
            | Op::DeliverLostUserName
            | Op::DeliverDirectConnect
            | Op::DeliverClientAction
            | Op::DeliverJoinRoomAt
            | Op::DeliverCreateRoomAt
            | Op::DeliverCreateRoomAny
            | Op::DeliverGameAction
            | Op::DeliverJoinGame
            | Op::EvDeliverHeld
    );
    if on_ctl && ctl == 0 {
        return None;
    }
    let combo_call = |call: CC, x: isize, y: isize| -> Option<isize> { Some(w::combo(a)?.call(call, x, y, 0)) };
    Some(match op {
        // ---- the browser (its back, forward, stop and find are no-ops in the port: BrowserComponent's)
        Op::BrowserBackEnabled | Op::BrowserForwardEnabled | Op::BrowserStopEnabled => 0,
        Op::BrowserFind | Op::BrowserBack | Op::BrowserForward | Op::BrowserStop => 0,
        Op::BrowserReset => w::zero(browser(a, BC::Reset, 0, 0, 0, 0, 0)),
        Op::BrowserRefresh => w::zero(browser(a, BC::Refresh, 0, 0, 0, 0, 0)),
        Op::BrowserGoLoginHelp => {
            let path = resource_file("help/loginhelp.html");
            return with_held(narrow_held(&path), |t| Some(w::zero(browser_go(a, t))));
        }
        Op::BrowserShowFiles => {
            // SAFETY: the op's files
            let f = unsafe { &*(b as *const crate::netctl::EeWonLobbyCtlFiles) };
            w::zero(browser(
                a,
                BC::ShowFiles,
                f.sys as isize,
                f.sys_len as isize,
                f.game as isize,
                f.game_len as isize,
                1,
            ))
        }
        // `aLabel->SetText(((BrowserComponent*)b)->GetCurStatus(), true)`: the status is never set (empty)
        Op::LabelSetBrowserStatus => w::label_set(a, 0, true)?,
        // ---- the saved settings' texts on combo boxes and labels
        Op::ComboShowTabSelect => {
            let t = crate::persistobj::game_text_out(PC::Text, PT::TabSelect as i64, 0)?;
            return with_held(t, |t| combo_call(CC::SetTextAndSel, gs(&t), 0).map(w::zero));
        }
        Op::ComboShowLanName => {
            let t = crate::persistobj::game_text_out(PC::Text, PT::LanName as i64, 0)?;
            return with_held(t, |t| combo_call(CC::SetTextAndSel, gs(&t), 1).map(w::zero));
        }
        Op::ComboAddLanName => {
            let t = crate::persistobj::game_text_out(PC::LanNameAt, b as i64, 0)?;
            return with_held(t, |t| combo_call(CC::AddString, gs(&t), -1).map(w::zero));
        }
        Op::ComboAddUserName => {
            let t = crate::persistobj::game_text_out(PC::UserNameAt, b as i64, 0)?;
            return with_held(t, |t| combo_call(CC::AddString, gs(&t), -1));
        }
        Op::ComboAddFilterValue => {
            let t = crate::persistobj::game_text_out(PC::FilterValueAt, c as i64, b)?;
            return with_held(t, |t| combo_call(CC::AddString, gs(&t), -1).map(w::zero));
        }
        Op::SaveTabSelect => {
            crate::persistobj::game_call_text(PC::ChangeTabSelect, input_text(lt::combo_edit(a))?, 0).map(w::zero)?
        }
        Op::SaveLanName => {
            crate::persistobj::game_call_text(PC::SetLanName, input_text(lt::combo_edit(a))?, 0).map(w::zero)?
        }
        Op::LabelSetUserWelcome => {
            let u = crate::persistobj::user_text(b, 0);
            let t = format(res(R::InternetQuickPlay_UserWelcome_String), &[u]);
            lt::release(u);
            return with_held(t, |t| w::label_set(a, t, true));
        }
        // ---- the addresses
        Op::LabelSetLocalAddress => {
            let t = addr_text(ee_won_net::ipobj::ee_won_ipaddr_local_addr(), true, false);
            return with_held(t, |t| w::label_set(a, t, true));
        }
        Op::PublicAddressValid => {
            let p = crate::lobbyprv::ee_won_lobbyprv_public_addr();
            // SAFETY: the new address, freed after the read
            let v = unsafe { ee_won_net::ipobj::ee_won_ipaddr_valid(p) };
            // SAFETY: as above
            unsafe { ee_won_net::ipobj::ee_won_ipaddr_free(p) };
            v as isize
        }
        Op::LabelSetPublicAddress => {
            let t = addr_text(crate::lobbyprv::ee_won_lobbyprv_public_addr(), true, false);
            return with_held(t, |t| w::label_set(a, t, true));
        }
        // ---- the EE room's option controls
        // SAFETY (the glue's calls): its contract, the live combo box or the glue's dialog
        Op::FillMapTypes => w::zero(unsafe {
            crate::eeglue::ee_won_eeglue_call(crate::eeglue::EeWonEeGlueCall::FillMapTypeCombo, a, 0, 0)
        }),
        Op::FileDialogGet => unsafe {
            crate::eeglue::ee_won_eeglue_call(crate::eeglue::EeWonEeGlueCall::FileDialog, 0, 0, 0)
        },
        Op::ComboHasSel => (w::list_call(w::member(a, w::COMBO_LIST_AT), L::SelItem, 0, 0)? != 0) as isize,
        Op::LabelSetName => w::label_set(a, b, true)?,
        Op::ComboSetName => combo_call(CC::SetText, gs(&w::text_or_empty(b)), 0).map(w::zero)?,
        Op::LabelSetPercentText => {
            let t = format(ee_string(c"gEELobbyPlayerOptionsCtrl_TransferPercent"), &[b]);
            return with_held(t, |t| w::label_set(a, t, true));
        }
        // ---- the formatted labels
        Op::LabelSetFormatRes => {
            let t = format(lt::res(b), &[c]);
            return with_held(t, |t| w::label_set(a, t, true));
        }
        Op::LabelSetFormat2Res => {
            let t = format(lt::res(b), &texts_at(c, 2));
            return with_held(t, |t| w::label_set(a, t, true));
        }
        Op::LabelSetFormat3 => {
            let t = format(b, &texts_at(c, 3));
            return with_held(t, |t| w::label_set(a, t, true));
        }
        // ---- the chat output (a TextArea: its fonts in place, its Rust area, the formatted text's arrays)
        Op::TextAreaFont => w::member(a, ee_won_gui::records::EE_WON_TEXT_AREA_FONT_AT),
        Op::TextAreaLinkFont => w::member(a, ee_won_gui::records::EE_WON_TEXT_AREA_FONT_AT + 8),
        Op::TextAreaAddSegment => {
            let text = w::text_or_empty(b);
            let font = w::member(a, ee_won_gui::records::EE_WON_TEXT_AREA_FONT_AT);
            ee_won_gui::guictor::ee_won_gui_add_segment(
                a as *mut std::ffi::c_void,
                Some(ee_won_gui::guisplit::ee_won_gui_text_game),
                gs(&text) as *const std::ffi::c_void,
                c as i32 as isize,
                font as *mut std::ffi::c_void,
                true,
            );
            0
        }
        Op::TextAreaLineBreak => {
            w::zero(text_call(a, ee_won_gui::textobj::EeWonTextCall::LineBreak, b as i32 as isize)?)
        }
        Op::TextAreaReset => w::zero(text_call(a, ee_won_gui::textobj::EeWonTextCall::Reset, (b != 0) as isize)?),
        Op::FmtSetLink => {
            FMT.with(|f| f.borrow_mut().0[a as usize] = b);
            0
        }
        Op::FmtSetFont => {
            FMT.with(|f| f.borrow_mut().1[a as usize] = b);
            0
        }
        Op::FmtLinks => FMT.with(|f| f.borrow().0.as_ptr() as isize),
        Op::FmtAppend => {
            // SAFETY: the caller's format (chatctl.rs's, alive for the op)
            let f = unsafe { &*(a as *const crate::chatctl::EeWonLobbyCtlFormat) };
            let format = w::text_or_empty(f.format);
            // SAFETY: a live text
            let units = unsafe { (*(format as *const ee_won_gui::guistrobj::EeWonGstr)).buf.text };
            let fonts = FMT.with(|x| x.borrow().1);
            let args = ee_won_gui::guitext::EeWonFormatArgs {
                strings: b as *const *const std::ffi::c_void,
                num_strings: f.num_strings,
                colors: f.colors.as_ptr(),
                num_colors: 9,
                fonts: fonts.as_ptr() as *const *mut std::ffi::c_void,
                num_fonts: 3,
                segments: c as *const *mut std::ffi::c_void,
                num_segments: f.num_links,
            };
            let out = f.output;
            // SAFETY: the live output area (its record and font in place), the format's live text, the arrays
            unsafe {
                ee_won_gui::guitext::ee_won_gui_text_append_formatted(
                    out as *mut std::ffi::c_void,
                    ee_won_gui::guitext::ee_won_gui_text_game_sink(),
                    units as *const std::ffi::c_void,
                    lt::len(format) as u16,
                    &args,
                    f.line_break != 0,
                    (*ee_won_gui::records::text_area(out)).mTextColor,
                    w::member(out, ee_won_gui::records::EE_WON_TEXT_AREA_FONT_AT) as *mut std::ffi::c_void,
                )
            };
            0
        }
        // ---- the game list's Rust object: its rows' control (the list's grandparent), its selected game
        Op::ListOwnerCtl => {
            let owner = ee_won_gui::compmem::parent(ee_won_gui::compmem::parent(a));
            crate::lobbyctl::of_ctl(owner)?.id()
        }
        Op::ListSelGame => {
            let p = crate::lobbyctl::of_ctl(a)?;
            p.call(crate::lobbyctl::EeWonLobbyCtlCall::Cfg, crate::srvlistctl::EeWonLobbyCtlCfg::SelGame as isize, 0, 0)
        }
        // ---- the records' members: a list's text colour, a combo box's input box's text colour
        // SAFETY (both): a live game list / combo box, its record in place
        Op::ListTextColor => unsafe { (*ee_won_gui::records::list_area(a)).mTextColor as isize },
        Op::ComboSetTextColor => {
            unsafe { (*ee_won_gui::records::input_box(lt::combo_edit(a))).mTextColor = b as u32 };
            0
        }
        // ---- a lobby game's address (the model's), the saved games' list
        Op::GameAddrText => {
            let addr = crate::modelobj::get(a, crate::modelobj::EeWonModelField::GameAddress) as *mut EeWonIpAddr;
            addr_text(addr, false, true)
        }
        Op::GameCompareAddress => {
            let f = |g| crate::modelobj::get(g, crate::modelobj::EeWonModelField::GameAddress) as *const EeWonIpAddr;
            // SAFETY: two live games' addresses
            unsafe { ee_won_net::ipobj::ee_won_ipaddr_string_compare_values(f(a), f(b)) as isize }
        }
        // `((LobbyRustDialog*)a)->LCall(FileListFiles, EELobbyFn2988E9(), ".ees")`
        Op::FileDialogListSaves => {
            let dlg = lt::dialog_rust(a)?;
            let (dir, ext) = (c"data\\Saved Games\\", c".ees");
            w::zero(dlg.call(
                crate::lobbydlg::EeWonLobbyDlgCall::FileListFiles,
                dir.as_ptr() as isize,
                ext.as_ptr() as isize,
                0,
            ))
        }
        // ---- the text rows' font, image, width and drawing
        Op::ItemSetImageRes => {
            assign_ref(a, w::ITEM_IMAGE_AT, if b < 0 { 0 } else { crate::resource::image(b as usize) });
            0
        }
        Op::ItemSetFont => {
            assign_ref(a, w::ITEM_FONT_AT, b);
            0
        }
        Op::ItemTextWidth => {
            let text = w::member(a, ee_won_gui::records::EE_WON_TEXT_ITEM_TEXT_AT);
            w::font_string_width(ee_won_gui::platfont::made_plat_font(b).as_ref(), gs(&text)) as i32 as isize
        }
        Op::ItemTextDraw => w::gfx_draw_text(b, w::member(a, ee_won_gui::records::EE_WON_TEXT_ITEM_TEXT_AT), c),
        // `aCombo->InsertItem(new TextListItem(LOBBY_STRING(ServerListCtrl_NoFilter_String), (Font*)b), -1)`
        Op::ComboInsertNoFilter => {
            let text = res(R::ServerListCtrl_NoFilter_String);
            let item = ee_won_gui::compmade::new_text_item(gs(&text));
            assign_ref(item, w::ITEM_FONT_AT, b);
            w::combo_insert(a, item, -1)?;
            0
        }
        // ---- the events the controls deliver (each maker's values in member order)
        Op::DeliverFriendAction => {
            deliver(ctl, new_event(LobbyEvent_FriendAction, EK::FriendAction, &[a, b, c]), false)
        }
        Op::DeliverJoinFriendsRoom => {
            deliver(ctl, new_event(LobbyEvent_JoinFriendsRoom, EK::JoinFriendsRoom, &[a]), false)
        }
        Op::DeliverAcceptClient => {
            deliver(ctl, new_event(LobbyEvent_AcceptClient, EK::AcceptClient, &[a, (b != 0) as isize]), false)
        }
        Op::DeliverQueryGroups => {
            deliver(ctl, new_event(LobbyEvent_QueryServerGroups, EK::QueryServerGroups, &[a]), false)
        }
        Op::DeliverQuickPlay => deliver(ctl, new_event(LobbyEvent_QuickPlay, EK::QuickPlay, &[a]), false),
        Op::DeliverLogin => {
            // LoginEvent(anInput->GetText(), ((Button*)b)->IsChecked(), ((ComboBox*)c)->mEdit->GetText())
            let user = wide_bytes(input_text(lt::combo_edit(c))?);
            let password = wide_bytes(input_text(a)?);
            let remember = w::button(b)?.call(
                ee_won_gui::btnobj::EeWonBtnCall::GetField,
                ee_won_gui::btnobj::EeWonBtnField::Flags as isize,
                0,
                0,
            ) & 4
                != 0;
            let args = [
                user.as_ptr() as isize,
                user.len() as isize,
                password.as_ptr() as isize,
                password.len() as isize,
                remember as isize,
            ];
            deliver(ctl, new_event(LobbyEvent_Login, EK::Login, &args), false)
        }
        Op::DeliverUpdateAccount => {
            let checked = w::button(c)?.call(
                ee_won_gui::btnobj::EeWonBtnCall::GetField,
                ee_won_gui::btnobj::EeWonBtnField::Flags as isize,
                0,
                0,
            ) & 4
                != 0;
            let args = [input_text(a)?, input_text(b)?, checked as isize];
            deliver(ctl, new_event(LobbyEvent_UpdateAccount, EK::UpdateAccount, &args), false)
        }
        Op::DeliverLostPassword => {
            let u = wide_bytes(input_text(lt::combo_edit(a))?);
            deliver(
                ctl,
                new_event(LobbyEvent_GetLostPassword, EK::GetLostPassword, &[u.as_ptr() as isize, u.len() as isize]),
                false,
            )
        }
        Op::DeliverLostUserName => {
            let m = narrow_bytes(input_text(a)?);
            deliver(
                ctl,
                new_event(LobbyEvent_GetLostUserName, EK::GetLostUserName, &[m.as_ptr() as isize, m.len() as isize]),
                false,
            )
        }
        Op::DeliverDirectConnect => {
            deliver(ctl, new_event(LobbyEvent_ChangeDirectConnect, EK::ChangeDirectConnect, &[a, b]), false)
        }
        Op::DeliverClientAction => {
            deliver(ctl, new_event(LobbyEvent_ClientAction, EK::ClientAction, &[a, b, c]), false)
        }
        Op::DeliverJoinRoomAt => {
            deliver(ctl, new_event(LobbyEvent_JoinRoom, EK::JoinRoom, &[a, b as u32 as isize]), false)
        }
        Op::DeliverCreateRoomAt => deliver(ctl, new_event(LobbyEvent_CreateRoom, EK::CreateRoom, &[a]), false),
        Op::DeliverCreateRoomAny => deliver(ctl, new_event(LobbyEvent_CreateRoom, EK::CreateRoom, &[0]), false),
        Op::DeliverGameAction => deliver(ctl, new_event(LobbyEvent_GameAction, EK::GameAction, &[7, a]), false),
        Op::DeliverJoinGame => deliver(ctl, new_event(LobbyEvent_JoinGame, EK::JoinGame, &[a]), false),
        Op::ListDeliverPing => deliver(a, new_event(LobbyEvent_PingGame, EK::PingGame, &[b, 1]), true),
        // `aComp->BroadcastEventDown(new LobbyEvent(b))`: a bare lobby event
        Op::BroadcastDown => {
            let e = ee_won_gui::compobj::new_comp_event_ext(0, b as i32, 0, 0, None);
            w::zero(kcall(a, K::BroadcastDown, e, 0))
        }
        // the account's event, made, filled and delivered in steps (DeliverCreateAccount's)
        Op::EvCreateAccountNew => {
            let e = new_event(LobbyEvent_CreateAccount, EK::CreateAccount, &[0; 10]);
            crate::hostops::rc(true, e);
            HELD_EVENT.with(|h| {
                let old = h.replace(e);
                if old != 0 {
                    crate::hostops::rc(false, old);
                }
            });
            0
        }
        Op::EvSetWide | Op::EvSetNarrow | Op::EvSetNum => {
            let e = HELD_EVENT.with(|h| h.get());
            let evt = crate::lobbyevt::of(e)?;
            let field =
                crate::lobbyevt::layout(EK::CreateAccount).iter().map(|&(f, _)| f).find(|&f| f as isize == a)?;
            match op {
                Op::EvSetNum => crate::lobbyevt::ee_won_lobbyevt_set(evt, field, b),
                _ => {
                    let t = input_text(b)?;
                    let bytes = if op == Op::EvSetWide { wide_bytes(t) } else { narrow_bytes(t) };
                    crate::lobbyevt::ee_won_lobbyevt_set_bytes(evt, field, &bytes)
                }
            }
            0
        }
        Op::EvDeliverHeld => deliver(ctl, HELD_EVENT.with(|h| h.get()), false),
        Op::EvDrop => {
            let old = HELD_EVENT.with(|h| h.replace(0));
            if old != 0 {
                crate::hostops::rc(false, old);
            }
            0
        }
        _ => return crate::gameprv::ctl_op(op, a, b),
    })
}

/// `TextArea`'s Rust area call (its registered object).
fn text_call(area: isize, call: ee_won_gui::textobj::EeWonTextCall, x: isize) -> Option<isize> {
    let t = ee_won_gui::registry::lookup::<ee_won_gui::textobj::EeWonText>(area)?;
    Some(t.call(call, x, 0, 0))
}

thread_local! {
    /// ChatAddFormatted's links and fonts (`sEELobbyFmtLinks`, `sEELobbyFmtFonts`).
    static FMT: std::cell::RefCell<([isize; 3], [isize; 3])> = const { std::cell::RefCell::new(([0; 3], [0; 3])) };
    /// The account event being filled (`sEELobbyEvent`, a `SmartPtr<LobbyEvent>`).
    static HELD_EVENT: std::cell::Cell<isize> = const { std::cell::Cell::new(0) };
}

/// The dialogs' host cases answered in Rust in the game.
pub(crate) fn dlg_op(_dialog: isize, op: DOp, a: isize, b: isize, c: isize) -> Option<isize> {
    if !is_real_game() {
        return None;
    }
    let ee = |s: isize| -> isize {
        use crate::lobbydlg::EeWonLobbyDlgString as S;
        if s == S::AbortLaunch as isize {
            ee_string(c"gEELobbyConnectDialog_AbortLaunch")
        } else if s == S::LeaveGame as isize {
            ee_string(c"gEELobbyConnectDialog_LeaveGame")
        } else {
            0
        }
    };
    Some(match op {
        DOp::LabelSetString => w::label_set(a, ee(b), true)?,
        DOp::ButtonSetString => w::button_set(a, w::text_or_empty(ee(b)))?,
        DOp::LocalHost => ee_won_net::ipobj::ee_won_ipaddr_local_host() as isize,
        // SAFETY (the glue's call): its contract, the file's name
        DOp::LoadSavedGame => {
            (unsafe { crate::eeglue::ee_won_eeglue_call(crate::eeglue::EeWonEeGlueCall::LoadSavedGame, a, 0, 0) } != 0)
                as isize
        }
        // the connect dialog's rows: the ready or the failed ping image
        DOp::ConnectItemSetImage => {
            let r = if b == 0 { R::GameUserListCtrl_Ready_Image } else { R::ServerListCtrl_PingFailed_Image };
            assign_ref(a, w::ITEM_IMAGE_AT, crate::resource::image(r as usize));
            0
        }
        DOp::ConnectItemNotReady => {
            (w::member(a, w::ITEM_IMAGE_AT) != crate::resource::image(R::GameUserListCtrl_Ready_Image as usize))
                as isize
        }
        // ChooseNetworkAdapterDialog's adapters (WONLobbyPrv.cpp's LobbyDialogHost until R6 WON round 54): the list
        // with details (a Rust list for the dialog's fill), its size, an adapter's handle and its name's length, its
        // row, its name, address and the default and unknown names in the newest row, the list freed
        DOp::AdaptersGet => Box::into_raw(Box::new(adapter_list())) as isize,
        DOp::AdaptersCount => adapters(a).len() as isize,
        DOp::AdapterHandle => adapters(a)[b as usize].1 as i32 as isize,
        DOp::AdapterNameLength => {
            let n = &adapters(a)[b as usize].0;
            let t = narrow_held(n);
            let l = lt::len(t);
            lt::release(t);
            l
        }
        DOp::AdapterInsertRow => {
            let row = ee_won_gui::compmade::ee_won_adapter_row_new(b as i32) as isize;
            w::list_call(a, L::InsertItem, row, -1)?;
            0
        }
        DOp::AdapterSetName => {
            let t = narrow_held(&adapters(b)[c as usize].0);
            last_row_text(a, 0, t);
            lt::release(t);
            0
        }
        DOp::AdapterSetAddress => {
            let mut ip = EeWonIpAddr::default();
            ip.set_host_order(b as u32, 0);
            let t = narrow_held(&ip.host_string(true));
            last_row_text(a, 1, t);
            lt::release(t);
            0
        }
        DOp::AdapterSetUnknownName => {
            last_row_text(a, 0, crate::resource::string_data(R::ChooseNetworkAdapterDialog_Unknown_String as usize));
            0
        }
        DOp::AdapterSetDefaultName => {
            row_text(a, 0, 0, crate::resource::string_data(R::ChooseNetworkAdapterDialog_Default_String as usize));
            0
        }
        DOp::AdaptersFree => {
            // SAFETY: a list AdaptersGet made, freed once
            drop(unsafe { Box::from_raw(a as *mut Vec<(Vec<u8>, u32)>) });
            0
        }
        // `ee_won_text_area_op(ee_won_browser_made_view(a), SetOffsets, 0, 0, 0)`: the browser's text to its top
        DOp::BrowserTop => {
            let v = ee_won_gui::compmade::ee_won_browser_made_view(a as *const std::ffi::c_void);
            // SAFETY: the browser's live view
            unsafe {
                ee_won_gui::compmade::ee_won_text_area_op(v, ee_won_gui::compmade::EeWonTextAreaOp::SetOffsets, 0, 0, 0)
            };
            0
        }
        // `WONFile((const char*)a).Delete(true)`
        DOp::FileDelete => {
            // SAFETY: the op's NUL-terminated path
            let path = unsafe { std::ffi::CStr::from_ptr(a as *const std::ffi::c_char) }.to_bytes();
            ee_won_net::wonfile::EeWonFile::new(path).delete(true);
            0
        }
        DOp::FileListInsertName => {
            // SAFETY: the op's name, NUL-terminated
            let name = unsafe { std::ffi::CStr::from_ptr(b as *const std::ffi::c_char) }.to_bytes();
            let t = narrow_held(&name[..name.len().min(c as u16 as usize)]);
            let item = ee_won_gui::compmade::new_text_item(gs(&t));
            lt::release(t);
            w::list_call(a, L::InsertItem, item, -1)?;
            0
        }
        _ => return None,
    })
}

/// The options popups' host cases answered in Rust in the game (`popup` the C++ popup).
pub(crate) fn popup_op(popup: isize, op: POp, a: isize, b: isize, c: isize) -> Option<isize> {
    if !is_real_game() {
        return None;
    }
    Some(match op {
        // the menu's font (a ListArea's, held out), the fonts' style changes (held out), the menu's font set
        POp::MenuFont => held_or_null(w::member(a, w::LIST_FONT_AT)),
        POp::PopupFontMod => held_or_null(kcall3(popup, K::FontMod, a, 1, 0)),
        POp::MenuFontMod => held_or_null(kcall3(a, K::FontMod, b, 1, 0)),
        POp::MenuAssignFont => {
            assign_ref(a, w::LIST_FONT_AT, b);
            0
        }
        POp::DeliverClient => deliver(popup, new_event(LobbyEvent_ClientAction, EK::ClientAction, &[a, c, b]), false),
        POp::DeliverGame => deliver(popup, new_event(LobbyEvent_GameAction, EK::GameAction, &[a, b]), false),
        POp::DeliverFriend => deliver(popup, new_event(LobbyEvent_FriendAction, EK::FriendAction, &[a, b, c]), false),
        // the menu's making and rows (WONLobbyPrv.cpp's LobbyPopupHost until R6 WON round 54): a new popup menu, its
        // font, a title row of a client's, game's or friend's name or of a number, a resource row, a separator
        POp::MenuNew => ee_won_gui::compmade::ee_won_popup_menu_new() as isize,
        POp::MenuSetFont => {
            // SAFETY: the popup's live menu, a font (or NULL)
            unsafe {
                ee_won_gui::compmade::ee_won_list_made_set(
                    a as *mut std::ffi::c_void,
                    ee_won_gui::compmade::EeWonListSet::Font,
                    b,
                )
            };
            0
        }
        POp::MenuTitleClient | POp::MenuTitleGame | POp::MenuTitleFriend => {
            let name = crate::modelobj::name_of(b, op == POp::MenuTitleClient, op == POp::MenuTitleGame);
            menu_title(a, crate::lobbytext::GuiText::new(&name).data());
            0
        }
        POp::MenuTitleNumber => {
            let n = (b as i32).to_string();
            let t = lt::narrow_new(n.as_ptr() as isize, n.len()) as isize;
            menu_title(a, t);
            0
        }
        POp::MenuAddRes => {
            let row = crate::resource::string_slot(b as usize);
            ee_won_gui::compmade::ee_won_popup_menu_add_item(
                a as *const std::ffi::c_void,
                row as *const std::ffi::c_void,
                0,
                c as i32,
                true,
            );
            0
        }
        POp::MenuAddSeparator => {
            ee_won_gui::compmade::ee_won_popup_menu_add_separator(a as *const std::ffi::c_void);
            0
        }
        // `aPopup->GetRoot()->ClosePopup(aPopup)`: the manager's EndPopup
        POp::ClosePopup => ee_won_gui::gamewin::end_popup(popup).unwrap_or(0),
        _ => return None,
    })
}

#[cfg(test)]
mod fake_adapter_tests {
    #[test]
    fn a_fake_adapter_is_a_name_and_a_dotted_address() {
        assert_eq!(
            super::fake_adapter("Fixture Adapter,10.11.12.13"),
            Some((b"Fixture Adapter".to_vec(), 0x0a0b_0c0d))
        );
        assert_eq!(super::fake_adapter("no address"), None);
        assert_eq!(super::fake_adapter("x,300.1.1.1"), None);
    }
}
