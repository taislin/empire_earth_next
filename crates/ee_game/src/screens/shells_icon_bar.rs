//! The main game form's selected-units icon bar as a kind over the control shell (UI cluster round 4; once
//! `EEUICUnitIconBar`): its state and logic are `icon_bar.rs`' (over `EEUIRustControl`'s host, whose class ops the
//! shell answers for this kind, `EEUIShell.cpp`); the icon bitmap, the frame bitmap and the two sounds are the
//! shell's slots, made by the control factory (the controls table's bitmap) and released by the host.

use core::cell::{Cell, RefCell};
use core::ffi::CStr;

use crate::screens::shells::*;

/// `EEUICUnitIconBar` (a control; no args).
pub const EE_SCREENS_SK_ICON_BAR: u32 = 0x81;

/// `Update()` (the refill from the selection).
pub const EE_SCREENS_SKOP_IB_UPDATE: u32 = 0x88;
/// `f[0..4]`: one icon's rectangle (left, top, right, bottom; the frame bitmap's).
pub const EE_SCREENS_SKOP_IB_ICON_RECT: u32 = 0x89;

/// The bar's slots let go (the sounds unloaded, the icon and frame bitmaps released).
pub const EE_SCREENS_SH_IB_FREE: u32 = 0xbc;
/// `f[0..2]`: the control's width and height (`GetRectangle()`'s).
pub const EE_SCREENS_SH_SIZE: u32 = 0xbd;

/// The members `IconBarFfi::call` dispatches to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum IconBarOp {
    CopyData,
    Draw,
    MouseLUp,
    MouseRUp,
    MouseMove,
    Update,
}

/// The bar's calls into `icon_bar_ffi.rs` (its state and the control).
pub(crate) trait IconBarFfi {
    type State;
    fn new_state(&self, w: f32, h: f32) -> (Self::State, [f32; 4]);
    fn call(&self, op: IconBarOp, state: &mut Self::State, ctl: Cpp) -> i64;
    fn free(&self, state: Self::State, ctl: Cpp);
}

#[cfg(not(test))]
fn record_icon_bar(state: &crate::screens::icon_bar::IconBar) {
    let buttons = if !state.copied_buttons.is_empty() { &state.copied_buttons } else { &state.buttons };
    let health = if !state.copied_health.is_empty() { &state.copied_health } else { &state.health };
    let select_icons =
        if !state.copied_select_icons.is_empty() { &state.copied_select_icons } else { &state.select_icons };
    let icon = if state.copied_icon.right > state.copied_icon.left { state.copied_icon } else { state.icon };
    let spacing = if state.copied_spacing > 0.0 { state.copied_spacing } else { state.spacing };
    let mut slots = Vec::with_capacity(buttons.len().min(35));
    for (i, &btn) in buttons.iter().enumerate().take(35) {
        let btn_id = crate::screens::uit_direct::mg_object_id(btn as usize) as i32;
        let hp = health.get(i).copied().unwrap_or(1.0).clamp(0.0, 1.0);
        let marked = select_icons.iter().any(|&s| s as usize == i);
        slots.push(crate::iced_ui::hud::LiveUnitIcon { button_id: btn_id, health: hp, marked });
    }
    crate::iced_ui::set_hud_icon_bar_snapshot(crate::iced_ui::hud::UnitIconBarSnapshot {
        icon_w: (icon.right - icon.left).max(0.0),
        icon_h: (icon.bottom - icon.top).max(0.0),
        spacing: spacing.clamp(0.05, 1.0),
        slots,
    });
}

#[cfg(not(test))]
pub(crate) struct Ffi;

#[cfg(not(test))]
impl IconBarFfi for Ffi {
    type State = crate::screens::icon_bar::IconBar;

    fn new_state(&self, w: f32, h: f32) -> (Self::State, [f32; 4]) {
        crate::screens::icon_bar_ffi::new(w, h)
    }
    fn call(&self, op: IconBarOp, state: &mut Self::State, ctl: Cpp) -> i64 {
        use crate::screens::icon_bar_ffi;
        match op {
            IconBarOp::CopyData => {
                let r = icon_bar_ffi::copy_data(state, ctl);
                record_icon_bar(state);
                r
            }
            IconBarOp::Draw => icon_bar_ffi::draw(state, ctl),
            IconBarOp::MouseLUp => icon_bar_ffi::mouse_l_up(state, ctl),
            IconBarOp::MouseRUp => icon_bar_ffi::mouse_r_up(state, ctl),
            IconBarOp::MouseMove => icon_bar_ffi::mouse_move(state, ctl),
            IconBarOp::Update => {
                icon_bar_ffi::update(state, ctl);
                record_icon_bar(state);
                0
            }
        }
    }
    fn free(&self, state: Self::State, ctl: Cpp) {
        crate::iced_ui::clear_hud_icon_bar_snapshot();
        crate::screens::icon_bar_ffi::free(state, ctl);
    }
}

pub(crate) struct IconBarKind<F: IconBarFfi> {
    state: RefCell<Option<F::State>>,
    icon: Cell<[f32; 4]>,
    ffi: F,
}

impl<F: IconBarFfi> IconBarKind<F> {
    pub(crate) fn new(ffi: F) -> Self {
        IconBarKind { state: RefCell::new(None), icon: Cell::new([0.0; 4]), ffi }
    }

    fn with_state(&self, op: IconBarOp, ctl: Cpp) -> i64 {
        // Temporarily take the state out so re-entrant callbacks never borrow `RefCell` twice.
        let Some(mut s) = self.state.borrow_mut().take() else {
            return 0;
        };
        let out = self.ffi.call(op, &mut s, ctl);
        *self.state.borrow_mut() = Some(s);
        out
    }
}

