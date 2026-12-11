//! The lobby's root screen (RootScreen.cpp, R6 WON round 32): the Internet and LAN screens' tab control (lobby or
//! LAN and direct connect, game, help, news) and the lower bar's layout, whole in Rust. The C++ class keeps its
//! members (the held controls, the tab ids, the flags) and its vtable; every method is one forward to
//! [`ee_won_rootscreen_call`], and each C++ statement the bodies ran is one op of the screen's host (`RootHost` in
//! RootScreen.cpp), in the original's order. The function-local statics (the banner's height, the SWAT resize's
//! flag and old height) are this module's.
//!
//! Reach: the LAN screen is a RootScreen (the LAN game and the tour lay it out, join and leave its game tab); the
//! Internet screen's branches and the SWAT resize (no layout defines SWATUJDEF) run only in the unit tests.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};

use ee_won_gui::compmem as m;
use ee_won_gui::compobj::EeWonCompCall as K;

/// The screen's scalar members (`FieldGet` / `FieldSet`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonRootScreenField {
    /// `mIsLan` (0 or 1).
    IsLan = 0,
    /// `mHideLowerControls` (0 or 1).
    HideLowerControls,
    /// `mIsSwat` (0 or 1).
    IsSwat,
    /// `mLastJoinTab`.
    LastJoinTab,
    /// `mGameTab`.
    GameTab,
    /// `mDirectConnectTab`.
    DirectConnectTab,
    /// `mLanTab`.
    LanTab,
    /// `mLobbyTab`.
    LobbyTab,
    /// `mRoomSpecFlags`.
    RoomSpecFlags,
}

/// The screen's scalar members as the C++ class holds them (R6 WON lobby and network round 41: RootScreen's
/// record, `mFields`), read and written here in the game (`ee_won_rootscreen_game_call`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonRootScreenFields {
    pub is_lan: bool,
    pub hide_lower_controls: bool,
    pub is_swat: bool,
    pub last_join_tab: i32,
    /// not set by the constructor (the original's left it uninitialized; the C++ record starts zeroed)
    pub game_tab: i32,
    pub direct_connect_tab: i32,
    pub lan_tab: i32,
    pub lobby_tab: i32,
    pub room_spec_flags: i32,
}

impl EeWonRootScreenFields {
    /// `FieldGet` (`set`: `FieldSet` with `v` first): the member's value.
    fn field(&mut self, f: u32, set: Option<isize>) -> isize {
        let b = |m: &mut bool| {
            if let Some(v) = set {
                *m = v != 0;
            }
            *m as isize
        };
        let i = |m: &mut i32| {
            if let Some(v) = set {
                *m = v as i32;
            }
            *m as isize
        };
        match f {
            0 => b(&mut self.is_lan),
            1 => b(&mut self.hide_lower_controls),
            2 => b(&mut self.is_swat),
            3 => i(&mut self.last_join_tab),
            4 => i(&mut self.game_tab),
            5 => i(&mut self.direct_connect_tab),
            6 => i(&mut self.lan_tab),
            7 => i(&mut self.lobby_tab),
            8 => i(&mut self.room_spec_flags),
            _ => 0,
        }
    }
}

/// The lower bar's held controls (`Part*` ops).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonRootScreenPart {
    /// `mLowerLayoutPoint`.
    LowerLayoutPoint = 0,
    /// `mLowerDivider`.
    LowerDivider,
    /// `mSierraLogo`.
    SierraLogo,
    /// `mLowerBanner`.
    LowerBanner,
    /// `mLowerBannerFrame`.
    LowerBannerFrame,
    /// `mBackButton`.
    BackButton,
}

