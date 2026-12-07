//! TEST ONLY: the civilization builder's steps of the scripted scenario editor gate (the "cb" command; was
//! EESimCivBuilder.cpp; tools/sim_editor.py --civbuilder over tools/sim_editor/civbuilder.txt).
//!
//! The builder is opened as a person opens it (the editor's civilization builder button: the creator over the
//! editor's civilization; or the game's paths: the edit of the current player's, the civilization timer), then driven
//! through its forms' controls (7 the builder, 15 the name dialog, 16 save, 17 load, and the message boxes), and
//! digested through what a person sees and what the game keeps: every control of a form (texts, lists, selections,
//! flags), the forms on the stack, the editor's and the players' civilizations, the edited civilization, and the
//! civilization files' bytes.
//!   cb open                         the editor's civilization builder button released (EESEEOpenCivBuilder)
//!   cb edit | cb timer              CivBuilderEditCivilization | EEProcessTimerExpired (the game's paths)
//!   cb blink 0|1                    EESetCivBuilderButtonBlinking
//!   cb fire FORM ID                 a form's button released (ButtonUp, as by the mouse); ID 0x.. or decimal
//!   cb event FORM ID TRIGGER        a control's trigger event (0x3e8.., e.g. 0x3f0 a list's release) processed
//!   cb pick FORM ID LINE            a list's line selected with its event (its ChangeSelectionIndex)
//!   cb pickname FORM ID NAME        a list's line NAME selected with its event
//!   cb reset FORM ID                a list's ResetSelection; cb tab FORM ID: its TabbedTo
//!   cb copy FORM ID                 a list's CopyData and its snapshot
//!   cb text FORM ID TEXT            an edit box's text ('_' a space, '-' none)
//!   cb answer ID                    the message box on top: its button ID (1 OK/Yes, 2 No) released
//!   cb form FORM                    the form's controls; cb top: the form on top's
//!   cb state                        the stack (and a message box on top: its controls), the editor's and the
//!                                   current player's civilizations, the edited one
//!   cb file NAME | cb rm NAME       Users\default\Civilizations\NAME.civ: its bytes as hex | deleted
//!   cb put NAME HEX                 such a file written from hex bytes
//!   cb save NAME 0|1                CivBuilderSaveCivilization (the campaign's path with 1)
//!   cb load NAME                    EELoadCivilization from the user's directory: its result, name and upgrades
//!   cb apply PLAYER NAME            EEApplyCivilizationFile to a player, then its civilization
//!   cb flag freecam|custom|scenario 0|1   gFreeCamera, gAllowCustomCivs, gIsScenarioGame set
//!   cb close                        the form on top popped
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use crate::gamecpp as gc;

use ee_render::gx::cformat::strtoul_0;

use super::sed_digest::{colour, event_class, strip_class};
use super::sed_host::{self as x, h, hs, ht, sel, EeSimDriverSed as O};

/// The bytes as lower-case hex.
pub fn hexed(data: &[u8]) -> String {
    data.iter().map(|b| format!("{b:02x}")).collect()
}

/// "[a,b,...]" of upgrade ids.
pub fn upgrades(list: &[u32]) -> String {
    format!("[{}]", list.iter().map(|u| u.to_string()).collect::<Vec<_>>().join(","))
}

/// A word's text: '-' none, '_' a space.
pub fn word(w: &str) -> String {
    if w == "-" {
        String::new()
    } else {
        w.replace('_', " ")
    }
}

/// "PUT" hex: two digits a byte (strtoul base 16 of each pair; an odd last digit dropped).
pub fn unhex(text: &str) -> Vec<u8> {
    let b = text.as_bytes();
    let mut out = Vec::new();
    let mut i = 0;
    while i + 1 < b.len() {
        let pair = std::str::from_utf8(&b[i..i + 2]).unwrap_or("");
        let digits: String = pair.trim_start().chars().take_while(|c| c.is_ascii_hexdigit()).collect();
        out.push(u32::from_str_radix(&digits, 16).unwrap_or(0) as u8);
        i += 2;
    }
    out
}

fn number(text: &str) -> u32 {
    strtoul_0(text) as u32
}

fn form(id: &str) -> usize {
    h(O::UiFormById, 0, &[number(id) as i64]) as usize
}

fn control(f: &str, id: &str) -> usize {
    let form = form(f);
    if form == 0 {
        0
    } else {
        h(O::UiFormControlById, form, &[number(id) as i64]) as usize
    }
}

