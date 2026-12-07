//! gfxplat: the folded Graphics against the two classes it replaces. The reference is `ee_won_gfx_call` under a host
//! written as Graphics.cpp's `GfxHost` and PlatGraphics.cpp's hooks were at 71c097464 (each virtual its PlatGraphics
//! statement; `DrawDottedRectHook` the base's, through `BaseDottedRect`); both run the same random calls on two
//! surfaces and must leave the same pixels, clip, state, answers and host calls.
use super::*;
use crate::surface::{EeWonSurfaceField as F, EE_WON_SURFACE_32};
use std::cell::{Cell, RefCell};

struct World {
    s: RefCell<EeWonSurface>,
    scale: f32,
    st: Cell<EeWonGfxState>,
    obj: RefCell<EeWonGfx>,
    scheme: Option<[u32; 17]>,
    /// the image and text hooks the host got: (hook, ints)
    log: RefCell<Vec<(u32, [i32; 7])>>,
}

impl World {
    fn new(w: i32, h: i32, scale: f32, scheme: Option<[u32; 17]>) -> World {
        let mut s = EeWonSurface::new(EE_WON_SURFACE_32).unwrap();
        s.create(w, h);
        World {
            s: RefCell::new(s),
            scale,
            st: Cell::new(EeWonGfxState::default()),
            obj: RefCell::new(EeWonGfx::default()),
            scheme,
            log: RefCell::new(Vec::new()),
        }
    }
}

/// The folded class's call: surface hooks via `surface_hook_safe`, only image/text hooks reach `log`.
fn new_call(w: &World, with_surface: bool, call: EeWonGfxCall, a: &[i32; 7], p: *const c_void) -> u32 {
    let mut gfx = Gfx {
        store: (&w.st, &w.obj),
        scheme: w.scheme,
        hook: |h: H, x: &[i32; 7], _q: *const c_void| {
            let mut surf = with_surface.then(|| w.s.borrow_mut());
            match surface_hook_safe(surf.as_deref_mut(), w.scale, || w.st.get().color, h, x) {
                Some(v) => v,
                None => {
                    assert!(
                        matches!(h, H::ImageEntire | H::ImagePart | H::String),
                        "a drawing hook reached the host: {h:?}"
                    );
                    w.log.borrow_mut().push((h as u32, *x));
                    0
                }
            }
        },
    };
    gfx.call(call, a, p)
}

/// The two classes as they were: `GfxHost`'s cases over PlatGraphics' hooks.
fn old_call(w: &World, call: EeWonGfxCall, a: &[i32; 7], p: *const c_void) -> u32 {
    let mut gfx = Gfx {
        store: (&w.st, &w.obj),
        scheme: w.scheme,
        hook: |h: H, a: &[i32; 7], p: *const c_void| {
            let (k, c) = (w.scale, w.st.get().color);
            let hook = |op: P, v: &[i32]| {
                let mut x = [0i32; 6];
                x[..v.len()].copy_from_slice(v);
                hook_surface(&mut w.s.borrow_mut(), k, c, op, x[0], x[1], x[2], x[3], x[4], x[5])
            };
            match h {
                H::ClearClipRect => hook(P::ClearClip, &[]),
                H::SetClipRect => hook(P::SetClip, &a[..4]),
                H::SetPixel => hook(P::SetPixel, &a[..3]),
                H::SetColor => 0,
                H::DrawLine => hook(P::Line, &a[..4]),
                H::DrawRect => hook(P::Rect, &a[..4]),
                H::FillRect => hook(P::FillRect, &a[..4]),
                // PlatGraphics::DrawDottedRectHook: Graphics::DrawDottedRectHook, GCall(C::BaseDottedRect, x, y, w, h)
                H::DrawDottedRect => {
                    let args = [a[0], a[1], a[2], a[3], 0, 0, 0];
                    old_call(w, EeWonGfxCall::BaseDottedRect, &args, p)
                }
                H::DrawEllipse => hook(P::Ellipse, &a[..4]),
                H::FillEllipse => hook(P::FillEllipse, &a[..4]),
                H::DrawArc => hook(P::Arc, &a[..6]),
                H::FillRectBlend => hook(P::FillRectBlend, &a[..5]),
                H::ImageEntire | H::ImagePart | H::String | H::SetFont | H::Text | H::ImageSize => {
                    w.log.borrow_mut().push((h as u32, *a));
                    0
                }
            }
        },
    };
    gfx.call(call, a, p)
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u32 {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as u32
    }
    fn range(&mut self, lo: i32, hi: i32) -> i32 {
        lo + (self.next() % (hi - lo + 1) as u32) as i32
    }
}