/// The host's ops: each one C++ statement.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonRootScreenOp {
    /// the member `a` (`EeWonRootScreenField`).
    FieldGet = 1,
    /// the member `a` = `b`.
    FieldSet,
    /// `mTabCtrl->GetCurTabId()`.
    TabCurId,
    /// `mTabCtrl->EnableTab(a, b != 0)`.
    TabEnable,
    /// `mTabCtrl->SetCurTab(a, true)`.
    TabSetCur,
    /// `mTabCtrl->SetCurTabByName(LobbyGetTabSelect(), true)`.
    TabSetCurByPref,
    /// `mTabCtrl->GetTabIdForContainer(sRootTab.get())` (the tab the last `Find*Tab` found).
    TabIdOfFound,
    /// `sRootTab = NULL` (InitComponent's local going out of scope).
    TabFoundClear,
    /// the part `a` (`EeWonRootScreenPart`) is not NULL.
    PartExists,
    /// `part->SetVisible(b != 0)`.
    PartSetVisible,
    /// `part->Height()`.
    PartHeight,
    /// `part->Width()`.
    PartWidth,
    /// `part->Left()`.
    PartLeft,
    /// `part->SetPos(b, c)`.
    PartSetPos,
    /// `part->SetSize(b, c)`.
    PartSetSize,
    /// `mLowerBannerFrame->mThickness`.
    FrameThickness,
    /// `Container::Virtual08()`.
    BaseSizeChanged,
    /// `this->Height()`.
    Height,
    /// `this->Relayout()`.
    Relayout,
    /// `Component::HandleComponentEvent((ComponentEvent*)a)`.
    BaseEvent,
    /// `((ComponentEvent*)a)->GetControlId()`.
    EventControlId,
    /// `((ComponentEvent*)a)->mComponent == mTabCtrl.get()`.
    EventFromTabs,
    /// `GetMyLobbyGame()`.
    MyGame,
    /// `((LobbyGame*)a)->MatchesRoomSpec(b)`.
    GameMatches,
    /// `LobbyGetCrossPromotion()`.
    CrossPromotion,
    /// `LobbySaveUserPrefs(false)`.
    SaveUserPrefs,
    /// `mHelpTab->ResetBrowser()`.
    HelpReset,
    /// `mNewsTab.get() != NULL`.
    NewsExists,
    /// `mNewsTab->ResetBrowser()`.
    NewsReset,
    /// `((ComponentInit*)a)->mType`.
    InitType,
    /// `static_cast<ComponentConfigInit*>(a)->mConfig`.
    InitConfig,
    /// `((ComponentConfig*)a)->Fn386860("SWATUJDEF") != NULL`.
    ConfigHasSwat,
    /// `SafeGetComponent(a, mTabCtrl, "TabCtrl", __FILE__, 79)`.
    FindTabCtrl,
    /// `SafeGetComponent(a, mLowerLayoutPoint, "LowerLayoutPoint", __FILE__, 80)`.
    FindLowerLayoutPoint,
    /// `SafeGetShell(a, mLowerDivider, MsSeperator, "LowerDivider", __FILE__, 81)`.
    FindLowerDivider,
    /// `SafeGetComponent(a, mSierraLogo, "SierraLogo", __FILE__, 82)`.
    FindSierraLogo,
    /// `SafeGetComponent(a, mLowerBanner, "LowerBanner", __FILE__, 83)`.
    FindLowerBanner,
    /// `SafeGetComponent(a, mLowerBannerFrame, "LowerBannerFrame", __FILE__, 84)`.
    FindLowerBannerFrame,
    /// `SafeGetComponent(a, mBackButton, "BackButton", __FILE__, 85)`.
    FindBackButton,
    /// `SafeGetComponent(a, mHelpTab, "HelpTab", __FILE__, 86)`.
    FindHelpTab,
    /// `SafeGetComponent(a, sRootTab, "GameTab", __FILE__, 89)`.
    FindGameTab,
    /// `SafeGetComponent(a, mNewsTab, "NewsTab", __FILE__, 95)`.
    FindNewsTab,
    /// `SafeGetComponent(a, sRootTab, "LobbyTab", __FILE__, 96)`.
    FindLobbyTab,
    /// `SafeGetComponent(a, sRootTab, "LanTab", __FILE__, 101)`.
    FindLanTab,
    /// `SafeGetComponent(a, sRootTab, "DirectConnectTab", __FILE__, 102)`.
    FindDirectConnectTab,
    /// `this->BroadcastEventDown(SetRoomSpecFlagsEvent(a))`.
    BroadcastRoomSpec,
    /// `this->SubscribeToBroadcast(1)`.
    Subscribe,
    /// `sRootWindow->GetRect(sRootWindowRect, false)`.
    WindowRectGet,
    /// `sRootWindow->GetRect(sRootClientRect, true)`.
    ClientRectGet,
    /// `sRootWindowRect.height`.
    WindowHeight,
    /// `sRootClientRect.height`.
    ClientHeight,
    /// `sRootWindow->SetPosSize(sRootWindowRect.x, sRootWindowRect.y, sRootWindowRect.width, a)`.
    WindowSetHeight,
    /// `sRootWindow = GetRoot()` (the SWAT resize's `aWindow`, read once: R6 WON round 33's golden).
    WindowGet,
}

/// The calls in (`ee_won_rootscreen_call`).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonRootScreenCall {
    /// The constructor's body (`a`: is the LAN screen).
    Construct = 1,
    /// `InitComponent(*(ComponentInit*)a)`.
    InitComponent,
    /// `Virtual08()` (SizeChanged).
    SizeChanged,
    /// `HandleComponentEvent((ComponentEvent*)a)`, its type `b`.
    Event,
    /// `OnDirectConnectTab()`.
    OnDirectConnectTab,
    /// `OnLanTab()`.
    OnLanTab,
    /// `EnterGameTab(a != 0)`.
    EnterGameTab,
    /// `ShowLobbyTab()`.
    ShowLobbyTab,
    /// `HandleJoinedGame()`.
    JoinedGame,
    /// `HandleLeftGame()`.
    LeftGame,
    /// `HandleEnteredScreen()`.
    EnteredScreen,
    /// `HandleTabCtrlTabSelected((ComponentEvent*)a)`.
    TabSelected,
}

use EeWonRootScreenField as F;
use EeWonRootScreenOp as Op;
use EeWonRootScreenPart as P;

/// `Virtual08`'s `static int aBannerHeight` (read from the layout on the first call that shows the bar).
static BANNER_HEIGHT: AtomicI32 = AtomicI32::new(0);
static BANNER_HEIGHT_SET: AtomicBool = AtomicBool::new(false);
/// `HandleTabCtrlTabSelected`'s `static bool aResized` and `static int aOldHeight`.
static RESIZED: AtomicBool = AtomicBool::new(false);
static OLD_HEIGHT: AtomicI32 = AtomicI32::new(0);

/// The lobby events the screen handles (WONLobbyEvents.h's ids).
const EVENT_ENTERED_SCREEN: i32 = 100014;
const EVENT_JOINED_GAME: i32 = 100029;
const EVENT_LEFT_GAME: i32 = 100032;

struct Screen<'a> {
    host: &'a dyn Fn(Op, isize, isize, isize) -> isize,
}

