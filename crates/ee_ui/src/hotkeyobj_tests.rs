//! UIHotKey's golden (`golden_hotkeyobj.txt`): the first sequences the round-20 driver (`build/ui20`) printed over
//! UIHotKey.cpp/.h at the round's base (a world of the keyboard's entities, their values and presses, the modifier
//! states, the events and forms; two hot keys, A by the default constructor and B copied from A partway), replayed op
//! for op against the Rust objects. Calls on B are numbered 50 higher; the driver's own: 90..92 the inline setters
//! (`SetEnabled`, `SetAlwaysFire`, `SetForm` on hot key b), 99 a digest of both objects.

use std::cell::RefCell;

use super::*;
use crate::obj::replay::{host_current, Replay};

const GOLDEN: &str = include_str!("golden_hotkeyobj.txt");

struct Fnv(u32);

impl Fnv {
    fn mix(&mut self, v: u64) {
        for i in 0..8 {
            self.0 = (self.0 ^ ((v >> (i * 8)) as u8) as u32).wrapping_mul(16777619);
        }
    }
}

fn digest(keys: &[Option<HotKeyRef>; 2]) -> isize {
    let mut h = Fnv(2166136261);
    for slot in keys {
        let (key, modifiers, events, form, mod_state, key_count, enabled, always_fire) =
            slot.as_ref().map_or((0, [0; 3], [0; 4], 0, 0, 0, false, false), |k| k.snapshot());
        h.mix(key as u64);
        for m in modifiers {
            h.mix(m as u64);
        }
        for e in events {
            h.mix(e as u64);
        }
        h.mix(form as u64);
        h.mix(mod_state as u64);
        h.mix(key_count as u64);
        h.mix(enabled as u64 | (always_fire as u64) << 1);
    }
    h.0 as isize
}

fn call_from_u32(call: u32) -> EeUiHotKeyCall {
    match call {
        3 => EeUiHotKeyCall::Release,
        4 => EeUiHotKeyCall::SetEvent,
        5 => EeUiHotKeyCall::SetModifier,
        6 => EeUiHotKeyCall::SetKey,
        7 => EeUiHotKeyCall::CountKeys,
        8 => EeUiHotKeyCall::FireEvents,
        _ => panic!("unexpected hotkey call {call}"),
    }
}

unsafe fn dispatch(target: *const c_void, call: u32, a: isize, b: isize, _f: *mut f32) -> isize {
    // SAFETY: the test's two live RefCell slots
    let keys = unsafe { &*(target as *const RefCell<[Option<HotKeyRef>; 2]>) };
    match call {
        90 => {
            if let Some(k) = keys.borrow()[b as usize].as_ref() {
                k.set_enabled(a != 0);
            }
        }
        91 => {
            if let Some(k) = keys.borrow()[b as usize].as_ref() {
                k.set_always_fire(a != 0);
            }
        }
        92 => {
            if let Some(k) = keys.borrow()[b as usize].as_ref() {
                k.set_form(a as *mut c_void);
            }
        }
        99 => return digest(&keys.borrow()),
        _ => {
            let (who, call) = if (50..90).contains(&call) { (1, call - 50) } else { (0, call) };
            let hk = keys.borrow()[who].clone().expect("hotkey created");
            return hk.call(call_from_u32(call), a, b);
        }
    }
    0
}

fn replay(golden: &str) -> usize {
    let r = Replay::new(golden, dispatch);
    let keys = Box::new(RefCell::new([None::<HotKeyRef>, None::<HotKeyRef>]));
    r.target.set(&*keys as *const RefCell<[Option<HotKeyRef>; 2]> as *const c_void);
    r.run(|_, w| match w[0] {
        "new" => {
            keys.borrow_mut()[0] = Some(EeUiHotKey::new_detached(Some(host_current)));
            true
        }
        "copy" => {
            let form = w[1].parse::<isize>().unwrap() as *mut c_void;
            let src = keys.borrow()[0].clone().expect("source hotkey");
            let copied = EeUiHotKey::copy_detached(Some(host_current), &src, form);
            keys.borrow_mut()[1] = Some(copied);
            true
        }
        "free" => {
            let a = keys.borrow()[0].clone();
            if let Some(hk) = a {
                hk.release();
            }
            if w[1] == "1" {
                let b = keys.borrow()[1].clone();
                if let Some(hk) = b {
                    hk.release();
                }
            }
            true
        }
        _ => false,
    });
    r.checked.get()
}

#[test]
fn golden_replays() {
    assert!(replay(GOLDEN) > 600);
}

#[test]
#[should_panic(expected = "golden line")]
fn a_changed_keyboard_state_fails() {
    // every keyboard modifier state one higher: the fires that passed the state test no longer do
    let g: Vec<String> = GOLDEN
        .lines()
        .map(|l| match l.strip_prefix("set 574 0 ") {
            Some(rest) => {
                let w: Vec<&str> = rest.split(' ').collect();
                format!("set 574 0 {} {}", w[0].parse::<u32>().unwrap() + 1, w[1..].join(" "))
            }
            None => l.to_string(),
        })
        .collect();
    replay(&g.join("\n"));
}

#[test]
fn the_table_starts_empty() {
    assert_eq!(ee_ui_hotkey_count(), 0);
}
