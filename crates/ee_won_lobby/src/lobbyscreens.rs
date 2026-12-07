//! The lobby's top container (LobbyContainer.cpp, R6 WON lobby/net round 40): its three screens (the login, Internet
//! and LAN screens, a reference each) and every method (InitComponent's look-ups, the Show* and On* methods,
//! GetGameScreenType) in Rust over one-statement C++ ops (WONLobbyPrv.cpp's `ScreensHost`). The container itself
//! stays a C++ ScreenContainer (its `mCurScreen`, `AddScreen` and `ShowScreen` are the GUI's).
//!
//! Reach: the LAN game builds the lobby (InitComponent), shows the LAN screen and asks which screen is shown.

use std::ffi::c_void;
use std::sync::Mutex;

/// The host's ops: each one C++ statement.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyScreensOp {
    /// `SafeGetComponent((ComponentConfig*)a, login, "LoginScreen", file, 37)`: the screen with a reference added
    /// (NULL when missing; guarded).
    GetLogin = 1,
    /// `SafeGetComponent((ComponentConfig*)a, root, b ? "LanScreen" : "InternetScreen", file, b ? 39 : 38)`: as
    /// GetLogin.
    GetRoot,
    /// `c->AddScreen((Component*)a)`.
    AddScreen,
    /// `c->ShowScreen((Component*)a, true)`.
    ShowScreen,
    /// `c->mCurScreen`.
    CurScreen,
    /// `((LoginScreen*)a)->ShowMOTD()`.
    ShowMotd,
    /// `((RootScreen*)a)->OnLanTab()`.
    OnLanTab,
    /// `((RootScreen*)a)->OnDirectConnectTab()`.
    OnDirectConnectTab,
    /// `((RefCount*)a)->Release()`.
    Release,
}

/// The calls in.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLobbyScreensCall {
    /// `InitComponent` of a config init (`a` the config): the three screens found, added, the login one shown
    /// (`EE_WON_LOBBY_THROWN` when a look-up threw).
    Init = 1,
    /// The destructor: the three screens released.
    Drop,
    ShowInternet,
    ShowLan,
    /// The login screen shown, then its message of the day.
    ShowLogin,
    OnInternet,
    OnLan,
    OnLogin,
    /// 2 Internet, 1 the LAN screen's games tab, 3 its direct connect tab, else 0.
    GameScreenType,
    /// The screen `a` (0 login, 1 Internet, 2 LAN), borrowed (NULL before InitComponent).
    Screen,
}

use EeWonLobbyScreensCall as C;
use EeWonLobbyScreensOp as Op;

/// Each container's screens: login, Internet, LAN.
static SCREENS: Mutex<Vec<(usize, [isize; 3])>> = Mutex::new(Vec::new());

fn screens(c: usize) -> [isize; 3] {
    let g = SCREENS.lock().unwrap_or_else(|e| e.into_inner());
    g.iter().find(|e| e.0 == c).map_or([0; 3], |e| e.1)
}

fn set_screen(c: usize, i: usize, p: isize) {
    let mut g = SCREENS.lock().unwrap_or_else(|e| e.into_inner());
    match g.iter_mut().find(|e| e.0 == c) {
        Some(e) => e.1[i] = p,
        None => {
            let mut s = [0; 3];
            s[i] = p;
            g.push((c, s));
        }
    }
}

fn call(c: usize, call: C, a: isize, op: &dyn Fn(Op, isize, isize) -> isize) -> isize {
    let [login, internet, lan] = screens(c);
    let on = |s: isize| op(Op::CurScreen, 0, 0) == s;
    match call {
        C::Init => {
            // the SmartPtr assignments: a found screen replaces (and releases) the one held
            let looks: [(usize, Op, isize); 3] = [(0, Op::GetLogin, 0), (1, Op::GetRoot, 0), (2, Op::GetRoot, 1)];
            for (i, look, b) in looks {
                let p = op(look, a, b);
                if p == crate::lobbyprv::EE_WON_LOBBY_THROWN {
                    return p;
                }
                let old = screens(c)[i];
                set_screen(c, i, p);
                if old != 0 {
                    op(Op::Release, old, 0);
                }
            }
            let [login, internet, lan] = screens(c);
            for s in [login, internet, lan] {
                op(Op::AddScreen, s, 0);
            }
            op(Op::ShowScreen, login, 0);
            0
        }
        C::Drop => {
            SCREENS.lock().unwrap_or_else(|e| e.into_inner()).retain(|e| e.0 != c);
            // the members' destructors, last first
            for s in [lan, internet, login] {
                if s != 0 {
                    op(Op::Release, s, 0);
                }
            }
            0
        }
        C::ShowInternet => {
            op(Op::ShowScreen, internet, 0);
            0
        }
        C::ShowLan => {
            op(Op::ShowScreen, lan, 0);
            0
        }
        C::ShowLogin => {
            op(Op::ShowScreen, login, 0);
            op(Op::ShowMotd, screens(c)[0], 0);
            0
        }
        C::OnInternet => on(internet) as isize,
        C::OnLan => on(lan) as isize,
        C::OnLogin => on(login) as isize,
        C::GameScreenType => {
            if on(internet) {
                2
            } else if on(lan) {
                if op(Op::OnLanTab, lan, 0) != 0 {
                    1
                } else if op(Op::OnDirectConnectTab, lan, 0) != 0 {
                    3
                } else {
                    0
                }
            } else {
                0
            }
        }
        C::Screen => [login, internet, lan].get(a as usize).copied().unwrap_or(0),
    }
}

