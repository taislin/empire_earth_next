//! The model-backed form: [`FormHost`] answers the form's controls from [`CivChoiceForm`] and hands the rest to the
//! game's host; the list's clicks ([`click_line`]). The decisions themselves are `golden.rs`'s (the original's calls).

use super::*;
use crate::screens::civ_whole::{
    EeScreensCbOut, EE_SCREENS_CBW_CATEGORY_NAME_ID, EE_SCREENS_CBW_EXTRA_COST, EE_SCREENS_CBW_IS_POWER_LEVEL,
    EE_SCREENS_CBW_LEVEL_NAME_ID, EE_SCREENS_CBW_LOOKUP_LEVEL, EE_SCREENS_CBW_PERCENT, EE_SCREENS_CBW_STRING,
};
use crate::screens::save_load::EE_SCREENS_OP_POST_EVENT;

/// The game's calls, as the form hands them on.
#[derive(Default)]
struct Game {
    calls: Vec<String>,
    /// `EE_SCREENS_TEXT_PDCS_LOAD`'s answer
    load: u32,
    /// the civilizations' names and files (`EE_SCREENS_TEXT_PDCS_CIV_*`)
    civs: Vec<(&'static str, &'static str)>,
}

impl Game {
    fn call(&mut self, op: u32, a: u32) {
        self.calls.push(format!("call {op:#x} {a}"));
    }
    fn put(&mut self, which: u32, text: &[u8]) {
        self.calls.push(format!("put {which:#x} {}", String::from_utf8_lossy(text)));
    }
}

/// Each call logged as the op it was on the screens' host.
impl ChoiceCalls for Game {
    fn string(&mut self, id: u32) -> Option<Vec<u8>> {
        Some(format!("S{id}").into_bytes())
    }
    fn civilizations(&mut self) -> u32 {
        self.call(EE_SCREENS_GAME_PDCS_CIVS, 0);
        self.civs.len() as u32
    }
    fn civilization_name(&mut self, i: u32) -> Option<Vec<u8>> {
        self.civs.get(i as usize).map(|c| c.0.as_bytes().to_vec())
    }
    fn civilization_file(&mut self, i: u32) -> Option<Vec<u8>> {
        self.civs.get(i as usize).map(|c| c.1.as_bytes().to_vec())
    }
    fn load(&mut self, file: &[u8]) -> u32 {
        self.put(EE_SCREENS_TEXT_PDCS_LOAD, file);
        self.load
    }
    fn request(&mut self) {
        self.call(EE_SCREENS_GAME_PDCS_REQUEST, 0);
    }
    fn pause(&mut self) {
        self.call(EE_SCREENS_GAME_PDCS_PAUSE, 0);
    }
    fn post(&mut self, event: u32) {
        self.call(EE_SCREENS_OP_POST_EVENT, event);
    }
    fn close(&mut self) {
        self.call(EE_SCREENS_OP_CLOSE_FORM, 0);
    }
    fn pop(&mut self) {
        self.call(EE_SCREENS_OP_POP, 0);
    }
    fn message(&mut self, _: u32, text: &[u8]) {
        self.put(EE_SCREENS_TEXT_MESSAGE, text);
    }
}

/// The civilization tables and the lookups: eras 10 and 11 ("Era 10" has Greeks and Romans, 11 none), upgrades of
/// category 2 named "Cat 2", level 3 "Lvl 3", worth 25%.
struct Tables {
    loaded: Vec<u32>,
}

impl CbHost for Tables {
    fn op(&mut self, op: u32, _: usize, a: i64, _: i64, _: i64, _: &[u8], out: &mut EeScreensCbOut) -> i64 {
        match op {
            EE_SCREENS_CBW_STRING => {
                out.text = match a {
                    10 => b"Era 10".to_vec(),
                    11 => b"Era 11".to_vec(),
                    20 => b"Greeks".to_vec(),
                    21 => b"Romans".to_vec(),
                    102 => b"Cat 2".to_vec(),
                    203 => b"Lvl 3".to_vec(),
                    _ => return 3,
                };
                0
            }
            EE_SCREENS_CBW_LOOKUP_LEVEL => {
                out.values = vec![0.25f32.to_bits() as i64, 0.1f32.to_bits() as i64];
                1
            }
            EE_SCREENS_CBW_EXTRA_COST => 5,
            EE_SCREENS_CBW_CATEGORY_NAME_ID => {
                out.values = vec![100 + a];
                1
            }
            EE_SCREENS_CBW_LEVEL_NAME_ID => 200 + a,
            EE_SCREENS_CBW_PERCENT => {
                out.text = b"25%".to_vec();
                0
            }
            EE_SCREENS_CBW_IS_POWER_LEVEL => 0,
            _ => panic!("op {op}"),
        }
    }
}

impl CivChoiceGame for Tables {
    fn civilizations(&mut self) -> (Vec<i32>, Vec<(i32, i32)>) {
        (vec![10, 11, 12], vec![(10, 20), (10, 21), (12, 22)])
    }
    fn loaded_upgrades(&mut self) -> Vec<u32> {
        self.loaded.clone()
    }
}

fn run(game: &mut Game, tables: &mut Tables, state: &mut CivChoice, event: u32) {
    let mut host = FormHost { game, cb: tables, form: &mut state.form };
    assert_eq!(dispatch(&mut host, &mut state.loads, event), Some(0));
}

