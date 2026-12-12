//! UIHotKey's golden (`golden_hotkeyobj.txt`): the first sequences the round-20 driver (`build/ui20`) printed over
//! UIHotKey.cpp/.h at the round's base (a world of the keyboard's entities, their values and presses, the modifier
//! states, the events and forms; two hot keys, A by the default constructor and B copied from A partway), replayed op
//! for op against the Rust objects. Calls on B are numbered 50 higher; the driver's own: 90..92 the inline setters
//! (`SetEnabled`, `SetAlwaysFire`, `SetForm` on hot key b), 99 a digest of both objects.

use std::cell::RefCell;
use std::collections::VecDeque;

use super::*;

/// Operations on the keyboard and the attached events. Numeric values are the original replay trace IDs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Op {
    /// *Pure*: entity `a`'s `GetValue()`.
    Value = 570,
    /// *Pure*: entity `a`'s `JustDoublePressed()`.
    DoublePressed = 571,
    /// *Pure*: entity `a`'s `JustPressed()`.
    JustPressed = 572,
    /// *Pure*: entity `a`'s `JustUnpressed()`.
    JustUnpressed = 573,
    /// *Pure*: `gISKeyboard->GetModifierState()`.
    KeyboardState = 574,
    /// *Pure*: `ISKeyboard::ComputeModifierState(a)`.
    ModifierState = 575,
    /// *Pure*: entity `a`'s `GetIndex()`.
    KeyIndex = 576,
    /// *Pure*: the entity `gISKeyboard->GetEntity(a, ...)` gives (NULL for a code without a key).
    Entity = 577,
    /// Event `a`'s `Uninitialize()` (b 0), `Dereference()` (1), `Reference()` (2) or `Initialize()` (3).
    EventCall = 578,
    /// Event `a`'s `ProcessEvent(the form, this hot key)`.
    Process = 579,
    /// *Pure*: `gISKeyboard->GetEntity(a, ...)`'s result.
    EntityResult = 582,
}

#[derive(Debug)]
struct Trace(fn(HotKey, Op, isize, isize) -> isize);

impl Trace {
    fn read(&self, op: Op, arg: usize) -> isize {
        self.0(HotKey::default(), op, arg as isize, 0)
    }
}

impl HotKeyHost for Trace {
    fn event_call(&self, key: HotKey, event: hotkey::Event, call: EventCall) {
        self.0(key, Op::EventCall, event as isize, call as isize);
    }
    fn process(&self, key: HotKey, event: hotkey::Event) {
        self.0(key, Op::Process, event as isize, 0);
    }
    fn binding(&self, scan: ScanCode) -> (usize, i32) {
        (self.read(Op::Entity, scan.0 as usize) as usize, self.read(Op::EntityResult, scan.0 as usize) as i32)
    }
    fn modifier_state(&self, scan: ScanCode) -> u32 {
        self.read(Op::ModifierState, scan.0 as usize) as u32
    }
    fn keyboard_state(&self) -> u32 {
        self.read(Op::KeyboardState, 0) as u32
    }
    fn key_index(&self, handle: usize) -> ScanCode {
        ScanCode(self.read(Op::KeyIndex, handle) as u32)
    }
    fn value(&self, handle: usize) -> i32 {
        self.read(Op::Value, handle) as i32
    }
    fn key_test(&self, handle: usize, event: HotKeyEvent) -> bool {
        match event {
            HotKeyEvent::DoublePressed => self.read(Op::DoublePressed, handle) != 0,
            HotKeyEvent::JustPressed => self.read(Op::JustPressed, handle) != 0,
            HotKeyEvent::Pressed => self.value(handle) > 0,
            HotKeyEvent::JustUnpressed => self.read(Op::JustUnpressed, handle) != 0,
        }
    }
}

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

fn dispatch(keys: &[Option<HotKeyRef>; 2], call: u32, a: isize, b: isize) -> isize {
    match call {
        90 => {
            if let Some(k) = keys[b as usize].as_ref() {
                k.set_enabled(a != 0);
            }
        }
        91 => {
            if let Some(k) = keys[b as usize].as_ref() {
                k.set_always_fire(a != 0);
            }
        }
        92 => {
            if let Some(k) = keys[b as usize].as_ref() {
                k.set_form(a as usize);
            }
        }
        99 => return digest(keys),
        _ => {
            let (who, call) = if (50..90).contains(&call) { (1, call - 50) } else { (0, call) };
            let hk = keys[who].clone().expect("hotkey created");
            match call {
                3 => hk.release(),
                4 => {
                    let e = match a {
                        0 => HotKeyEvent::DoublePressed,
                        1 => HotKeyEvent::JustPressed,
                        2 => HotKeyEvent::Pressed,
                        _ => HotKeyEvent::JustUnpressed,
                    };
                    hk.set_event(e, b as usize);
                }
                5 => hk.set_modifier(a as u32, b as usize),
                6 => hk.set_key(a as u32),
                7 => hk.count_keys(),
                8 => return hk.fire_events() as isize,
                _ => panic!("unexpected hotkey call {call}"),
            }
        }
    }
    0
}