/// The game's lobby container (R6 WON round 55: no C++ class): a Rust-made Container's subclass object, the
/// ScreenContainer's current screen (borrowed).
struct GameScreens {
    cur: std::cell::Cell<*mut c_void>,
}

/// LobbyContainer.cpp's look-up of the config's screen `name`: held when `fits`, else reported missing at `line`
/// (the guarded statement's answer).
fn held_screen(config: isize, name: &std::ffi::CStr, line: i32, fits: impl Fn(*mut c_void) -> bool) -> isize {
    let c = ee_won_gui::compcfg::game_child_component(config, name.to_bytes());
    if c.is_null() || !fits(c) {
        let file = c"C:\\EEX\\Empire Earth\\WONAPI\\WONLobby\\LobbyContainer.cpp";
        ee_won_gui::compcfg::raise_missing(name.to_bytes(), file, line);
        return crate::lobbyprv::EE_WON_LOBBY_THROWN;
    }
    // SAFETY: the live component
    unsafe { ee_won_net::rc::add(c) };
    c as isize
}

/// The game container's ops (ScreensHost's statements, WONLobbyPrv.cpp's until R6 WON round 55).
fn game_op(container: *mut c_void, g: &GameScreens, o: Op, x: isize, y: isize) -> isize {
    use crate::lobbyctl::{ee_won_lobbyctl_of, EeWonLobbyCtlCall, EeWonLobbyCtlKind};
    use crate::rootscreen::{ee_won_rootscreen_made_call, is_root, EeWonRootScreenCall as R};
    use ee_won_gui::compobj::EeWonCompCall as K;
    match o {
        Op::GetLogin => {
            let login = |c: *mut c_void| ee_won_lobbyctl_of(c, EeWonLobbyCtlKind::LoginScreen as u32).is_some();
            return held_screen(x, c"LoginScreen", 37, login);
        }
        Op::GetRoot if y != 0 => return held_screen(x, c"LanScreen", 39, is_root),
        Op::GetRoot => return held_screen(x, c"InternetScreen", 38, is_root),
        // `inScreen->SetVisible(false); Fn2F6140(inScreen, 3, this, 0, 0, 0, 0, 0); AddChild(inScreen)`
        Op::AddScreen => {
            crate::widgets::kcall(x, K::SetVisible, 0, 0);
            ee_won_gui::layoutobj::add_same_size(container as isize, x);
            let ct = ee_won_gui::compmem::get(container as isize).ct;
            ee_won_gui::ctobj::ct_call(ct, ee_won_gui::ctobj::EeWonCtCall::AddChild, x, 0, 0);
        }
        // SAFETY: the live container and screen; the container's current-screen member
        Op::ShowScreen => unsafe {
            ee_won_gui::ctobj::ee_won_ct_show_screen(container, g.cur.as_ptr(), x as *mut c_void, true)
        },
        Op::CurScreen => return g.cur.get() as isize,
        Op::ShowMotd => {
            if let Some(ctl) = ee_won_lobbyctl_of(x as *const c_void, u32::MAX) {
                ctl.call(EeWonLobbyCtlCall::Page, 0, 0, 0);
            }
        }
        Op::OnLanTab => return ee_won_rootscreen_made_call(x as *mut c_void, R::OnLanTab, 0),
        Op::OnDirectConnectTab => return ee_won_rootscreen_made_call(x as *mut c_void, R::OnDirectConnectTab, 0),
        // SAFETY: a held screen
        Op::Release => unsafe { ee_won_net::rc::release(x as *mut c_void) },
    }
    0
}

/// The game container's layer: LobbyContainer's InitComponent (a config init's screens).
///
/// # Safety
/// `me` the live container, `obj` its `GameScreens`; `a` the call's ComponentInit.
fn screens_layer(
    me: *mut c_void,
    obj: *mut c_void,
    k: ee_won_gui::compobj::EeWonCompCall,
    a: isize,
    _b: isize,
    _c: isize,
    done: &mut bool,
) -> isize {
    if k != ee_won_gui::compobj::EeWonCompCall::InitComponent {
        *done = false;
        return 0;
    }
    // SAFETY: the ComponentInit: its type, a config init's config after it
    let (ty, config) = unsafe { (*(a as *const i32), *((a as usize + 8) as *const isize)) };
    if ty == 2 {
        // SAFETY: the layer's object
        let g = unsafe { &*(obj as *const GameScreens) };
        call(me as usize, C::Init, config, &|o, x, y| game_op(me, g, o, x, y));
    }
    0
}

