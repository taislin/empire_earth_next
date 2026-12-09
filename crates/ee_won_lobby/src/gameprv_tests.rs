use super::*;
use crate::lobbyctl::{ee_won_lobbyctl_make, EeWonLobbyCtlKind, EeWonLobbyCtlOp};
use std::cell::RefCell;

#[test]
fn show_login_page_matches_login_screen_with_wildcard_kind() {
    thread_local! {
        static SHOWN: RefCell<Vec<(isize, isize)>> = const { RefCell::new(Vec::new()) };
    }
    fn host(_c: *mut c_void, op: EeWonLobbyCtlOp, a: isize, b: isize, _c2: isize) -> isize {
        match op {
            EeWonLobbyCtlOp::Find | EeWonLobbyCtlOp::FindOptional => {
                ee_won_gui::compmade::ee_won_comp_made_new(ee_won_gui::compmade::EeWonMadeClass::Container, 0) as isize
            }
            EeWonLobbyCtlOp::ScreenShow => {
                SHOWN.with(|s| s.borrow_mut().push((a, b)));
                0
            }
            _ => 0,
        }
    }

    let login = ee_won_lobbyctl_make(EeWonLobbyCtlKind::LoginScreen, Some(host));
    // LoginScreen has kind 22, so passing kind=0 fails to match while u32::MAX (wildcard) matches.
    assert!(ee_won_lobbyctl_of(login, 0).is_none());
    assert!(ee_won_lobbyctl_of(login, u32::MAX).is_some());

    // Populate LoginScreen's 6 slots (InitComponent) so each page has a distinct handle.
    assert_eq!(login_screen_ctl_call(login as isize, EeWonLobbyCtlCall::Init, 1), 0);
    SHOWN.with(|s| s.borrow_mut().clear());

    // Page 1 = Create Account, Page 2 = Lost Password, Page 3 = Lost Username, Page 0 = MOTD.
    for page in [1, 2, 3, 0] {
        login_screen_ctl_call(login as isize, EeWonLobbyCtlCall::Page, page);
    }
    let shown = SHOWN.with(|s| s.borrow().clone());
    assert_eq!(shown.len(), 4, "all four LoginScreen page switches must reach ScreenShow");
    // Each page switches the same panel (slot 0) to a distinct child screen.
    assert!(shown.iter().all(|(panel, _)| *panel == shown[0].0));
    let children: std::collections::HashSet<isize> = shown.iter().map(|(_, child)| *child).collect();
    assert_eq!(children.len(), 4, "Create Account, Lost Password, Lost Username, and MOTD must be distinct");
}