impl Screen<'_> {
    fn op(&self, op: Op, a: isize, b: isize, c: isize) -> isize {
        // the game's event's control id read in place (R6 WON GUI round 40: lobbytext.rs)
        if op == Op::EventControlId {
            if let Some(r) = crate::lobbytext::event_control_id(a) {
                return r;
            }
        }
        (self.host)(op, a, b, c)
    }
    fn on(&self, op: Op) -> isize {
        self.op(op, 0, 0, 0)
    }
    fn get(&self, f: F) -> i32 {
        self.op(Op::FieldGet, f as isize, 0, 0) as i32
    }
    fn set(&self, f: F, v: i32) {
        self.op(Op::FieldSet, f as isize, v as isize, 0);
    }
    fn part(&self, op: Op, p: P) -> i32 {
        self.op(op, p as isize, 0, 0) as i32
    }
    fn visible(&self, p: P, v: bool) {
        self.op(Op::PartSetVisible, p as isize, v as isize, 0);
    }
    fn cur_tab(&self) -> i32 {
        self.on(Op::TabCurId) as i32
    }

    fn construct(&self, lan: bool) {
        self.set(F::IsLan, lan as i32);
        self.set(F::RoomSpecFlags, if lan { 8 } else { 4 });
        // `mLobbyTab = mLanTab = mDirectConnectTab = mLastJoinTab = -1` (assigned right to left)
        for f in [F::LastJoinTab, F::DirectConnectTab, F::LanTab, F::LobbyTab] {
            self.set(f, -1);
        }
        self.set(F::HideLowerControls, 0);
        self.set(F::IsSwat, 0);
    }

    fn enter_game_tab(&self, enter: bool) {
        let game = self.get(F::GameTab) as isize;
        if enter {
            self.op(Op::TabEnable, game, 1, 0);
            if self.cur_tab() as isize != game {
                self.set(F::LastJoinTab, self.cur_tab());
                self.op(Op::TabSetCur, game, 0, 0);
            }
        } else {
            if self.cur_tab() as isize == game {
                self.op(Op::TabSetCur, self.get(F::LastJoinTab) as isize, 0, 0);
            }
            self.op(Op::TabEnable, game, 0, 0);
        }
    }

    fn joined_game(&self) {
        let game = self.on(Op::MyGame);
        if game != 0 && self.op(Op::GameMatches, game, self.get(F::RoomSpecFlags) as isize, 0) != 0 {
            self.enter_game_tab(true);
        }
    }

    fn size_changed(&self) {
        if self.part(Op::PartExists, P::LowerLayoutPoint) != 0 {
            let place = |y: i32| {
                let x = self.part(Op::PartLeft, P::LowerLayoutPoint);
                self.op(Op::PartSetPos, P::LowerLayoutPoint as isize, x as isize, y as isize);
            };
            if self.get(F::HideLowerControls) != 0 {
                for p in [P::LowerDivider, P::SierraLogo, P::LowerBanner, P::LowerBannerFrame, P::BackButton] {
                    self.visible(p, false);
                }
                place(self.on(Op::Height) as i32);
                self.on(Op::BaseSizeChanged);
                return;
            }
            if !BANNER_HEIGHT_SET.load(Ordering::Relaxed) {
                BANNER_HEIGHT.store(self.part(Op::PartHeight, P::LowerBanner), Ordering::Relaxed);
                BANNER_HEIGHT_SET.store(true, Ordering::Relaxed);
            }
            let banner = BANNER_HEIGHT.load(Ordering::Relaxed);
            self.visible(P::LowerDivider, true);
            self.visible(P::SierraLogo, true);
            self.visible(P::BackButton, true);
            let mut lower = self.part(Op::PartHeight, P::LowerDivider);
            let size = |h: i32| {
                let w = self.part(Op::PartWidth, P::LowerBanner);
                self.op(Op::PartSetSize, P::LowerBanner as isize, w as isize, h as isize);
            };
            if self.on(Op::CrossPromotion) != 0 {
                self.visible(P::LowerBannerFrame, true);
                self.visible(P::LowerBanner, true);
                size(banner);
                let thickness = self.on(Op::FrameThickness) as i32;
                lower = lower.wrapping_add(banner.wrapping_add(thickness.wrapping_mul(2)));
            } else {
                self.visible(P::LowerBannerFrame, false);
                self.visible(P::LowerBanner, false);
                let mut h = self.part(Op::PartHeight, P::BackButton);
                if self.part(Op::PartHeight, P::SierraLogo) > h {
                    h = self.part(Op::PartHeight, P::SierraLogo);
                }
                lower = lower.wrapping_add(h);
                size(h);
            }
            let height = self.on(Op::Height) as i32;
            let divider = self.part(Op::PartHeight, P::LowerDivider);
            place(height.wrapping_sub(divider.wrapping_sub(2) / 2).wrapping_sub(lower));
        }
        self.on(Op::BaseSizeChanged);
    }

    fn event(&self, event: isize, ty: i32) {
        use ee_won_gui::guihost::{ee_won_gui_event_type, EeWonGuiEvent as E};
        match ty {
            t if t == ee_won_gui_event_type(E::TabCtrlTabSelected) => self.tab_selected(event),
            t if t == ee_won_gui_event_type(E::ButtonPressed) => {
                if self.op(Op::EventControlId, event, 0, 0) == 3 {
                    self.on(Op::Relayout);
                    return;
                }
            }
            EVENT_ENTERED_SCREEN => return self.entered_screen(),
            EVENT_JOINED_GAME => return self.joined_game(),
            EVENT_LEFT_GAME => return self.enter_game_tab(false),
            _ => {}
        }
        self.op(Op::BaseEvent, event, 0, 0);
    }

    fn entered_screen(&self) {
        self.on(Op::HelpReset);
        if self.on(Op::NewsExists) != 0 {
            self.on(Op::NewsReset);
        }
        self.on(Op::TabSetCurByPref);
    }

    fn init(&self, init: isize) {
        if self.op(Op::InitType, init, 0, 0) != 2 {
            return;
        }
        let config = self.op(Op::InitConfig, init, 0, 0);
        let find = |op: Op| self.op(op, config, 0, 0);
        self.set(F::IsSwat, (find(Op::ConfigHasSwat) != 0) as i32);
        for op in [
            Op::FindTabCtrl,
            Op::FindLowerLayoutPoint,
            Op::FindLowerDivider,
            Op::FindSierraLogo,
            Op::FindLowerBanner,
            Op::FindLowerBannerFrame,
            Op::FindBackButton,
            Op::FindHelpTab,
        ] {
            find(op);
        }
        let tab = |op: Op, f: F| {
            find(op);
            self.set(f, self.on(Op::TabIdOfFound) as i32);
        };
        tab(Op::FindGameTab, F::GameTab);
        self.op(Op::TabEnable, self.get(F::GameTab) as isize, 0, 0);
        if self.get(F::IsLan) == 0 {
            find(Op::FindNewsTab);
            tab(Op::FindLobbyTab, F::LobbyTab);
            self.op(Op::BroadcastRoomSpec, 4, 0, 0);
        } else {
            tab(Op::FindLanTab, F::LanTab);
            tab(Op::FindDirectConnectTab, F::DirectConnectTab);
            self.op(Op::BroadcastRoomSpec, 8, 0, 0);
        }
        self.op(Op::Subscribe, 0, 0, 0);
        self.on(Op::TabFoundClear);
    }

    fn tab_selected(&self, event: isize) {
        if self.op(Op::EventFromTabs, event, 0, 0) == 0 {
            return;
        }
        if self.get(F::IsSwat) != 0 {
            self.on(Op::WindowGet);
            self.on(Op::WindowRectGet);
            self.on(Op::ClientRectGet);
            let window = self.on(Op::WindowHeight) as i32;
            let client = self.on(Op::ClientHeight) as i32;
            if self.cur_tab() == 2 {
                self.set(F::HideLowerControls, 1);
                OLD_HEIGHT.store(window, Ordering::Relaxed);
                RESIZED.store(true, Ordering::Relaxed);
                self.op(Op::WindowSetHeight, window.wrapping_sub(client).wrapping_add(150) as isize, 0, 0);
            } else if RESIZED.load(Ordering::Relaxed) {
                self.set(F::HideLowerControls, 0);
                RESIZED.store(false, Ordering::Relaxed);
                self.op(Op::WindowSetHeight, OLD_HEIGHT.load(Ordering::Relaxed) as isize, 0, 0);
            }
            self.on(Op::Relayout);
        }
        self.on(Op::SaveUserPrefs);
    }

    fn call(&self, call: EeWonRootScreenCall, a: isize, b: isize) -> isize {
        type C = EeWonRootScreenCall;
        match call {
            C::Construct => self.construct(a != 0),
            C::InitComponent => self.init(a),
            C::SizeChanged => self.size_changed(),
            C::Event => self.event(a, b as i32),
            C::OnDirectConnectTab => {
                return (self.get(F::IsLan) != 0 && self.cur_tab() == self.get(F::DirectConnectTab)) as isize
            }
            C::OnLanTab => return (self.get(F::IsLan) != 0 && self.cur_tab() == self.get(F::LanTab)) as isize,
            C::EnterGameTab => self.enter_game_tab(a != 0),
            C::ShowLobbyTab => {
                self.op(Op::TabSetCur, self.get(F::LobbyTab) as isize, 0, 0);
            }
            C::JoinedGame => self.joined_game(),
            C::LeftGame => self.enter_game_tab(false),
            C::EnteredScreen => self.entered_screen(),
            C::TabSelected => self.tab_selected(a),
        }
        0
    }
}