// The driver answers keyboard queries with its last `set` and records event calls in order.
// No hotkey operation writes floats or returns a nonzero event result.
#[derive(Default)]
struct World {
    answers: BTreeMap<(u32, isize), isize>,
    trace: VecDeque<String>,
}

thread_local! {
    static WORLD: RefCell<World> = RefCell::default();
}

const ZERO: &str = "00000000 00000000 00000000 00000000";

fn host_current(_: HotKey, op: Op, a: isize, b: isize) -> isize {
    WORLD.with_borrow_mut(|world| match op {
        Op::EventCall | Op::Process => {
            world.trace.push_back(format!("op {} {a} {b} 0 0 {ZERO}", op as u32));
            world.trace.push_back(format!("= 0 {ZERO}"));
            0
        }
        _ => world.answers[&(op as u32, a)],
    })
}

fn replay(golden: &str) -> usize {
    let mut keys = [None::<HotKeyRef>, None];
    let mut checked = 0;
    for (i, line) in golden.lines().enumerate() {
        let w: Vec<_> = line.split_ascii_whitespace().collect();
        let number = |at: usize| w[at].parse::<isize>().unwrap();
        if let Some(actual) = WORLD.with_borrow_mut(|world| world.trace.pop_front()) {
            assert_eq!(actual, line, "golden line {}", i + 1);
            checked += usize::from(w[0] != "=");
            continue;
        }
        match w[0] {
            "seq" => WORLD.with_borrow_mut(|world| world.answers.clear()),
            "set" => WORLD.with_borrow_mut(|world| {
                world.answers.insert((number(1) as u32, number(2)), number(3));
            }),
            "new" => keys[0] = Some(EeUiHotKey::new_detached(&Trace(host_current))),
            "copy" => {
                let src = keys[0].as_ref().expect("source hotkey");
                keys[1] = Some(EeUiHotKey::copy_detached(&Trace(host_current), src, number(1) as usize));
            }
            "free" => {
                // Release the events, retaining both snapshots for the next digest as the driver did.
                for key in keys.iter().take(1 + number(1) as usize).flatten() {
                    key.release();
                }
            }
            "call" => {
                let result = dispatch(&keys, number(1) as u32, number(2), number(3));
                WORLD.with_borrow_mut(|world| world.trace.push_back(format!("ret {result} {ZERO}")));
            }
            _ => panic!("golden line {}: unexpected {line}", i + 1),
        }
    }
    WORLD.with_borrow(|world| assert!(world.trace.is_empty(), "golden line after end"));
    checked
}