const CALLS: [EeWonGfxCall; 23] = [
    EeWonGfxCall::SetColor,
    EeWonGfxCall::StandardColor,
    EeWonGfxCall::SetSysColor,
    EeWonGfxCall::Translate,
    EeWonGfxCall::SetPixel,
    EeWonGfxCall::DrawImage,
    EeWonGfxCall::DrawImagePart,
    EeWonGfxCall::DrawLine,
    EeWonGfxCall::DrawRect,
    EeWonGfxCall::FillRect,
    EeWonGfxCall::FillRectBlend,
    EeWonGfxCall::DrawDottedRect,
    EeWonGfxCall::DrawEllipse,
    EeWonGfxCall::FillEllipse,
    EeWonGfxCall::DrawArc,
    EeWonGfxCall::DrawString,
    EeWonGfxCall::DrawStringPart,
    EeWonGfxCall::PerformClip,
    EeWonGfxCall::PushClip,
    EeWonGfxCall::PopClip,
    EeWonGfxCall::BaseRect,
    EeWonGfxCall::BaseDottedRect,
    EeWonGfxCall::BaseFillRect,
];

fn args(r: &mut Rng, call: EeWonGfxCall) -> [i32; 7] {
    let mut a = [0i32; 7];
    match call {
        EeWonGfxCall::SetColor => {
            a[0] = if r.next().is_multiple_of(3) { (0x8000_0000u32 + r.next() % 19) as i32 } else { r.next() as i32 }
        }
        EeWonGfxCall::StandardColor | EeWonGfxCall::SetSysColor => a[0] = r.range(-1, 18),
        EeWonGfxCall::Translate => {
            a[0] = r.range(-3, 3);
            a[1] = r.range(-3, 3);
        }
        EeWonGfxCall::SetPixel => {
            a[0] = r.range(-4, 40);
            a[1] = r.range(-4, 30);
            a[2] = r.next() as i32;
        }
        EeWonGfxCall::DrawArc => {
            a[0] = r.range(-4, 30);
            a[1] = r.range(-4, 20);
            a[2] = r.range(-2, 20);
            a[3] = r.range(-2, 20);
            a[4] = r.range(-400, 400);
            a[5] = r.range(-400, 400);
        }
        EeWonGfxCall::FillRectBlend => {
            a[0] = r.range(-4, 30);
            a[1] = r.range(-4, 20);
            a[2] = r.range(-2, 20);
            a[3] = r.range(-2, 20);
            a[4] = r.range(-10, 270);
        }
        _ => {
            for v in a.iter_mut().take(6) {
                *v = r.range(-4, 34);
            }
        }
    }
    a
}

fn run(seed: u64, scale: f32, scheme: Option<[u32; 17]>) -> usize {
    let mut r = Rng(seed);
    let (old, new) = (World::new(40, 30, scale, scheme), World::new(40, 30, scale, scheme));
    let mut steps = 0;
    for step in 0..400 {
        let call = CALLS[(r.next() % CALLS.len() as u32) as usize];
        let a = args(&mut r, call);
        let x = old_call(&old, call, &a, std::ptr::null());
        let y = new_call(&new, true, call, &a, std::ptr::null());
        assert_eq!(x, y, "seed {seed} step {step} {call:?} {a:?}: answer");
        assert_eq!(old.st.get(), new.st.get(), "seed {seed} step {step} {call:?} {a:?}: state");
        assert_eq!(old.obj.borrow().stack, new.obj.borrow().stack, "seed {seed} step {step}: clip stack");
        assert_eq!(*old.log.borrow(), *new.log.borrow(), "seed {seed} step {step} {call:?}: host calls");
        assert_eq!(old.s.borrow().bytes(), new.s.borrow().bytes(), "seed {seed} step {step} {call:?} {a:?}: pixels");
        for f in [F::ClipX1, F::ClipY1, F::ClipX2, F::ClipY2, F::Color] {
            assert_eq!(
                old.s.borrow().field(f),
                new.s.borrow().field(f),
                "seed {seed} step {step} {call:?}: surface clip"
            );
        }
        steps += 1;
    }
    steps
}

