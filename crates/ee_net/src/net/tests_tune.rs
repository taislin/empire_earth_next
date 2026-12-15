//! The tuning's golden (`golden_tune.txt`, recorded by tests/net/ne_tune_test over the Rust side, whose world traces
//! equal the original C++ members'): each recorded call is made again on a fresh `Tune` whose host answers from the
//! record; every op must be the next recorded one, and the state after each call the recorded one. Then the
//! conversions' edges.

use std::cell::RefCell;
use std::collections::VecDeque;

use crate::net::tune::*;

const GOLDEN: &str = include_str!("golden_tune.txt");

struct Replay {
    lines: RefCell<VecDeque<String>>,
}

impl Replay {
    fn pop(&self) -> String {
        self.lines.borrow_mut().pop_front().expect("the record ended")
    }
    fn op(&self, args: String) -> i64 {
        let line = self.pop();
        assert_eq!(line, format!("op {args}"), "the record's op against the Rust's");
        let answer = self.pop();
        answer.strip_prefix("= ").unwrap_or_else(|| panic!("`{answer}` for an answer")).parse().unwrap()
    }
}

impl TuneHost for Replay {
    fn get(&self, f: Field) -> u32 {
        self.op(format!("0 {}", f as u32)) as u32
    }
    fn set(&self, f: Field, value: u32) {
        self.op(format!("1 {} {value}", f as u32));
    }
    fn event_set(&self, which: u32) {
        self.op(format!("2 {which}"));
    }
    fn mm_outstanding(&self, number: u32) -> u8 {
        self.op(format!("3 {number}")) as u8
    }
    fn mm_highest_response_time(&self) -> u32 {
        self.op("4".into()) as u32
    }
    fn mm_highest_cpu(&self) -> u16 {
        self.op("5".into()) as u16
    }
    fn mm_lowest_ct(&self) -> u32 {
        self.op("6".into()) as u32
    }
    fn mm_resend(&self, number: u32) {
        self.op(format!("7 {number}"));
    }
    fn mm_who(&self, number: u32) -> u8 {
        self.op(format!("8 {number}")) as u8
    }
    fn mm_who_next(&self, slot: u8, number: u32) -> u8 {
        self.op(format!("9 {slot} {number}")) as u8
    }
    fn mm_num_clients(&self) -> u8 {
        self.op("10".into()) as u8
    }
    fn mm_slowest_responder(&self) -> u8 {
        self.op("11".into()) as u8
    }
    fn mm_slowest_client_cpu(&self) -> u8 {
        self.op("12".into()) as u8
    }
    fn mm_set_force_ct(&self, on: bool) {
        self.op(format!("13 {}", on as u32));
    }
    fn unregister_slot(&self, slot: u8) {
        self.op(format!("14 {slot}"));
    }
    fn before_removing_players(&self) {
        self.op("15".into());
    }
    fn boot_player(&self, slot: u8, was_booted: bool, game_is_exiting: bool) {
        self.op(format!("16 {slot} {} {}", was_booted as u32, game_is_exiting as u32));
    }
    fn report_laggers(&self, slots: &[u8], warning: bool) {
        let hex: String =
            if slots.is_empty() { "-".into() } else { slots.iter().map(|b| format!("{b:02x}")).collect() };
        self.op(format!("17 {hex} {}", warning as u32));
    }
    fn remove_player_input(&self, slot: u8) {
        self.op(format!("18 {slot}"));
    }
}

fn replay(lines: Vec<String>) {
    let mut lines: VecDeque<String> = lines.into();
    let first = lines.pop_front().unwrap();
    let decrement = first.strip_prefix("new ").expect("the record starts with the constructor").parse().unwrap();
    let t = Tune::new(Replay { lines: RefCell::new(lines) }, decrement);
    loop {
        let Some(line) = t.host.lines.borrow_mut().pop_front() else { break };
        if let Some(state) = line.strip_prefix("state ") {
            let s = t.state();
            assert_eq!(format!("{} {} {}", s[0], s[8], s[11]), state, "the tuning's state");
            continue;
        }
        let call = line.strip_prefix("call ").unwrap_or_else(|| panic!("`{line}` between calls"));
        let w: Vec<&str> = call.split(' ').collect();
        let r: i64 = match w[0] {
            "0" => t.tune_server() as i64,
            "1" => t.tune_for_slow_network() as i64,
            "2" => t.tune_for_slow_cpu() as i64,
            "3" => {
                t.boot_all_laggers(w[1].parse().unwrap());
                0
            }
            "4" => {
                t.boot_the_slowest_responder();
                0
            }
            "5" => {
                t.boot_the_slowest_client_cpu();
                0
            }
            _ => t.slowest_client_cpu() as i64,
        };
        let ret = t.host.pop();
        assert_eq!(ret, format!("ret {r}"), "the call's answer");
    }
}