/// Where RectangleComponent3D keeps its `mThickness`.
const RECT3D_THICKNESS_AT: usize = 84;

/// A void call's answer.
fn zero(_: isize) -> isize {
    0
}

/// The game's root screen (R6 WON round 55: no C++ class): a Rust-made Container's subclass object with the
/// original's members, the scalars `fields`, the held controls (`mTabCtrl`, `mHelpTab`, `mNewsTab`) and the lower
/// bar's six parts in `EeWonRootScreenPart` order.
struct GameRoot {
    fields: ee_won_core::handles::StateCell<EeWonRootScreenFields>,
    tab_ctrl: ee_won_core::handles::SyncCell<isize>,
    help_tab: ee_won_core::handles::SyncCell<isize>,
    news_tab: ee_won_core::handles::SyncCell<isize>,
    parts: [ee_won_core::handles::SyncCell<isize>; 6],
}
use std::sync::atomic::AtomicIsize;
use std::sync::Arc;

/// InitComponent's local tab (held) and the SWAT resize's window and heights (RootScreen.cpp's locals).
static FOUND_TAB: AtomicIsize = AtomicIsize::new(0);
static WINDOW: AtomicIsize = AtomicIsize::new(0);
static WINDOW_RECT: std::sync::Mutex<[i32; 4]> = std::sync::Mutex::new([0; 4]);
static CLIENT_HEIGHT: AtomicI32 = AtomicI32::new(0);

/// A `SmartPtr` assignment: the new object held, then the old one released.
fn assign(slot: &ee_won_core::handles::SyncCell<isize>, v: isize) {
    if v != 0 {
        crate::hostops::rc(true, v);
    }
    let old = slot.replace(v);
    if old != 0 {
        crate::hostops::rc(false, old);
    }
}

/// The static tab's assignment.
fn assign_found(v: isize) {
    let c = ee_won_core::handles::SyncCell::new(FOUND_TAB.load(Ordering::Relaxed));
    assign(&c, v);
    FOUND_TAB.store(v, Ordering::Relaxed);
}

/// The config's named component when `fits` it, else reported missing (RootScreen.cpp's line) and 0.
fn find(config: isize, name: &std::ffi::CStr, line: i32, fits: impl Fn(*mut c_void) -> bool) -> isize {
    let c = ee_won_gui::compcfg::game_child_component(config, name.to_bytes());
    if !c.is_null() && fits(c) {
        return c as isize;
    }
    ee_won_gui::compcfg::raise_missing(
        name.to_bytes(),
        c"C:\\EEX\\Empire Earth\\WONAPI\\WONLobby\\RootScreen.cpp",
        line,
    );
    0
}