#[test]
fn the_folded_graphics_draws_as_the_two_classes_did() {
    let scheme: [u32; 17] = std::array::from_fn(|i| 0x0010_2030u32.wrapping_mul(i as u32 + 1));
    let mut steps = 0;
    for seed in 1..=60u64 {
        let scale = [1.0f32, 1.25, 1.5, 2.0][(seed % 4) as usize];
        steps += run(seed, scale, if seed % 3 == 0 { None } else { Some(scheme) });
    }
    assert_eq!(steps, 60 * 400);
}

#[test]
fn a_graphics_without_a_surface_draws_nothing_and_still_reaches_the_host() {
    let w = World::new(4, 4, 1.0, None);
    let before = w.s.borrow().bytes().to_vec();
    for call in CALLS {
        let a = [1, 1, 2, 2, 1, 1, 0];
        new_call(&w, false, call, &a, std::ptr::null());
    }
    assert_eq!(w.s.borrow().bytes(), &before[..]);
    assert_eq!(w.log.borrow().len(), 4); // DrawImage, DrawImagePart, DrawString, DrawStringPart
}

#[test]
fn the_dotted_rectangle_reads_the_colour_per_pixel_and_set_color_is_silent() {
    let mut s = EeWonSurface::new(EE_WON_SURFACE_32).unwrap();
    s.create(8, 8);
    let color = || 0x00ff_ffffu32;
    assert_eq!(surface_hook_safe(Some(&mut s), 1.0, color, H::SetColor, &[0; 7]), Some(0));
    assert_eq!(surface_hook_safe(Some(&mut s), 1.0, color, H::DrawDottedRect, &[1, 1, 5, 4, 0, 0, 0]), Some(0));
    assert_eq!(surface_hook_safe(Some(&mut s), 1.0, color, H::String, &[0; 7]), None);
    assert_ne!(s.pixel(1, 1), 0);
    assert_eq!(s.pixel(2, 1), 0);
    assert_ne!(s.pixel(3, 1), 0);
    assert_ne!(s.pixel(5, 3), 0); // the right edge, x + w - 1
    assert_ne!(s.pixel(1, 4), 0); // the bottom edge, y + h - 1
    assert_eq!(s.pixel(0, 0), 0);
}

// ---- the font's draw with its underline (PlatGUIFont::DrawString at 71c097464: the Rust font's draw, then the
// context's Graphics' DrawLineHook with the line it answers)

const FONT: &[u8] = include_bytes!("../../ee_base/src/plat_ui/golden_font.ttf");

fn register() {
    // SAFETY: a static face's data
    unsafe {
        ee_base::plat_ui::font::PlatFontRegister(
            c"Synth".as_ptr(),
            0,
            0,
            FONT.as_ptr() as *const c_void,
            FONT.len() as u32,
        )
    };
}

fn text_surface(seed: u32) -> EeWonSurface {
    let mut s = EeWonSurface::new(EE_WON_SURFACE_32).unwrap();
    s.create(90, 40);
    let mut v = seed;
    for p in s.words_mut().unwrap() {
        v = v.wrapping_mul(1664525).wrapping_add(1013904223);
        *p = v & 0x00ff_ffff;
    }
    s
}

/// The C++ statement as it was: `if (ee_won_plat_font_draw(.., theLine)) theGraphics->DrawLineHook(theLine[0],
/// theLine[1], theLine[2], theLine[1])`, the hook PlatGraphics' on its own surface and scale in its whole colour.
#[allow(clippy::too_many_arguments)]
unsafe fn old_draw(
    f: &PlatFontRef,
    ctx: *mut EeWonSurface,
    ctx_scale: f32,
    graphics: Option<(u32, *mut EeWonSurface, f32)>,
    text: &[u16],
    x: i32,
    y: i32,
) {
    let color = graphics.map_or(0, |g| g.0 & 0x00ff_ffff);
    // SAFETY: the caller's
    unsafe {
        if let Some(line) = f.draw_raw(
            ctx,
            ctx_scale,
            graphics.is_some(),
            color,
            text.as_ptr() as *const c_void,
            text.len() as u16,
            x,
            y,
        ) {
            let (c, s, k) = graphics.unwrap();
            if !s.is_null() {
                hook_surface(&mut *s, k, c, P::Line, line[0], line[1], line[2], line[1], 0, 0);
            }
        }
    }
}