#[test]
fn golden_replays() {
    assert_eq!(replay(GOLDEN), 618);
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
fn database_slots_and_copies_have_separate_lifetimes() {
    struct File(u32);
    impl HotKeyFile for File {
        fn open(&mut self) {}
        fn read_count(&mut self, count: &mut u32) -> i32 {
            *count = 3;
            0
        }
        fn read_record(&mut self, record: &mut hotkey::HotKeyRecord) -> i32 {
            let id = if self.0 < 2 { self.0 as i32 } else { -1 };
            record[4..8].copy_from_slice(&id.to_le_bytes());
            if self.0 == 0 {
                record[108..112].copy_from_slice(&42_u32.to_le_bytes());
                record[112..116].copy_from_slice(&keys::KEY_NONE.to_le_bytes());
                record[116..120].copy_from_slice(&keys::KEY_NONE.to_le_bytes());
                record[120..].copy_from_slice(&37_u32.to_le_bytes());
            }
            // A short second read updates only the ID. The previous binding must survive.
            self.0 += 1;
            if self.0 == 2 {
                9
            } else {
                0
            }
        }
        fn close(&mut self) {
            assert_eq!(self.0, 3);
        }
    }
    fn keyboard(_: HotKey, op: Op, a: isize, _: isize) -> isize {
        match op {
            Op::Entity => a + 1000,
            Op::ModifierState => 1,
            Op::EntityResult => 0,
            _ => panic!("unexpected {op:?}"),
        }
    }

    assert!(table().is_empty());
    assert_eq!(create_all(&mut File(0), &Trace(keyboard)), 0);
    assert_eq!(table().len(), 3);
    assert_ne!(table()[0], HotKey::default(), "slot zero is populated but reserved");
    for i in [-1, 0, 2, 3, i32::MAX] {
        assert_eq!(database_key(i), HotKey::default());
    }
    let key = database_key(1);
    let src = hotkey(key).unwrap();
    assert_eq!(src.key(), 1037);
    assert_eq!(src.modifier(0), 1042);
    assert_eq!(src.key_count(), 2);
    let copy = EeUiHotKey::create_copy(&Trace(keyboard), &src, 0);
    delete_all();
    assert_eq!(database_key(1), HotKey::default());
    assert!(hotkey(key).is_none());
    assert_eq!(hotkey(copy).unwrap().key_count(), 2);
    EeUiHotKey::destroy(copy);
    assert!(hotkey(copy).is_none());
}

#[test]
fn release_callbacks_see_the_handle_already_removed() {
    fn host(key: HotKey, op: Op, _: isize, call: isize) -> isize {
        assert_eq!(op, Op::EventCall);
        let releasing = call == EventCall::Uninitialize as isize || call == EventCall::Dereference as isize;
        assert_eq!(hotkey(key).is_none(), releasing);
        0
    }
    let key = EeUiHotKey::create(&Trace(host));
    let event = 1;
    let live = hotkey(key).unwrap();
    live.set_event(HotKeyEvent::JustPressed, event);
    EeUiHotKey::destroy(key);
    assert_eq!(live.event(HotKeyEvent::JustPressed), 0);
}

#[test]
fn temporary_key_is_registered_with_its_form_and_binding() {
    fn keyboard(_: HotKey, op: Op, a: isize, _: isize) -> isize {
        match op {
            Op::Entity => a + 1000,
            Op::EntityResult => 0,
            _ => panic!("unexpected {op:?}"),
        }
    }
    let handle = EeUiHotKey::create_bound(&Trace(keyboard), 23, ScanCode(37));
    let key = hotkey(handle).unwrap();
    assert_eq!((key.form(), key.key(), key.key_count()), (23, 1037, 1));
    assert!(!key.always_fire());
    key.set_always_fire(true);
    assert!(key.always_fire());
    EeUiHotKey::destroy(handle);
    assert!(hotkey(handle).is_none());
    assert!(display_name(handle).is_empty());
}

/// Exercise the real keyboard through the default host, including modifier and held-key state.
#[test]
fn shift_and_a_dispatch_press_hold_and_release_on_the_system_keyboard() {
    use super::hotkey::Event;
    use ee_base::input::ffi::{ee_input_handle_event, ee_input_keyboard_refresh, ee_input_keyboard_resume};
    use ee_base::plat_ui::event::{PLAT_EVENT_KEY_DOWN as KEY_DOWN, PLAT_EVENT_KEY_UP as KEY_UP};

    // SAFETY: a null window selects the headless input path and no window is accessed.
    assert_eq!(unsafe { system::initialize_globals(core::ptr::null_mut(), false, 0, 250) }, 0);
    struct Shutdown;
    impl Drop for Shutdown {
        fn drop(&mut self) {
            system::ee_input_shutdown(false);
        }
    }
    let _shutdown = Shutdown;
    let k = system::system_keyboard();
    #[derive(Debug)]
    struct Events(Mutex<Vec<Event>>);
    impl HotKeyHost for Events {
        fn event_call(&self, _: HotKey, _: Event, _: EventCall) {}
        fn process(&self, _: HotKey, event: Event) {
            self.0.lock().unwrap().push(event);
        }
    }
    static EVENTS: Events = Events(Mutex::new(Vec::new()));
    let key = EeUiHotKey::new_detached(&EVENTS);
    key.set_modifier(0xe1, 0);
    key.set_key(0x1e);
    key.set_event(HotKeyEvent::JustPressed, 17);
    key.set_event(HotKeyEvent::Pressed, 18);
    key.set_event(HotKeyEvent::JustUnpressed, 19);
    assert_eq!(key.key_count(), 2);
    ee_input_keyboard_resume(k, 0);
    ee_input_handle_event(KEY_DOWN, 0x36, 0, 0, 0, 0.0);
    ee_input_keyboard_refresh(k, 10);
    assert!(!key.fire_events());
    ee_input_handle_event(KEY_DOWN, 0x1e, 0, 0, 0, 0.0);
    ee_input_keyboard_refresh(k, 20);
    assert_eq!(EVENTS.value(key.modifier(0)), 1);
    assert_eq!(EVENTS.value(key.key()), 1);
    assert_eq!(EVENTS.keyboard_state(), 1);
    assert!(key.fire_events());
    ee_input_keyboard_refresh(k, 30);
    assert!(key.fire_events());
    key.set_enabled(false);
    ee_input_keyboard_refresh(k, 40);
    assert!(!key.fire_events());
    key.set_enabled(true);
    ee_input_handle_event(KEY_UP, 0x1e, 0, 0, 0, 0.0);
    ee_input_keyboard_refresh(k, 50);
    assert!(key.fire_events());
    ee_input_keyboard_refresh(k, 60);
    assert!(!key.fire_events());
    assert_eq!(*EVENTS.0.lock().unwrap(), [17, 18, 19]);
    key.release();
}