/// The tab control's call (`WONTabCall`).
fn tab(root: &GameRoot, call: ee_won_gui::tabobj::EeWonTabCall, a: isize, b: isize) -> isize {
    ee_won_gui::registry::lookup_arc::<ee_won_gui::tabobj::EeWonTabCtrl>(root.tab_ctrl.get())
        .map_or(0, |t| t.call(call, a, b))
}

/// A browser tab's `ResetBrowser()`.
fn reset_browser(c: isize) {
    if let Some(ctl) = crate::lobbyctl::ee_won_lobbyctl_of(c as *const c_void, u32::MAX) {
        ctl.call(crate::lobbyctl::EeWonLobbyCtlCall::ResetBrowser, 0, 0, 0);
    }
}

/// One call on the game's screen `screen` (its Rust-made Container) with its members `root`: RootHost's statements
/// (WONLobbyPrv.cpp's until R6 WON round 55).
fn game_call(screen: *mut c_void, root: &GameRoot, call: EeWonRootScreenCall, a: isize, b: isize) -> isize {
    use ee_won_gui::compmade::{ee_won_comp_made_is, EeWonMadeClass as M};
    use ee_won_gui::tabobj::EeWonTabCall as T;
    let s = screen as isize;
    let part = |p: isize| root.parts[p as usize].get();
    let any = |_: *mut c_void| true;
    let container = |c: *mut c_void| m::get(c as isize).ct != 0;
    let out = |op: Op, a: isize, b: isize, c: isize| match op {
        Op::FieldGet => root.fields.borrow_mut().field(a as u32, None),
        Op::FieldSet => root.fields.borrow_mut().field(a as u32, Some(b)),
        // `GetMyLobbyGame()` (the staging logic's slot; null without a lobby)
        Op::MyGame => crate::lobbyprv::my_game().unwrap_or(0),
        Op::PartExists => (part(a) != 0) as isize,
        Op::PartSetVisible => zero(crate::widgets::kcall(part(a), K::SetVisible, (b != 0) as isize, 0)),
        Op::PartHeight => m::height(part(a)) as isize,
        Op::PartWidth => m::width(part(a)) as isize,
        Op::PartLeft => m::left(part(a)) as isize,
        Op::PartSetPos => zero(crate::widgets::kcall(part(a), K::SetPos, b as i32 as isize, c as i32 as isize)),
        Op::PartSetSize => zero(crate::widgets::kcall(part(a), K::SetSize, b as i32 as isize, c as i32 as isize)),
        // `mLowerBannerFrame->mThickness`
        Op::FrameThickness => {
            let frame = part(P::LowerBannerFrame as isize) as usize;
            // SAFETY: the screen's live frame (the original dereferenced it too): its int at RECT3D_THICKNESS_AT
            unsafe { *((frame + RECT3D_THICKNESS_AT) as *const i32) as isize }
        }
        Op::Height => m::height(s) as isize,
        Op::Relayout => crate::widgets::relayout(s).unwrap_or(0),
        Op::TabCurId => tab(root, T::GetField, ee_won_gui::tabobj::EeWonTabField::CurTabId as isize, 0) as i32 as isize,
        Op::TabEnable => zero(tab(root, T::EnableTab, a as i32 as isize, (b != 0) as isize)),
        Op::TabSetCur => zero(tab(root, T::SetCurTab, a as i32 as isize, 1)),
        // `SetCurTabByName(LobbyGetTabSelect(), true)`
        Op::TabSetCurByPref => {
            use crate::persistobj::{game_text_out, EeWonPersistCall as PC};
            let t = game_text_out(PC::Text, crate::prefsobj::EeWonPrefsText::TabSelect as i64, 0).unwrap_or(0);
            tab(root, T::SetCurTabByName, &t as *const isize as isize, 1);
            crate::lobbytext::release(t);
            0
        }
        Op::TabIdOfFound => tab(root, T::GetTabIdForContainer, FOUND_TAB.load(Ordering::Relaxed), 0) as i32 as isize,
        Op::TabFoundClear => zero({
            assign_found(0);
            0
        }),
        Op::BaseSizeChanged => zero(ee_won_gui::compobj::ee_won_comp_base(screen, K::SizeChanged, 0, 0, 0)),
        Op::BaseEvent => zero(ee_won_gui::compobj::ee_won_comp_base(screen, K::HandleEvent, a, 0, 0)),
        Op::EventFromTabs => {
            // SAFETY: a live ComponentEvent: its record at `mEv`
            let r = unsafe {
                *((a as usize + ee_won_gui::compobj::EE_WON_COMP_EVENT_AT)
                    as *const ee_won_gui::compobj::EeWonCompEventRec)
            };
            (r.comp == root.tab_ctrl.get()) as isize
        }
        Op::GameMatches => {
            (crate::modelobj::call(a, crate::modelobj::EeWonModelCall::GameMatchesRoomSpec, b as i32 as isize, 0, 0)
                != 0) as isize
        }
        Op::CrossPromotion => {
            let f = crate::prefsobj::EeWonPrefsFlag::CrossPromotion as i64;
            (crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::Flag, f, 0) != 0) as isize
        }
        Op::SaveUserPrefs => zero(crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::SaveUser, 0, 0)),
        Op::HelpReset => zero({
            reset_browser(root.help_tab.get());
            0
        }),
        Op::NewsExists => (root.news_tab.get() != 0) as isize,
        Op::NewsReset => zero({
            reset_browser(root.news_tab.get());
            0
        }),
        // SAFETY (both): `a` the call's ComponentInit (a config init's config after its type)
        Op::InitType => unsafe { *(a as *const i32) as isize },
        Op::InitConfig => unsafe { *((a as usize + 8) as *const isize) },
        Op::ConfigHasSwat => (!ee_won_gui::compcfg::game_child_component(a, b"SWATUJDEF").is_null()) as isize,
        Op::FindTabCtrl => zero({
            assign(&root.tab_ctrl, find(a, c"TabCtrl", 79, |c| ee_won_comp_made_is(c, M::TabCtrl)));
            0
        }),
        Op::FindLowerLayoutPoint => zero({
            assign(&root.parts[P::LowerLayoutPoint as usize], find(a, c"LowerLayoutPoint", 80, any));
            0
        }),
        Op::FindLowerDivider => zero({
            let sep = |c: *mut c_void| {
                ee_won_gui::registry::lookup::<ee_won_gui::shell::EeWonShell>(c as isize)
                    .is_some_and(|s| s.kind() == ee_won_gui::shell::EeWonShellKind::MsSeperator)
            };
            assign(&root.parts[P::LowerDivider as usize], find(a, c"LowerDivider", 81, sep));
            0
        }),
        Op::FindSierraLogo => zero({
            assign(&root.parts[P::SierraLogo as usize], find(a, c"SierraLogo", 82, any));
            0
        }),
        Op::FindLowerBanner => zero({
            assign(&root.parts[P::LowerBanner as usize], find(a, c"LowerBanner", 83, any));
            0
        }),
        Op::FindLowerBannerFrame => zero({
            let frame = find(a, c"LowerBannerFrame", 84, |c| ee_won_comp_made_is(c, M::Rectangle3D));
            assign(&root.parts[P::LowerBannerFrame as usize], frame);
            0
        }),
        Op::FindBackButton => zero({
            assign(&root.parts[P::BackButton as usize], find(a, c"BackButton", 85, any));
            0
        }),
        Op::FindHelpTab | Op::FindNewsTab => zero({
            let browser = |c: *mut c_void| {
                crate::lobbyctl::ee_won_lobbyctl_of(c, crate::lobbyctl::EeWonLobbyCtlKind::Browser as u32).is_some()
            };
            if op == Op::FindHelpTab {
                assign(&root.help_tab, find(a, c"HelpTab", 86, browser));
            } else {
                assign(&root.news_tab, find(a, c"NewsTab", 95, browser));
            }
            0
        }),
        Op::FindGameTab => zero({
            assign_found(find(a, c"GameTab", 89, container));
            0
        }),
        Op::FindLobbyTab => zero({
            assign_found(find(a, c"LobbyTab", 96, container));
            0
        }),
        Op::FindLanTab => zero({
            assign_found(find(a, c"LanTab", 101, container));
            0
        }),
        Op::FindDirectConnectTab => zero({
            assign_found(find(a, c"DirectConnectTab", 102, container));
            0
        }),
        // `BroadcastEventDown(SetRoomSpecFlagsEvent(a))`
        Op::BroadcastRoomSpec => {
            let e = crate::ctlgame::new_event(
                crate::lobbyids::LobbyEvent_SetRoomSpecFlags,
                crate::lobbyevt::EeWonLobbyEvtKind::SetRoomSpecFlags,
                &[a as i32 as isize],
            );
            zero(crate::widgets::kcall(s, K::BroadcastDown, e, 0))
        }
        Op::Subscribe => zero(crate::widgets::kcall(s, K::Subscribe, 1, 0)),
        Op::WindowGet => zero({
            WINDOW.store(crate::widgets::kcall(s, K::Root, 0, 0), Ordering::Relaxed);
            0
        }),
        Op::WindowRectGet => zero({
            let r = ee_won_gui::gamewin::window_rect(WINDOW.load(Ordering::Relaxed), false);
            *WINDOW_RECT.lock().unwrap_or_else(|e| e.into_inner()) = [r.x, r.y, r.w, r.h];
            0
        }),
        Op::ClientRectGet => zero({
            let r = ee_won_gui::gamewin::window_rect(WINDOW.load(Ordering::Relaxed), true);
            CLIENT_HEIGHT.store(r.h, Ordering::Relaxed);
            0
        }),
        Op::WindowHeight => WINDOW_RECT.lock().unwrap_or_else(|e| e.into_inner())[3] as isize,
        Op::ClientHeight => CLIENT_HEIGHT.load(Ordering::Relaxed) as isize,
        Op::WindowSetHeight => zero({
            let [x, y, w, _] = *WINDOW_RECT.lock().unwrap_or_else(|e| e.into_inner());
            let r = ee_won_gui::guictl::EeWonRect4 { x, y, w, h: a as i32 };
            ee_won_gui::gamewin::window_set_pos_size(WINDOW.load(Ordering::Relaxed), r);
            0
        }),
        // (the screen's own op: `Screen::op` answers the game's event's control id before this)
        Op::EventControlId => 0,
    };
    Screen { host: &out }.call(call, a, b)
}

