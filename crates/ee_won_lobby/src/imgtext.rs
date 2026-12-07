//! The lobby's caption and cross-promotion buttons (R6 WON round 52): `ImageTextButton` (an image button with a
//! caption in a font and an optional web link) and `CrossPromotionButton` (one that shows the cross-promotion image
//! and link a `SetCrossPromotionEvent` broadcasts, else its defaults), CrossPromotionButton.cpp (in WONLobbyPrv.cpp
//! since R6 WON lobby/net round 42). They were C++ subclasses of `ImageButton`; now a Rust-made `ImageButton`
//! (ee_won_gui compmade.rs) holds this object in its subclass words and runs its layer: the caption's paint, the
//! link on a click and the cross-promotion event. The C++ keeps the config reads (they throw) and the browser call
//! (`EeWonImgTextHostFn`, the platform's URL opener).
//!
//! Reach: the shipped lobby configs make neither class (no "ImageTextButton" or "CrossPromotionButton" instruction);
//! the allocators are registered and the config readers kept as the original had them.

use std::ffi::c_void;

use ee_won_gui::compobj::EeWonCompCall as K;
use ee_won_gui::guistrobj::{ee_won_gstr_empty, ee_won_gstr_new, EeWonGstr, EeWonGstrOp};

/// Which class a button is.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonImgTextKind {
    /// `ImageTextButton`
    Text = 0,
    /// `CrossPromotionButton` (a caption button listening to the lobby's broadcasts)
    CrossPromotion = 1,
}

/// A member the config readers set (`ee_won_imgtext_set`; the value held, the old one given back).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonImgTextField {
    /// `mFont` (a Font)
    Font = 0,
    /// `mText` (a GUIStringData)
    Text = 1,
    /// `mBrowse` (a GUIStringData)
    Browse = 2,
    /// `SetDefaultImage(image)`: `mDefaultImage`, and the normal image when the button has none
    DefaultImage = 3,
    /// `SetDefaultBrowse(text)`: `mDefaultBrowse` (a GUIStringData)
    DefaultBrowse = 4,
}

/// The host: `Browse(std::string(GUIString(text)))` (the platform's URL opener) for the held text `text`.
pub type EeWonImgTextHostFn = Option<unsafe extern "C" fn(text: *mut c_void) -> isize>;

/// The button's members after ImageButton's (`mFont`, `mText`, `mBrowse`; the cross-promotion button's
/// `mDefaultImage`, `mDefaultBrowse`), each held.
pub struct EeWonImgText {
    kind: EeWonImgTextKind,
    host: EeWonImgTextHostFn,
    font: isize,
    text: isize,
    browse: isize,
    default_image: isize,
    default_browse: isize,
}

/// One reference more (`hold`) or fewer on the RefCount `p` (none for NULL).
fn rc(p: isize, hold: bool) {
    if p != 0 {
        // SAFETY: a live RefCount (a reference held for a release)
        unsafe { ee_won_net::rc::hold(p as *mut c_void, hold) };
    }
}

/// `*slot = v` as a SmartPtr assignment: the new value held, the old one given back.
fn assign(slot: &mut isize, v: isize) {
    rc(v, true);
    rc(std::mem::replace(slot, v), false);
}

/// The shared empty text, held (`GUIString()`).
fn empty_text() -> isize {
    let e = ee_won_gstr_empty() as isize;
    rc(e, true);
    e
}

impl EeWonImgText {
    /// `mImages[ImageButtonType_Normal] = v` on the button `c`.
    fn set_normal_image(c: isize, v: isize) {
        if let Some(slot) = ee_won_gui::compmade::image_button_slot(c, 0) {
            // SAFETY: the button's live image slot
            assign(unsafe { &mut *slot }, v);
        }
    }

    /// The normal image of the button `c` (0: none).
    fn normal_image(c: isize) -> isize {
        // SAFETY: the button's live image slot
        ee_won_gui::compmade::image_button_slot(c, 0).map_or(0, |s| unsafe { *s })
    }

