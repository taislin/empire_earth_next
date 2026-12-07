//! The slider's golden (`golden_sliderobj.txt`): the first sequences the round-10 driver (`build/ui10`) printed over
//! the unmodified UISlider.cpp (a plain slider or the elevation tab's ChangeRange override, trigger events reading
//! the value back), replayed op for op against the Rust object.

use super::*;
use crate::obj::replay::Replay;

const GOLDEN: &str = include_str!("golden_sliderobj.txt");

unsafe fn dispatch(target: *const c_void, call: u32, a: isize, b: isize, f: *mut f32) -> isize {
    // SAFETY: the call numbers are EeUiSliderCall's (the golden's); the target is the live slider
    unsafe {
        let s = &*(target as *const Option<SliderRef>);
        s.as_ref().map_or(0, |s| ee_ui_slider_call(s, core::mem::transmute::<u32, EeUiSliderCall>(call), a, b, f))
    }
}

fn replay(golden: &str) -> usize {
    let r = Replay::new(golden, dispatch);
    let slot: *mut Option<SliderRef> = Box::into_raw(Box::new(None));
    r.target.set(slot as *const c_void);
    r.run(|r, w| match w[0] {
        "new" => {
            let (o, h) = r.host();
            unsafe { *slot = Some(ee_ui_slider_new(o, h, w[1].parse().unwrap())) };
            true
        }
        "free" => {
            if let Some(s) = unsafe { (*slot).take() } {
                ee_ui_slider_free(&s);
            }
            true
        }
        _ => false,
    });
    // SAFETY: made above
    drop(unsafe { Box::from_raw(slot) });
    r.checked.get()
}

#[test]
fn golden_replays() {
    assert!(replay(GOLDEN) > 1_000);
}

#[test]
#[should_panic(expected = "golden line")]
fn a_changed_answer_fails() {
    // the first ThumbDraw's answer changed: the DrawPolygons call's result no longer matches its ret line
    let at = GOLDEN.find("\nop 26 ").expect("a thumb draw");
    let eq = at + 1 + GOLDEN[at + 1..].find("\n= ").unwrap() + 1;
    let rest = &GOLDEN[eq + 2..];
    let g = format!("{}= 7{}", &GOLDEN[..eq], &rest[rest.find(' ').unwrap()..]);
    replay(&g);
}

/// An ad-hoc ChangeRange override in the host (the elevation tab's): the value read back before the base runs.
#[test]
fn the_virtual_change_range_reenters() {
    use core::cell::RefCell;
    thread_local! {
        static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static OBJ: RefCell<Option<SliderRef>> = const { RefCell::new(None) };
    }
    unsafe fn h(_: *mut c_void, op: Op, a: isize, _: isize, _: isize, _: isize, f: *mut f32) -> isize {
        LOG.with(|l| l.borrow_mut().push(format!("{op:?} {a}")));
        match op {
            // SAFETY: four floats
            Op::Rect => unsafe { write_buf(f, [20.0, 10.0, 110.0, 0.0]) },
            Op::SliderChangeRange => {
                let obj = OBJ.with(|c| c.borrow().clone()).expect("live slider");
                let mut buf = [0.0f32; 4];
                let v = ee_ui_slider_call_f(&obj, EeUiSliderCall::CurrentRangeValue, 0, 0, &mut buf);
                LOG.with(|l| l.borrow_mut().push(format!("override read {v}")));
                ee_ui_slider_call_f(&obj, EeUiSliderCall::ChangeRange, a, 0, &mut buf);
            }
            _ => {}
        }
        0
    }
    let s = ee_ui_slider_new(core::ptr::null_mut(), Some(h), 0);
    OBJ.with(|c| *c.borrow_mut() = Some(s.clone()));
    let mut f = [0.0f32; 4];
    ee_ui_slider_call_f(&s, EeUiSliderCall::SetRange, 0, 50, &mut f);
    ee_ui_slider_call_f(&s, EeUiSliderCall::SetCurrentRangeValue, 30, 0, &mut f);
    assert_eq!(ee_ui_slider_call_f(&s, EeUiSliderCall::CurrentRangeValue, 0, 0, &mut f), 30);
    ee_ui_slider_free(&s);
    OBJ.with(|c| c.borrow_mut().take());
    let log = LOG.with(|l| l.borrow().clone());
    assert!(log.contains(&"override read 0".to_string()), "{log:?}");
    assert!(log.contains(&"FireTrigger 1000".to_string()), "{log:?}");
    assert_eq!(log.last().unwrap(), "BitmapRelease 0");
}