/// The game's screen's layer: RootScreen's InitComponent, SizeChanged and HandleComponentEvent.
fn root_layer(me: isize, root: &GameRoot, k: K, [a, _b, _c]: [isize; 3], done: &mut bool) -> isize {
    let me = me as *mut c_void;
    match k {
        K::InitComponent => game_call(me, root, EeWonRootScreenCall::InitComponent, a, 0),
        K::SizeChanged => game_call(me, root, EeWonRootScreenCall::SizeChanged, 0, 0),
        K::HandleEvent => {
            // SAFETY: a live ComponentEvent: its record at `mEv`
            let r = unsafe {
                *((a as usize + ee_won_gui::compobj::EE_WON_COMP_EVENT_AT)
                    as *const ee_won_gui::compobj::EeWonCompEventRec)
            };
            game_call(me, root, EeWonRootScreenCall::Event, a, r.kind as isize)
        }
        _ => {
            *done = false;
            0
        }
    }
}

/// The screen's end with its component (~RootScreen): its layer popped, the held members released in reverse
/// order, the object freed.
fn root_sub_free(c: isize, root: Arc<GameRoot>) {
    ee_won_gui::compkind::pop_arc::<GameRoot>(c);
    for p in root.parts.iter().rev() {
        assign(p, 0);
    }
    assign(&root.news_tab, 0);
    assign(&root.help_tab, 0);
    assign(&root.tab_ctrl, 0);
}