    /// `ImageTextButton::Paint`: ImageButton's paint, then the caption in black, one pixel lower and to the right
    /// while the button is held down.
    fn paint(&self, c: isize, g: isize) {
        ee_won_gui::compobj::ee_won_comp_base(c as *mut c_void, K::Paint, g, 0, 0);
        let b = ee_won_gui::compmade::button_of(c);
        use ee_won_gui::btnobj::{ee_won_btn_call, EeWonBtnCall, EeWonBtnField};
        let flags = ee_won_btn_call(b, EeWonBtnCall::GetField, EeWonBtnField::Flags as isize, 0, 0);
        let down = i32::from(flags & 0x20 != 0);
        let font_height = ee_won_gui::platfont::made_plat_font(self.font).map_or(0, |f| f.metric(0));
        let gr = g as *mut ee_won_gui::gfxrun::EeWonGraphics;
        let y = (ee_won_gui::compmem::height(c) - font_height - 4) / 2 + down;
        let p = self.text as *const EeWonGstr;
        use ee_won_gui::gfxobj::EeWonGfxCall as G;
        // SAFETY: the live Graphics; the text a GUIString (one pointer) for the draw
        unsafe {
            ee_won_gui::gfxrun::ee_won_graphics_set_font(gr, self.font as *mut c_void);
            ee_won_gui::gfxrun::ee_won_graphics_call(gr, G::SetColor, 0, 0, 0, 0, 0, 0, 0, std::ptr::null());
            ee_won_gui::gfxrun::ee_won_graphics_call(
                gr,
                G::DrawString,
                30 + down,
                y,
                crate::lobbytext::len(self.text) as i32,
                0,
                0,
                0,
                0,
                (&p as *const *const EeWonGstr).cast(),
            );
        }
    }

    /// `ImageTextButton::HandleActivate`: the link opened (and the activation stopped) when the button has one.
    fn activate(&self) -> isize {
        if crate::lobbytext::len(self.browse) == 0 {
            return 1;
        }
        if let Some(h) = self.host {
            // SAFETY: the host's contract: a live text
            unsafe { h(self.browse as *mut c_void) };
        }
        0
    }

    /// `CrossPromotionButton::HandleSetCrossPromotion`: the event's image and link, or the defaults when it has no
    /// image; then repainted.
    fn set_cross_promotion(&mut self, c: isize, event: isize) {
        use crate::lobbyevt::EeWonLobbyEvtField as F;
        let image = crate::lobbyevt::shell_get(event, F::Image);
        if image != 0 {
            Self::set_normal_image(c, image);
            let link = crate::lobbyevt::shell_bytes(event, F::Link);
            // SAFETY: `link.len()` bytes of UTF-8 at `link.as_ptr()` (`GUIString(const std::string&)`)
            let t = unsafe { ee_won_gstr_new(EeWonGstrOp::AssignNarrow, link.as_ptr().cast(), link.len() as i32, 0) }
                as isize;
            assign(&mut self.browse, t);
        } else {
            Self::set_normal_image(c, self.default_image);
            let d = self.default_browse;
            assign(&mut self.browse, d);
        }
        ee_won_gui::compobj::comp().call(c, K::Invalidate, 0, 0, 0);
    }

    fn set(&mut self, c: isize, field: EeWonImgTextField, v: isize) {
        use EeWonImgTextField as F;
        match field {
            F::Font => assign(&mut self.font, v),
            F::Text => assign(&mut self.text, v),
            F::Browse => assign(&mut self.browse, v),
            F::DefaultImage => {
                assign(&mut self.default_image, v);
                if Self::normal_image(c) == 0 {
                    Self::set_normal_image(c, self.default_image);
                }
            }
            F::DefaultBrowse => assign(&mut self.default_browse, v),
        }
    }
}