#[test]
fn the_tune_golden_replays() {
    let mut seqs: Vec<Vec<String>> = Vec::new();
    for line in GOLDEN.lines() {
        if line.starts_with("seq ") {
            seqs.push(Vec::new());
        } else {
            seqs.last_mut().unwrap().push(line.to_string());
        }
    }
    assert!(seqs.len() >= 40);
    for s in seqs {
        replay(s);
    }
}

#[test]
fn the_conversions_are_x86_64s() {
    // a float to unsigned char: 32-bit truncation, the low byte (out of range: 0x80000000's, 0)
    assert_eq!(f32_to_u8(39.9), 39);
    assert_eq!(f32_to_u8(300.5), 300u32 as u8);
    assert_eq!(f32_to_u8(1.0e10), 0);
    assert_eq!(f32_to_u8(f32::INFINITY), 0);
    assert_eq!(f32_to_u8(f32::NAN), 0);
    // a float to unsigned long: 64-bit truncation, the low 32 bits
    assert_eq!(f32_to_u32(13.99), 13);
    assert_eq!(f32_to_u32(4294967296.0 + 4096.0), 4096);
    assert_eq!(f32_to_u32(1.0e30), 0);
    // a server that has not sent: 40 PTs a second over a 0xffffffff interval (then 0xfe PTs per CT)
    let x = 40.0f32 / (1000.0f32 / 4294967295u32 as f32);
    assert_eq!(f32_to_u32(x), x as u32);
    assert!(f32_to_u32(x) >= 0xff);
}

/// A server with the game's defaults (125 and 15 PTs a second at most and least, a 30 percent tuning threshold: the
/// cost factor 100 / 30, a 350 ms send interval) and one client whose average physics tick is `cpu` ms.
struct Pace {
    cpu: u16,
    fields: RefCell<std::collections::HashMap<u32, u32>>,
}

impl Pace {
    fn new(cpu: u16) -> Self {
        let fields = [
            (Field::SendInterval, 350),
            (Field::MaxPTsPerSecond, 125),
            (Field::MinPTsPerSecond, 15),
            (Field::CostFactor, (100.0f32 / 30.0).to_bits()),
        ];
        Pace { cpu, fields: RefCell::new(fields.into_iter().map(|(f, v)| (f as u32, v)).collect()) }
    }
}

impl TuneHost for Pace {
    fn get(&self, f: Field) -> u32 {
        self.fields.borrow().get(&(f as u32)).copied().unwrap_or(0)
    }
    fn set(&self, f: Field, value: u32) {
        self.fields.borrow_mut().insert(f as u32, value);
    }
    fn event_set(&self, _: u32) {}
    fn mm_outstanding(&self, _: u32) -> u8 {
        0
    }
    fn mm_highest_response_time(&self) -> u32 {
        0
    }
    fn mm_highest_cpu(&self) -> u16 {
        self.cpu
    }
    fn mm_lowest_ct(&self) -> u32 {
        0
    }
    fn mm_resend(&self, _: u32) {}
    fn mm_who(&self, _: u32) -> u8 {
        0xff
    }
    fn mm_who_next(&self, _: u8, _: u32) -> u8 {
        0xff
    }
    fn mm_num_clients(&self) -> u8 {
        1
    }
    fn mm_slowest_responder(&self) -> u8 {
        0xff
    }
    fn mm_slowest_client_cpu(&self) -> u8 {
        0xff
    }
    fn mm_set_force_ct(&self, _: bool) {}
    fn unregister_slot(&self, _: u8) {}
    fn before_removing_players(&self) {}
    fn boot_player(&self, _: u8, _: bool, _: bool) {}
    fn report_laggers(&self, _: &[u8], _: bool) {}
    fn remove_player_input(&self, _: u8) {}
}

/// The PTs a second and a communications tick the CPU tuning sets for an average physics tick of `cpu` ms.
fn paced(cpu: u16) -> (u32, u32) {
    let t = Tune::new(Pace::new(cpu), 10);
    assert!(t.tune_for_slow_cpu());
    (t.host.get(Field::PTsPerSecond), t.host.get(Field::PTsPerCt))
}

#[test]
fn the_pt_rate_steps_up_when_the_physics_tick_reaches_two_ms() {
    // 1000 / (ms * 3.33) narrowed to a byte as the original did: 1 ms is 300, whose low byte is 44; 2 ms is 150, past
    // the maximum. So a physics tick that slows from under 2 ms on average to 2 ms almost triples the PT rate, and
    // the local server runs that much further ahead of a halted simulation (the fixture's iced exercise checks the
    // lead: fixture_game.py ICED_MAX_LEAD; Wave 5's media table scan, 8a38841b3, made exactly this step).
    assert_eq!(paced(0), (44, 15), "an average under 1 ms counts as 1");
    assert_eq!(paced(1), (44, 15));
    assert_eq!(paced(2), (125, 43));
    assert_eq!(paced(3), (100, 35));
    assert_eq!(paced(10), (30, 10));
    assert_eq!(paced(25), (15, 5), "the minimum");
}