fn quoted(text: &str) -> String {
    format!("'{text}'")
}

/// A control's or form's class: a shell's is the class its kind replaces.
fn class_of(shell: usize, name: O, object: usize) -> String {
    if shell != 0 {
        super::sim_ops::ht(super::sim_ops::EeSimDriverSim::ShellKindName, shell, 0)
    } else {
        strip_class(ht(name, object, 0))
    }
}

/// A form's controls: index, class, id, display mode, then a label's lines, an edit box's text, a list's flags,
/// selection and every line, a button's trigger events.
fn form_digest(form: usize, out: &mut Vec<String>) {
    if form == 0 {
        out.push("  no form".into());
        return;
    }
    let count = super::sim_ops::h(super::sim_ops::EeSimDriverSim::FormControlCount, form, &[]) as u32;
    out.push(format!(
        "  form {} {} controls {count}",
        super::sim_ops::h(super::sim_ops::EeSimDriverSim::FormId, form, &[]) as u32,
        class_of(h(O::UiFormShellOf, form, &[]) as usize, O::UiFormTypeName, form)
    ));
    for i in 0..count {
        let c = super::sim_ops::h(super::sim_ops::EeSimDriverSim::FormControl, form, &[i as i64]) as usize;
        if c == 0 {
            continue;
        }
        let mut line = format!(
            "  c{i} {} id={} m={}",
            super::sed_digest::type_name(c),
            h(O::ControlId, c, &[]) as u32,
            x::display_mode(c)
        );
        let b01 = |op: O| if h(op, c, &[]) != 0 { "1" } else { "0" };
        if h(O::IsCivList, c, &[]) != 0 {
            let state = crate::screens::civ_list_state::get(c);
            let b01s = |v: bool| if v { "1" } else { "0" };
            let selection = sel(O::ListSelection, c);
            let n = x::line_count(c);
            line += &format!(
                " upgradesonly={} points={} sort={} tab={} auto={} has={} ix={} hc={} n={n} sel={}",
                b01s(state.upgrades_only),
                b01s(state.show_points),
                b01s(state.sort),
                b01(O::ControlTabable),
                b01(O::ListAutoSelect),
                b01(O::ListHasSelection),
                h(O::ListSelectionIndex, c, &[]) as u32,
                colour(state.header),
                selection.map_or_else(|| "none".to_string(), |v| v.to_string())
            );
            out.push(line);
            for k in 0..n {
                out.push(format!("    {k} {}", quoted(&ht(O::ListData, c, k as i64))));
            }
            continue;
        }
        if h(O::IsList, c, &[]) != 0 {
            let n = x::line_count(c);
            line += &format!(
                " n={n} sel={}",
                sel(O::ListSelection, c).map_or_else(|| "none".to_string(), |v| v.to_string())
            );
            for k in 0..n.min(8) {
                line += &format!(" {}", quoted(&ht(O::ListData, c, k as i64)));
            }
        } else if h(O::IsEdit, c, &[]) != 0 {
            let n = h(O::EditLineCount, c, &[]) as u32;
            line += &format!(" lines={n} {}", if n > 0 { quoted(&ht(O::EditText, c, 0)) } else { "''".into() });
        } else if h(O::IsTextLabel, c, &[]) != 0 {
            let n = h(O::LabelLineCount, c, &[]) as u32;
            line += &format!(" lines={n}");
            for k in 0..n.min(4) {
                line += &format!(" {}", quoted(&ht(O::LabelText, c, k as i64)));
            }
        }
        // kControlTriggerRangeChanged .. kControlTriggerRightButtonUp
        for t in x::TRIGGER_RANGE_CHANGED..=x::TRIGGER_RANGE_CHANGED + 14 {
            let e = x::trigger_event(c, t);
            if e != 0 {
                line += &format!(" e{}={}", t - x::TRIGGER_RANGE_CHANGED, event_class(e));
            }
        }
        out.push(line);
    }
}

#[cfg(not(test))]
use crate::screens::civ_whole_ffi::apply_civilization_file;

/// The user's civilization file loaded (the game's calls: none in the tests).
#[cfg(not(test))]
fn load_user_civilization(file: &[u8], name: usize, list: &mut Vec<u32>) -> i32 {
    crate::screens::civ_load::load_civilization(&mut crate::screens::game_cpp::Ffi, file, true, name, list)
}

#[cfg(test)]
fn load_user_civilization(_: &[u8], _: usize, _: &mut Vec<u32>) -> i32 {
    unreachable!("no C++ in the tests")
}