/// The container's end with its component (~LobbyContainer): its layer popped, the screens released.
///
/// # Safety
/// `obj` the container's `GameScreens`, freed once.
unsafe fn screens_sub_free(c: isize, obj: isize) {
    ee_won_gui::compkind::pop(c, Some(screens_layer));
    // SAFETY: the contract
    let g = unsafe { Box::from_raw(obj as *mut GameScreens) };
    call(c as usize, C::Drop, 0, &|o, x, y| game_op(c as *mut c_void, &g, o, x, y));
}

/// `new LobbyContainer` in the game: a Rust-made Container with its current screen and its layer. No reference to
/// it yet.
pub(crate) fn ee_won_lobbyscreens_make() -> *mut c_void {
    let c = ee_won_gui::compmade::ee_won_comp_made_new(ee_won_gui::compmade::EeWonMadeClass::Container, 0);
    let g = Box::into_raw(Box::new(GameScreens { cur: std::cell::Cell::new(std::ptr::null_mut()) }));
    ee_won_gui::compmade::set_sub(c as isize, g as isize, screens_sub_free);
    ee_won_gui::compkind::push(c as isize, Some(screens_layer), g as isize);
    c
}

/// One of the game's lobby container's calls (`container` one `ee_won_lobbyscreens_make` made; 0 for any other).
pub(crate) fn ee_won_lobbyscreens_game_call(container: *mut c_void, which: EeWonLobbyScreensCall, a: isize) -> isize {
    let g = ee_won_gui::compmade::sub_of(container as isize, screens_sub_free) as *const GameScreens;
    // SAFETY: the container's live object
    match unsafe { g.as_ref() } {
        Some(g) => call(container as usize, which, a, &|o, x, y| game_op(container, g, o, x, y)),
        None => 0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn run(c: usize, which: C, a: isize, answer: &dyn Fn(Op, isize, isize) -> isize) -> (isize, Vec<String>) {
        let log = RefCell::new(Vec::new());
        let op = |o: Op, x: isize, y: isize| {
            log.borrow_mut().push(format!("{o:?} {x} {y}"));
            answer(o, x, y)
        };
        let r = call(c, which, a, &op);
        (r, log.into_inner())
    }

    #[test]
    fn init_shows_the_login_screen_and_the_screens_answer() {
        let c = 0x1000;
        let (r, log) = run(c, C::Init, 7, &|o, _, b| match o {
            Op::GetLogin => 10,
            Op::GetRoot => 20 + b,
            _ => 0,
        });
        assert_eq!(r, 0);
        assert_eq!(
            log,
            [
                "GetLogin 7 0",
                "GetRoot 7 0",
                "GetRoot 7 1",
                "AddScreen 10 0",
                "AddScreen 20 0",
                "AddScreen 21 0",
                "ShowScreen 10 0"
            ]
        );
        assert_eq!(run(c, C::Screen, 2, &|_, _, _| 0).0, 21);
        assert_eq!(run(c, C::OnLan, 0, &|o, _, _| (o == Op::CurScreen) as isize * 21).0, 1);
        let lan_direct = |o: Op, _: isize, _: isize| match o {
            Op::CurScreen => 21,
            Op::OnDirectConnectTab => 1,
            _ => 0,
        };
        assert_eq!(run(c, C::GameScreenType, 0, &lan_direct).0, 3);
        assert_eq!(run(c, C::GameScreenType, 0, &|o, _, _| (o == Op::CurScreen) as isize * 20).0, 2);
        let (_, log) = run(c, C::ShowLogin, 0, &|_, _, _| 0);
        assert_eq!(log, ["ShowScreen 10 0", "ShowMotd 10 0"]);
        let (_, log) = run(c, C::Drop, 0, &|_, _, _| 0);
        assert_eq!(log, ["Release 21 0", "Release 20 0", "Release 10 0"]);
        assert_eq!(run(c, C::Screen, 0, &|_, _, _| 0).0, 0);
    }

    #[test]
    fn a_missing_screen_is_null_and_no_screen_is_shown_without_init() {
        let c = 0x2000;
        // no screen yet and none shown: the null screen is the shown one, as the original's compare
        assert_eq!(run(c, C::OnLogin, 0, &|_, _, _| 0).0, 1);
        assert_eq!(run(c, C::OnLogin, 0, &|_, _, _| 9).0, 0);
        let (r, log) = run(c, C::Init, 1, &|o, _, _| {
            if o == Op::GetRoot {
                crate::lobbyprv::EE_WON_LOBBY_THROWN
            } else {
                5
            }
        });
        assert_eq!((r, log.len()), (crate::lobbyprv::EE_WON_LOBBY_THROWN, 2));
        run(c, C::Drop, 0, &|_, _, _| 0);
    }
}