/// `new RootScreen(lan)` in the game: a Rust-made Container with its members, its layer and its constructor run.
/// No reference to it yet.
pub(crate) fn make(lan: bool) -> isize {
    let c = ee_won_gui::compmade::ee_won_comp_made_new(ee_won_gui::compmade::EeWonMadeClass::Container, 0);
    let root = Arc::new(GameRoot {
        fields: Default::default(),
        tab_ctrl: ee_won_core::handles::SyncCell::new(0),
        help_tab: ee_won_core::handles::SyncCell::new(0),
        news_tab: ee_won_core::handles::SyncCell::new(0),
        parts: Default::default(),
    });
    ee_won_gui::compmade::set_sub_arc(c as isize, Arc::clone(&root), root_sub_free);
    ee_won_gui::compkind::push_arc(c as isize, &root, root_layer);
    game_call(c, &root, EeWonRootScreenCall::Construct, isize::from(lan), 0);
    c as isize
}

/// Whether the component `c` is a game root screen (`dynamic_cast<RootScreen*>`).
pub(crate) fn is_root(c: *mut c_void) -> bool {
    ee_won_gui::compmade::sub_of_arc::<GameRoot>(c as isize).is_some()
}

/// A method of the game's root screen `screen` (one `make` made; 0 for any other component): `OnDirectConnectTab`,
/// `OnLanTab`, `EnterGameTab(a)`, `ShowLobbyTab`.
pub(crate) fn ee_won_rootscreen_made_call(screen: *mut c_void, call: EeWonRootScreenCall, a: isize) -> isize {
    match ee_won_gui::compmade::sub_of_arc::<GameRoot>(screen as isize) {
        Some(root) => game_call(screen, &root, call, a, 0),
        None => 0,
    }
}

/// The active tab id of a game root screen's `TabCtrl` (`None` when not a root screen or no `TabCtrl`).
pub(crate) fn cur_tab_id(screen: isize) -> Option<i32> {
    let root = ee_won_gui::compmade::sub_of_arc::<GameRoot>(screen)?;
    let id =
        tab(&root, ee_won_gui::tabobj::EeWonTabCall::GetField, ee_won_gui::tabobj::EeWonTabField::CurTabId as isize, 0);
    Some(id as i32)
}

/// Switches a game root screen's `TabCtrl` to `tab_id` (`send_event = true`).
pub(crate) fn set_cur_tab(screen: isize, tab_id: i32) -> bool {
    let Some(root) = ee_won_gui::compmade::sub_of_arc::<GameRoot>(screen) else {
        return false;
    };
    tab(&root, ee_won_gui::tabobj::EeWonTabCall::SetCurTab, tab_id as isize, 1);
    true
}