#[cfg(test)]
fn apply_civilization_file(_: &[u8], _: usize) -> i32 {
    unreachable!("no C++ in the tests")
}

fn civ_list(list: &ee_sim::units::player_civ::EeCivUpgradeList) -> Vec<u32> {
    list.as_slice().iter().map(|&u| u as u32).collect()
}

/// A civilization's name, points and upgrades (`label none` without one).
fn civ_digest(label: &str, civ: usize) -> String {
    if civ == 0 {
        return format!("  {label} none");
    }
    let f = &*crate::civilization::fields(civ);
    format!(
        "  {label} name={} points={} max={} unchanged={} nopoints={} bought={} deferred={}",
        quoted(&String::from_utf8_lossy(&f.mName.bytes_vec())),
        f.mAvailablePoints,
        f.mMaxPoints,
        f.mUnchanged as i64,
        f.mNoPointsAdded as i64,
        upgrades(&civ_list(&f.mPurchasedUpgrades)),
        upgrades(&civ_list(&f.mDeferredUpgrades))
    )
}

// the edited civilization as the builder keeps it (ee_screens civ_whole.rs: its TEST ONLY queries)
fn query(what: u32, k: u32) -> i64 {
    x::ee_screens_cb_civilization_query(what, k)
}

fn query_list(count: u32, item: u32) -> String {
    let items: Vec<String> = (0..query(count, 0)).map(|i| query(item, i as u32).to_string()).collect();
    format!("[{}]", items.join(","))
}

fn rust_text(get: fn(&mut [u8]) -> usize) -> String {
    let n = get(&mut []);
    let mut buffer = vec![0u8; n];
    get(&mut buffer);
    format!("'{}'", String::from_utf8_lossy(&buffer))
}

fn edit_digest() -> String {
    let kind = query(0, 0);
    if kind == 0 {
        return "  edit none".into();
    }
    let kinds = ["", "edit", "create", "create-unlimited"];
    let q = |what: u32| query(what, 0).to_string();
    format!(
        "  edit {} name={} left={} max={} raw={} player={} choices={} canchange={} upgrades={} ids={}",
        kinds[kind as usize],
        rust_text(x::ee_screens_cb_civilization_name),
        q(1),
        q(2),
        q(3),
        q(4),
        q(5),
        q(6),
        query_list(7, 8),
        query_list(9, 10)
    )
}

/// Users\default\Civilizations\`name`.civ
fn user_spec(name: &str) -> usize {
    let spec = x::spec_in("Users\\default\\Civilizations\\");
    hs(O::SpecSetFile, spec, &format!("{name}.civ"));
    spec
}