/// The buttons' layer over ImageButton's: the caption's paint and the link on activation; the cross-promotion
/// button's broadcast (the other events its base's).
///
/// # Safety
/// `obj` the live object; `a` as the call says.
fn imgtext_layer(me: *mut c_void, obj: *mut c_void, k: K, a: isize, _b: isize, _c: isize, done: &mut bool) -> isize {
    // SAFETY: the layer's object (the contract); the dispatch does not re-enter it while it runs
    let p = unsafe { &mut *(obj as *mut EeWonImgText) };
    match k {
        K::Paint => {
            p.paint(me as isize, a);
            0
        }
        K::HandleActivate => p.activate(),
        K::HandleEvent
            if p.kind == EeWonImgTextKind::CrossPromotion
                && event_kind(a) == crate::lobbyids::LobbyEvent_SetCrossPromotion =>
        {
            p.set_cross_promotion(me as isize, a);
            0
        }
        _ => {
            *done = false;
            0
        }
    }
}

/// A component event's type (`event->mEv.kind`).
fn event_kind(e: isize) -> i32 {
    if e == 0 {
        return 0;
    }
    // SAFETY: a live ComponentEvent: its record at `mEv`
    unsafe {
        (*((e as usize + ee_won_gui::compobj::EE_WON_COMP_EVENT_AT) as *const ee_won_gui::compobj::EeWonCompEventRec))
            .kind
    }
}

/// The object's free at its button's end: its layer popped, then its members given back (the last first).
///
/// # Safety
/// `obj` the object `ee_won_imgtext_make` made, freed once.
unsafe fn imgtext_free(c: isize, obj: isize) {
    ee_won_gui::compkind::pop(c, Some(imgtext_layer));
    // SAFETY: the contract
    let p = unsafe { Box::from_raw(obj as *mut EeWonImgText) };
    for v in [p.default_browse, p.default_image, p.browse, p.text, p.font] {
        rc(v, false);
    }
}

/// `new ImageTextButton("")` (grabbing its background, the default font, an empty caption) or
/// `new CrossPromotionButton` (the same, subscribed to the lobby's broadcasts): a Rust-made ImageButton with this
/// object and its layer, the link opened through `host`. No reference to it yet.
pub(crate) fn ee_won_imgtext_make(kind: EeWonImgTextKind, host: EeWonImgTextHostFn) -> *mut c_void {
    use ee_won_gui::compmade::{ee_won_comp_made_new, EeWonMadeClass as M};
    let c = ee_won_comp_made_new(M::ImageButton, 0) as isize;
    let k = ee_won_gui::compobj::comp();
    k.set_flags(c, ee_won_gui::compobj::EE_WON_COMP_FLAG_GRAB_BG, true);
    let font = ee_won_gui::gamewin::default_font();
    rc(font, true);
    let p = Box::into_raw(Box::new(EeWonImgText {
        kind,
        host,
        font,
        text: empty_text(),
        browse: empty_text(),
        default_image: 0,
        default_browse: empty_text(),
    }));
    ee_won_gui::compmade::set_sub(c, p as isize, imgtext_free);
    ee_won_gui::compkind::push(c, Some(imgtext_layer), p as isize);
    if kind == EeWonImgTextKind::CrossPromotion {
        k.call(c, K::Subscribe, 1, 0, 0);
    }
    c as *mut c_void
}

/// Sets a member of the caption button `c` (`EeWonImgTextField`; `v` a Font, an Image or a GUIStringData, held
/// here). Nothing for another component.
pub(crate) fn ee_won_imgtext_set(c: *mut c_void, field: EeWonImgTextField, v: *mut c_void) {
    let p = ee_won_gui::compmade::sub_of(c as isize, imgtext_free) as *mut EeWonImgText;
    if !p.is_null() {
        // SAFETY: the button's live object
        unsafe { (*p).set(c as isize, field, v as isize) };
    }
}