/// The `HelpTab` (`GameBrowserCtrl`) component of a game root screen (`None` if unset).
pub(crate) fn help_tab_component(screen: isize) -> Option<isize> {
    let root = ee_won_gui::compmade::sub_of_arc::<GameRoot>(screen)?;
    let c = root.help_tab.get();
    (c != 0).then_some(c)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    /// A screen of fields and parts, logging the effects.
    #[derive(Default)]
    struct World {
        fields: RefCell<BTreeMap<u32, isize>>,
        cur: RefCell<isize>,
        log: RefCell<Vec<String>>,
        cross: bool,
        no_point: bool,
        init_type: isize,
        swat: bool,
    }

    impl World {
        fn op(&self, op: Op, a: isize, b: isize, c: isize) -> isize {
            match op {
                Op::FieldGet => return *self.fields.borrow().get(&(a as u32)).unwrap_or(&0),
                Op::FieldSet => {
                    self.fields.borrow_mut().insert(a as u32, b);
                    return 0;
                }
                Op::TabCurId => return *self.cur.borrow(),
                Op::TabSetCur => *self.cur.borrow_mut() = a,
                Op::PartExists => return (!self.no_point) as isize,
                Op::PartHeight => return [0, 6, 30, 40, 0, 20][a as usize],
                Op::PartWidth => return 500,
                Op::PartLeft => return 3,
                Op::FrameThickness => return 2,
                Op::Height => return 768,
                Op::CrossPromotion => return self.cross as isize,
                Op::InitType => return self.init_type,
                Op::InitConfig => return 0x99,
                Op::ConfigHasSwat => return self.swat as isize,
                Op::TabIdOfFound => return 10 + self.log.borrow().len() as isize,
                Op::MyGame => return 0x55,
                Op::GameMatches => return (b == 8) as isize,
                Op::EventFromTabs | Op::NewsExists => return 1,
                Op::EventControlId => return a,
                Op::WindowHeight => return 600,
                Op::ClientHeight => return 570,
                _ => {}
            }
            self.log.borrow_mut().push(format!("{op:?} {a} {b} {c}"));
            0
        }
        fn call(&self, call: EeWonRootScreenCall, a: isize, b: isize) -> isize {
            let host = |op: Op, a: isize, b: isize, c: isize| self.op(op, a, b, c);
            Screen { host: &host }.call(call, a, b)
        }
        fn field(&self, f: F) -> isize {
            *self.fields.borrow().get(&(f as u32)).unwrap_or(&0)
        }
        fn take(&self) -> Vec<String> {
            std::mem::take(&mut *self.log.borrow_mut())
        }
    }

    #[test]
    fn construct_and_the_lan_tabs() {
        let w = World { init_type: 2, ..Default::default() };
        w.call(EeWonRootScreenCall::Construct, 1, 0);
        assert_eq!((w.field(F::IsLan), w.field(F::RoomSpecFlags), w.field(F::LobbyTab)), (1, 8, -1));
        w.call(EeWonRootScreenCall::InitComponent, 0x77, 0);
        let log = w.take();
        assert_eq!(log[0], "FindTabCtrl 153 0 0");
        assert!(log.contains(&"BroadcastRoomSpec 8 0 0".to_string()));
        assert!(!log.iter().any(|l| l.starts_with("FindNewsTab")));
        assert_eq!(log.last().unwrap(), "TabFoundClear 0 0 0");
        assert_ne!(w.field(F::LanTab), -1);
        // the game tab: entered, then left back to the tab joined from
        w.fields.borrow_mut().insert(F::GameTab as u32, 5);
        *w.cur.borrow_mut() = 1;
        w.call(EeWonRootScreenCall::Event, 0, EVENT_JOINED_GAME as isize);
        assert_eq!((*w.cur.borrow(), w.field(F::LastJoinTab)), (5, 1));
        w.call(EeWonRootScreenCall::Event, 0, EVENT_LEFT_GAME as isize);
        assert_eq!(*w.cur.borrow(), 1);
        assert_eq!(w.take().last().unwrap(), "TabEnable 5 0 0");
        w.fields.borrow_mut().insert(F::DirectConnectTab as u32, 1);
        assert_eq!(w.call(EeWonRootScreenCall::OnDirectConnectTab, 0, 0), 1);
        assert_eq!(w.call(EeWonRootScreenCall::OnLanTab, 0, 0), 0);
        // not a config init: nothing
        let w = World { init_type: 1, ..Default::default() };
        w.call(EeWonRootScreenCall::InitComponent, 0x77, 0);
        assert!(w.take().is_empty());
    }

    #[test]
    fn the_internet_screen_finds_its_news_and_lobby_tabs() {
        let w = World { init_type: 2, ..Default::default() };
        w.call(EeWonRootScreenCall::Construct, 0, 0);
        w.call(EeWonRootScreenCall::InitComponent, 0x77, 0);
        let log = w.take();
        assert!(log.contains(&"FindNewsTab 153 0 0".to_string()));
        assert!(log.contains(&"BroadcastRoomSpec 4 0 0".to_string()));
        w.call(EeWonRootScreenCall::Event, 0, EVENT_JOINED_GAME as isize);
        assert!(w.take().is_empty(), "the LAN game does not match the Internet screen's spec");
    }

    #[test]
    fn the_lower_bar_layouts() {
        let w = World::default();
        w.call(EeWonRootScreenCall::SizeChanged, 0, 0);
        let log = w.take();
        // logo 30 over the back button 20: the banner sized to it, the point at 768 - (6-2)/2 - (6+30)
        assert!(log.contains(&"PartSetSize 3 500 30".to_string()));
        assert_eq!(log[log.len() - 2], "PartSetPos 0 3 730");
        assert_eq!(log.last().unwrap(), "BaseSizeChanged 0 0 0");
        let w = World { cross: true, ..Default::default() };
        w.call(EeWonRootScreenCall::SizeChanged, 0, 0);
        let log = w.take();
        // the banner's height latched at its first layout (40): 6 + 40 + 2 * 2
        assert!(log.contains(&"PartSetSize 3 500 40".to_string()));
        assert!(log.contains(&format!("PartSetPos 0 3 {}", 768 - 2 - 50)));
        let w = World::default();
        w.fields.borrow_mut().insert(F::HideLowerControls as u32, 1);
        w.call(EeWonRootScreenCall::SizeChanged, 0, 0);
        let log = w.take();
        assert_eq!(log.len(), 7);
        assert_eq!(log[5], "PartSetPos 0 3 768");
        let w = World { no_point: true, ..Default::default() };
        w.call(EeWonRootScreenCall::SizeChanged, 0, 0);
        assert_eq!(w.take(), vec!["BaseSizeChanged 0 0 0"]);
    }

    #[test]
    fn events_tabs_and_the_swat_resize() {
        use ee_won_gui::guihost::{ee_won_gui_event_type, EeWonGuiEvent as E};
        let w = World::default();
        let pressed = ee_won_gui_event_type(E::ButtonPressed) as isize;
        w.call(EeWonRootScreenCall::Event, 3, pressed);
        assert_eq!(w.take(), vec!["Relayout 0 0 0"]);
        w.call(EeWonRootScreenCall::Event, 4, pressed);
        assert_eq!(w.take(), vec!["BaseEvent 4 0 0"]);
        w.call(EeWonRootScreenCall::Event, 0, EVENT_ENTERED_SCREEN as isize);
        assert_eq!(w.take(), vec!["HelpReset 0 0 0", "NewsReset 0 0 0", "TabSetCurByPref 0 0 0"]);
        let selected = ee_won_gui_event_type(E::TabCtrlTabSelected) as isize;
        w.call(EeWonRootScreenCall::Event, 8, selected);
        assert_eq!(w.take(), vec!["SaveUserPrefs 0 0 0", "BaseEvent 8 0 0"]);
        w.fields.borrow_mut().insert(F::IsSwat as u32, 1);
        *w.cur.borrow_mut() = 2;
        w.call(EeWonRootScreenCall::TabSelected, 8, 0);
        assert_eq!(w.take()[3], "WindowSetHeight 180 0 0");
        assert_eq!(w.field(F::HideLowerControls), 1);
        *w.cur.borrow_mut() = 1;
        w.call(EeWonRootScreenCall::TabSelected, 8, 0);
        assert_eq!(w.take()[3], "WindowSetHeight 600 0 0");
        assert_eq!(w.field(F::HideLowerControls), 0);
        w.call(EeWonRootScreenCall::TabSelected, 8, 0);
        assert_eq!(
            w.take(),
            vec![
                "WindowGet 0 0 0",
                "WindowRectGet 0 0 0",
                "ClientRectGet 0 0 0",
                "Relayout 0 0 0",
                "SaveUserPrefs 0 0 0"
            ]
        );
    }
}