/// One "cb" step (on the UI thread, in the step's action): false for an unknown sub-command.
pub fn step(w: &[String], out: &mut Vec<String>) -> bool {
    let c = w.get(1).map_or("", |s| s.as_str());
    let arg = |i: usize| w.get(i).map_or("", |s| s.as_str());
    match c {
        "open" => {
            let button = x::control_by_id(17);
            let e = x::trigger_event(button, x::TRIGGER_BUTTON_UP);
            if e != 0 {
                x::process_event(e, button);
            }
        }
        "edit" => out.push(format!("  edit -> {}", h(O::CivEdit, 0, &[]) as i32)),
        "timer" => out.push(format!("  timer -> {}", h(O::CivTimer, 0, &[]) as i32)),
        "blink" => {
            out.push(format!("  blink -> {}", h(O::CivBlink, 0, &[(number(arg(2)) != 0) as i64]) as i32));
            let main = h(O::UiFormById, 0, &[11]) as usize; // kFormMainGame
                                                            // kMainGameCivSelectorBuilder, kMainGameLargeCivBuilderAlert
            for k in [5i64, 234] {
                let button = if main == 0 {
                    0
                } else {
                    super::sim_ops::h(super::sim_ops::EeSimDriverSim::FormControl, main, &[k]) as usize
                };
                out.push(format!(
                    "  main c{k} {}",
                    if button == 0 { "none".to_string() } else { format!("m={}", x::display_mode(button)) }
                ));
            }
        }
        "fire" => {
            let b = control(arg(2), arg(3));
            if b == 0 || h(O::IsButton, b, &[]) == 0 {
                out.push("  fire: no button".into());
            } else {
                h(O::ButtonUp, b, &[]);
            }
        }
        "event" => {
            // cb event FORM ID TRIGGER: a control's trigger event (0x3e8..) processed
            let ctl = control(arg(2), arg(3));
            let e = if ctl == 0 { 0 } else { x::trigger_event(ctl, number(arg(4))) };
            if e == 0 {
                out.push("  event: none".into());
            } else {
                out.push(format!("  event -> {}", h(O::ProcessEventOn, e, &[form(arg(2)) as i64, ctl as i64]) as i32));
            }
        }
        "pick" => {
            let l = control(arg(2), arg(3));
            if l == 0 || h(O::IsList, l, &[]) == 0 {
                out.push("  pick: no list".into());
            } else {
                h(O::ListChangeSelection, l, &[number(arg(4)) as i64, 1, 0]);
            }
        }
        "pickname" => {
            // cb pickname FORM ID NAME: a file list's line NAME selected with its event
            let l = control(arg(2), arg(3));
            let l = if l != 0 && h(O::IsList, l, &[]) != 0 { l } else { 0 };
            let name = word(arg(4));
            let n = if l != 0 { x::line_count(l) } else { 0 };
            let mut k = 0;
            while l != 0 && k < n && x::hsa(O::ListDataEquals, l, &[k as i64], &name) == 0 {
                k += 1;
            }
            if l == 0 || k == n {
                out.push("  pickname: none".into());
            } else {
                out.push(format!("  pickname line {k}"));
                h(O::ListChangeSelection, l, &[k as i64, 1, 0]);
            }
        }
        "reset" | "tab" => {
            let l = control(arg(2), arg(3));
            if l == 0 || h(O::IsCivList, l, &[]) == 0 {
                out.push(format!("  {c}: no list"));
            } else if c == "reset" {
                h(O::CivListReset, l, &[]);
            } else {
                h(O::CivListTabbedTo, l, &[]);
            }
        }
        "copy" => {
            // cb copy FORM ID: a list's CopyData, then its snapshot's flags
            let l = control(arg(2), arg(3));
            if l == 0 || h(O::IsCivList, l, &[]) == 0 {
                out.push("  copy: no list".into());
            } else {
                let result = h(O::CivListCopyData, l, &[]) as i32;
                out.push(format!(
                    "  copy -> {result} points={} hc={} has={} drawn={}",
                    crate::screens::civ_list_state::get(l).copied_points as i64,
                    colour(crate::screens::civ_list_state::get(l).copied_header),
                    h(O::ListCopiedHasSelection, l, &[]),
                    h(O::ListDrawCount, l, &[]) as u32
                ));
            }
        }
        "text" => {
            let e = control(arg(2), arg(3));
            if e == 0 || h(O::IsEdit, e, &[]) == 0 {
                out.push("  text: no edit box".into());
            } else {
                hs(O::EditSetText, e, &word(arg(4)));
            }
        }
        "answer" => {
            let top = gc::server_direct::current_form();
            let b = if top == 0 { 0 } else { h(O::UiFormControlById, top, &[number(arg(2)) as i64]) as usize };
            if b == 0 || h(O::IsButton, b, &[]) == 0 {
                out.push("  answer: no button".into());
            } else {
                h(O::ButtonUp, b, &[]);
            }
        }
        "form" => form_digest(form(arg(2)), out),
        "top" => form_digest(gc::server_direct::current_form(), out),
        "state" => {
            let mut stack = "  stack".to_string();
            for i in 0..h(O::UiFormCount, 0, &[]) {
                let f = h(O::UiFormStacked, 0, &[i]) as usize;
                stack += &if f == 0 {
                    " null".to_string()
                } else {
                    format!(" {}", super::sim_ops::h(super::sim_ops::EeSimDriverSim::FormId, f, &[]) as u32)
                };
            }
            out.push(stack);
            // a message box left on top (none in a passing run's states): its text names why (an error box of
            // the builder's file writes, a question not yet closed)
            let top = gc::server_direct::current_form();
            if top != 0 && class_of(h(O::UiFormShellOf, top, &[]) as usize, O::UiFormTypeName, top) == "EEUIFError" {
                out.push("  a message box on top:".into());
                form_digest(top, out);
            }
            let editor = x::editor();
            out.push(civ_digest(
                "editor",
                if editor != 0 { h(O::EditorCivilization, editor, &[]) as usize } else { 0 },
            ));
            let player = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize;
            out.push(civ_digest(
                "player",
                if player != 0 { ee_sim::units::player_objects::civilization_of(player as u64) as usize } else { 0 },
            ));
            if player != 0 {
                // SAFETY: the current player's saved numbers
                let saved = unsafe { *gc::records::pl_saved(player) };
                out.push(format!(
                    "  chosen={} locked={} file={}",
                    saved.mCivilizationChosen as i64,
                    saved.mCivilizationLocked as i64,
                    quoted(&ht(O::PlayerCivilizationFile, player, 0))
                ));
            }
            out.push(edit_digest());
            out.push(format!("  last={}", rust_text(x::ee_screens_cb_last_file)));
        }
        "file" => {
            let spec = user_spec(arg(2));
            let mut line = format!("  file {}", arg(2));
            let mut size: u32 = 0;
            if crate::gamecpp::db_text::file_open_read(spec) != 0
                || crate::gamecpp::db_text::file_length(spec, &mut size) != 0
            {
                line += " missing";
            } else {
                let mut bytes = vec![0u8; size as usize + 1];
                let mut read: u32 = 0;
                crate::gamecpp::db_text::file_read(spec, bytes.as_mut_ptr(), size, &mut read);
                line += &format!(" {read} {}", hexed(&bytes[..read as usize]));
            }
            crate::gamecpp::gameops_direct::file_close(spec, &[], &[]);
            gc::h(gc::O::FxFileSpecDelete, spec, &[]);
            out.push(line);
        }
        "rm" => {
            let spec = user_spec(arg(2));
            gc::h(gc::O::UsgDelete, spec, &[]);
            gc::h(gc::O::FxFileSpecDelete, spec, &[]);
        }
        "put" => {
            let spec = user_spec(arg(2));
            let bytes = unhex(arg(3));
            gc::h(gc::O::UsgDelete, spec, &[]);
            gc::h(gc::O::UsgCreate, spec, &[]);
            let mut written: u32 = 0;
            if h(O::SpecOpenWrite, spec, &[]) == 0 {
                h(O::SpecWrite, spec, &[bytes.as_ptr() as i64, bytes.len() as i64, &mut written as *mut u32 as i64]);
            }
            crate::gamecpp::gameops_direct::file_close(spec, &[], &[]);
            gc::h(gc::O::FxFileSpecDelete, spec, &[]);
        }
        "save" => {
            let result = x::hsa(O::CivSave, 0, &[(number(arg(3)) != 0) as i64], &word(arg(2)));
            out.push(format!("  save -> {}", result as i32));
        }
        "load" => {
            let mut name_obj = ee_base::ustring::EeUWideStringObj::new();
            let name = &mut name_obj as *mut ee_base::ustring::EeUWideStringObj as usize;
            // `EELoadCivilization(UString(name), EEGetCivilizationDirectory(true), name, list)`
            let mut list = Vec::new();
            let result = load_user_civilization(word(arg(2)).as_bytes(), name, &mut list);
            let list: Vec<u32> = list.iter().map(|&u| u as u32).collect();
            out.push(format!("  load -> {} {} {}", result, quoted(&ht(O::WideText, name, 0)), upgrades(&list)));
            // SAFETY: freeing our local UWideString
            unsafe { name_obj.free() };
        }
        "apply" => {
            let player = crate::gamecpp::records::g_player(number(arg(2)) as usize);
            // `EEApplyCivilizationFile(name, player)`
            let result = apply_civilization_file(word(arg(3)).as_bytes(), player);
            out.push(format!("  apply -> {result}"));
            out.push(civ_digest("applied", ee_sim::units::player_objects::civilization_of(player as u64) as usize));
        }
        "flag" => {
            // cb flag freecam|custom|scenario 0|1: the game's flags the builder reads
            let on = number(arg(3)) != 0;
            match arg(2) {
                "freecam" => crate::gamecpp::globals::set!(gFreeCamera, on),
                kind => super::sed_digest::with_game_options(|o| {
                    if kind == "custom" {
                        o.mAllowCustomCivs = on;
                    } else {
                        o.mIsScenarioGame = on;
                    }
                }),
            }
        }
        "close" => {
            h(O::UiPop, 0, &[]);
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn texts() {
        assert_eq!(hexed(&[0, 0xab, 0x10]), "00ab10");
        assert_eq!(unhex("00ab1"), vec![0, 0xab]);
        assert_eq!(unhex("zz7f"), vec![0, 0x7f]);
        assert_eq!(upgrades(&[3, 4]), "[3,4]");
        assert_eq!(upgrades(&[]), "[]");
        assert_eq!(word("-"), "");
        assert_eq!(word("a_b"), "a b");
    }
}