#[test]
fn the_font_draws_its_text_and_underline_as_the_class_did() {
    if std::mem::size_of::<ee_base::plat_core::string::WChar>() != 2 {
        return; // the texts below are UTF-16 units
    }
    register();
    let text: Vec<u16> = "Wave, link".encode_utf16().collect();
    let mut cases = 0;
    for style in 0..8 {
        for (i, &scale) in [1.0f32, 2.0, 0.0, 1.5].iter().enumerate() {
            for with_graphics in [true, false] {
                for own_surface in [true, false] {
                    let (mut a, mut b) = (text_surface(7), text_surface(7));
                    // a Graphics attached to another surface than the context's draws its line there
                    let (mut ga, mut gb) = (text_surface(9), text_surface(9));
                    let color = 0xff00_0000u32 | (0x0040_80c0u32.wrapping_mul(style as u32 + 1) & 0x00ff_ffff);
                    let fa = PlatFontRef::new(b"Synth", 11 + i as i32, style);
                    let fb = PlatFontRef::new(b"Synth", 11 + i as i32, style);
                    // SAFETY: live fonts and surfaces
                    unsafe {
                        let (sa, sb): (*mut EeWonSurface, *mut EeWonSurface) =
                            if own_surface { (&mut ga, &mut gb) } else { (&mut a, &mut b) };
                        let plat_scale = if scale > 0.0 { scale } else { 1.0 };
                        old_draw(&fa, &mut a, scale, with_graphics.then_some((color, sa, plat_scale)), &text, 3, 4);
                        let st = EeWonGfxState { color, ..Default::default() };
                        let plat = ee_won_gfx_plat_of(sb, scale);
                        assert_eq!(plat.scale, plat_scale);
                        ee_won_gfx_font_draw(
                            &fb,
                            &mut b,
                            scale,
                            if with_graphics { &st } else { std::ptr::null() },
                            if with_graphics { &plat } else { std::ptr::null() },
                            text.as_ptr() as *const c_void,
                            text.len() as u16,
                            3,
                            4,
                        );
                    }
                    assert_eq!(a.bytes(), b.bytes(), "style {style} scale {scale} graphics {with_graphics}");
                    assert_eq!(ga.bytes(), gb.bytes(), "style {style} scale {scale}: the Graphics' surface");
                    assert_ne!(a.bytes(), text_surface(7).bytes(), "nothing drawn");
                    cases += 1;
                }
            }
        }
    }
    assert_eq!(cases, 8 * 4 * 2 * 2);
}

#[test]
fn an_underlined_font_draws_a_line_only_with_a_graphics() {
    if std::mem::size_of::<ee_base::plat_core::string::WChar>() != 2 {
        return;
    }
    register();
    let text: Vec<u16> = "abc".encode_utf16().collect();
    let run = |with: bool| {
        let (mut s, mut line) = (text_surface(1), text_surface(2));
        let st = EeWonGfxState { color: 0x00ff_ffff, ..Default::default() };
        let plat = ee_won_gfx_plat_of(&mut line, 1.0);
        let f = PlatFontRef::new(b"Synth", 12, 4); // FontStyle_Underline
                                                   // SAFETY: live font and surfaces
        unsafe {
            ee_won_gfx_font_draw(
                &f,
                &mut s,
                1.0,
                if with { &st } else { std::ptr::null() },
                if with { &plat } else { std::ptr::null() },
                text.as_ptr() as *const c_void,
                3,
                2,
                2,
            );
        }
        line.bytes() != text_surface(2).bytes()
    };
    assert!(run(true));
    assert!(!run(false));
    assert_eq!(ee_won_gfx_plat_none().surface, std::ptr::null_mut());
    assert_eq!(ee_won_gfx_plat_none().scale, 1.0);
}