impl<F: IconBarFfi> Kind for IconBarKind<F> {
    fn name(&self) -> &'static CStr {
        c"EEUICUnitIconBar"
    }
    fn overrides(&self) -> u64 {
        (1 << EE_SCREENS_SV_COPY_DATA)
            | (1 << EE_SCREENS_SV_DRAW_POLYGONS)
            | (1 << EE_SCREENS_SV_MOUSE_L_DOWN)
            | (1 << EE_SCREENS_SV_MOUSE_L_UP)
            | (1 << EE_SCREENS_SV_MOUSE_MOVE)
            | (1 << EE_SCREENS_SV_MOUSE_R_DOWN)
            | (1 << EE_SCREENS_SV_MOUSE_R_UP)
    }
    fn init(&self, c: &Ctx) {
        let mut f = [0.0f32; 4];
        c.host.call(c.ctl, EE_SCREENS_SH_SIZE, 0, 0, &mut f);
        let (state, icon) = self.ffi.new_state(f[0], f[1]);
        *self.state.borrow_mut() = Some(state);
        self.icon.set(icon);
    }
    fn virt(&self, c: &Ctx, v: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
        match v {
            EE_SCREENS_SV_COPY_DATA => self.with_state(IconBarOp::CopyData, c.ctl),
            EE_SCREENS_SV_DRAW_POLYGONS => self.with_state(IconBarOp::Draw, c.ctl),
            EE_SCREENS_SV_MOUSE_L_UP => self.with_state(IconBarOp::MouseLUp, c.ctl),
            EE_SCREENS_SV_MOUSE_R_UP => self.with_state(IconBarOp::MouseRUp, c.ctl),
            EE_SCREENS_SV_MOUSE_MOVE => self.with_state(IconBarOp::MouseMove, c.ctl),
            // a press (left or right: ICF-folded) captures the mouse
            EE_SCREENS_SV_MOUSE_L_DOWN | EE_SCREENS_SV_MOUSE_R_DOWN => {
                c.call(crate::screens::shells_paint::EE_SCREENS_SH_CAPTURE_MOUSE, 0, 0);
                0
            }
            _ => c.base(v, a, b, f),
        }
    }
    fn op(&self, c: &Ctx, op: u32, _a: i64, _b: i64, f: &mut [f32; 4]) -> i64 {
        match op {
            EE_SCREENS_SKOP_IB_UPDATE => {
                self.with_state(IconBarOp::Update, c.ctl);
            }
            EE_SCREENS_SKOP_IB_ICON_RECT => *f = self.icon.get(),
            _ => {}
        }
        0
    }
    fn free(&self, c: &Ctx) {
        c.call(EE_SCREENS_SH_IB_FREE, 0, 0);
        if let Some(s) = self.state.borrow_mut().take() {
            self.ffi.free(s, c.ctl);
        }
    }
}

pub(crate) fn make(kind: u32, args: &[i64]) -> Option<Box<dyn Kind>> {
    match kind {
        #[cfg(not(test))]
        EE_SCREENS_SK_ICON_BAR => Some(Box::new(IconBarKind::new(Ffi))),
        _ => crate::screens::shells_chat::make(kind, args),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Rec {
        calls: RefCell<Vec<(Option<IconBarOp>, usize)>>,
        ops: RefCell<Vec<u32>>,
    }

    impl IconBarFfi for &Rec {
        type State = usize;

        fn new_state(&self, w: f32, h: f32) -> (usize, [f32; 4]) {
            (0x77, [1.0, 2.0, w, h])
        }
        fn call(&self, op: IconBarOp, state: &mut usize, _ctl: Cpp) -> i64 {
            self.calls.borrow_mut().push((Some(op), *state));
            op as i64
        }
        fn free(&self, state: usize, _ctl: Cpp) {
            self.calls.borrow_mut().push((None, state));
        }
    }

    impl ShellHost for Rec {
        fn call(&self, _ctl: Cpp, op: u32, _a: i64, _b: i64, f: &mut [f32; 4]) -> i64 {
            self.ops.borrow_mut().push(op);
            if op == EE_SCREENS_SH_SIZE {
                f[0] = 300.0;
                f[1] = 40.0;
            }
            0
        }
    }

    #[test]
    fn the_bar_forwards_to_its_state_and_keeps_its_icon() {
        let r = Rec::default();
        let c = Ctx { ctl: core::ptr::null_mut(), host: &r };
        let k = IconBarKind::new(&r);
        assert_eq!(k.name(), c"EEUICUnitIconBar");
        k.init(&c);
        let mut f = [0.0; 4];
        k.op(&c, EE_SCREENS_SKOP_IB_ICON_RECT, 0, 0, &mut f);
        assert_eq!(f, [1.0, 2.0, 300.0, 40.0]);
        assert_eq!(k.virt(&c, EE_SCREENS_SV_DRAW_POLYGONS, 0, 0, &mut f), IconBarOp::Draw as i64);
        assert_eq!(k.virt(&c, EE_SCREENS_SV_MOUSE_R_DOWN, 0, 0, &mut f), 0);
        k.op(&c, EE_SCREENS_SKOP_IB_UPDATE, 0, 0, &mut f);
        k.free(&c);
        k.free(&c);
        assert_eq!(
            *r.calls.borrow(),
            vec![(Some(IconBarOp::Draw), 0x77), (Some(IconBarOp::Update), 0x77), (None, 0x77)]
        );
        assert!(r.ops.borrow().contains(&crate::screens::shells_paint::EE_SCREENS_SH_CAPTURE_MOUSE));
        assert_eq!(r.ops.borrow().iter().filter(|&&o| o == EE_SCREENS_SH_IB_FREE).count(), 2);
    }
}