fn lines(list: &CivListBox) -> Vec<String> {
    list.lines.iter().map(|l| String::from_utf8_lossy(l).into_owned()).collect()
}

fn world() -> (Game, Tables, CivChoice) {
    let game = Game { civs: vec![("Romans", "romans.civ"), ("Greeks", "greeks.civ")], ..Game::default() };
    (game, Tables { loaded: vec![2 << 16 | 3] }, CivChoice::default())
}

#[test]
fn the_form_starts_as_its_table_rows() {
    let form = CivChoiceForm::default();
    assert!(form.civs.tabable && !form.stats.tabable);
    assert!(form.civs.upgrades_only && form.civs.sort && form.civs.show_points);
    assert!(!form.label_shown && form.civs.lines.is_empty() && form.civs.current().is_none());
}

#[test]
fn open_styles_fills_and_selects_the_first_civilization() {
    let (mut game, mut tables, mut state) = world();
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_OPEN);
    let form = &state.form;
    // the list: not sorted, the eras in order (a header for each with a name, 12 has none), the first civilization
    assert_eq!(
        lines(&form.civs),
        ["Era 10/0/Category", "Era 10/Greeks/ / / / / ", "Era 10/Romans/ / / / / ", "Era 11/0/Category"]
    );
    assert_eq!(form.civs.current(), Some(1));
    assert!(!form.civs.sort && !form.civs.auto_select && form.civs.upgrades_only);
    assert!(form.stats.sort && !form.stats.show_points && !form.stats.upgrades_only);
    // the selection's load posted, "Please wait" shown; the triggers, hot keys and tab stop are the screen's
    assert_eq!((form.label.as_slice(), form.label_shown), (&b"S31842"[..], true));
    assert_eq!(
        game.calls,
        [
            format!("call {EE_SCREENS_GAME_PDCS_CIVS:#x} 0"),
            format!("call {EE_SCREENS_OP_POST_EVENT:#x} {}", EE_SCREENS_PDCS_LOAD | 1 << 16),
            format!("call {EE_SCREENS_GAME_PDCS_PAUSE:#x} 0"),
        ]
    );
}

#[test]
fn a_posted_load_shows_the_upgrades_or_the_error() {
    let (mut game, mut tables, mut state) = world();
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_OPEN);
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_LOAD | 1 << 16);
    assert_eq!(game.calls[3], format!("put {EE_SCREENS_TEXT_PDCS_LOAD:#x} greeks.civ"));
    // the civilization's upgrade at its refund, with its category's header; the label hidden
    assert_eq!(lines(&state.form.stats), ["Cat 2/5/Category", "Cat 2/Lvl 3/10/131075/5/0/25%"]);
    assert!(!state.form.label_shown);
    // a file that does not load: the selection back to the first civilization, the error in the label
    game.load = 4;
    let civs = &mut state.form.civs;
    civs.select(2, false);
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_SELECT);
    let code = EE_SCREENS_PDCS_LOAD | 2 << 16;
    run(&mut game, &mut tables, &mut state, code);
    assert_eq!(state.form.civs.current(), Some(1));
    assert_eq!((state.form.label.as_slice(), state.form.label_shown), (&b"S7152"[..], true));
    assert!(state.form.stats.lines.is_empty());
}

#[test]
fn a_click_selects_a_civilization_and_fires_once() {
    let (mut game, mut tables, mut state) = world();
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_OPEN);
    assert_eq!(click_line(&mut tables, &mut state.form, 2), [EE_SCREENS_PDCS_SELECT, EE_SCREENS_PDCS_CLEAR]);
    assert_eq!(state.form.civs.current(), Some(2));
    // the same line again: no change, no selection event
    assert_eq!(click_line(&mut tables, &mut state.form, 2), [EE_SCREENS_PDCS_CLEAR]);
    // the header: the selection moves to the nearest civilization the other way
    assert_eq!(click_line(&mut tables, &mut state.form, 0), [EE_SCREENS_PDCS_SELECT, EE_SCREENS_PDCS_CLEAR]);
    assert_eq!(state.form.civs.current(), Some(1));
    // past the lines: only the button's event
    assert_eq!(click_line(&mut tables, &mut state.form, 9), [EE_SCREENS_PDCS_CLEAR]);
}

#[test]
fn ok_requests_the_selected_civilization_or_says_why_not() {
    let (mut game, mut tables, mut state) = world();
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_OK);
    assert_eq!(game.calls, [format!("put {EE_SCREENS_TEXT_MESSAGE:#x} S31846")]);
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_OPEN);
    game.calls.clear();
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_OK);
    assert_eq!(
        game.calls,
        [
            format!("call {EE_SCREENS_GAME_PDCS_CIVS:#x} 0"),
            format!("put {EE_SCREENS_TEXT_PDCS_LOAD:#x} greeks.civ"),
            format!("call {EE_SCREENS_GAME_PDCS_REQUEST:#x} 0"),
            format!("call {EE_SCREENS_OP_CLOSE_FORM:#x} 0"),
        ]
    );
}

#[test]
fn cancel_pops_immediately_without_a_load_or_request() {
    let (mut game, mut tables, mut state) = world();
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_OPEN);
    game.calls.clear();
    run(&mut game, &mut tables, &mut state, EE_SCREENS_PDCS_CANCEL);
    assert_eq!(game.calls, [format!("call {EE_SCREENS_OP_POP:#x} 0")]);
}
