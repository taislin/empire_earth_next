//! TEST ONLY: the scripted scenario editor's digests (was EESimEditor.cpp's): the save's chunks and a saved file's,
//! the world's, the scenario lists' state and texts, the area screen, the trigger screens' controls, the form's
//! controls, the players, the terrain tab, the tech lists, the form's own state, the trigger-only save's report, the
//! open trigger and object. Each reads the C++ objects through the editor host ([`super::sed_host`]); the lines and
//! their formats are the C++'s.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use crate::gamecpp as gc;
use std::ffi::c_void;

use ee_sim::scenario::lists::{
    EE_SCENARIO_LIST_AREAS as L_AREAS, EE_SCENARIO_LIST_CONDITIONS as L_CONDITIONS,
    EE_SCENARIO_LIST_EFFECTS as L_EFFECTS, EE_SCENARIO_LIST_OBJECTS as L_OBJECTS,
    EE_SCENARIO_LIST_PENDING as L_PENDING, EE_SCENARIO_LIST_TRIGGERS as L_TRIGGERS,
};

use ee_render::gx::cformat::format_g;
use ee_sim::scenario::fields::{
    EeScenarioConditionFields, EeScenarioEffectFields, EeScenarioTConditionWrapper, EeScenarioTEffectWrapper,
};
use ee_sim::scenario::trigger_members::{
    ee_scenario_trigger_member, EE_SCENARIO_TRM_SET, EE_SCENARIO_TRM_SET_OPERATOR,
};

use super::digest::{hex, Hash};
use super::sed_host::{self as x, h, ht, num, EeSimDriverSed as O};

/// `EESMTrigger::SetCondition(index, not, condition)` (list 0) / `SetEffect(index, delay, effect)` (list 1).
fn trigger_set(trigger: usize, list: i64, a: [i64; 3]) {
    let second = if list == 0 { (a[1] != 0) as i64 } else { a[1] as i32 as u32 as i64 };
    ee_scenario_trigger_member(
        trigger as *mut _,
        EE_SCENARIO_TRM_SET,
        list,
        a[0] as u32 as i64,
        second,
        a[2] as u32 as i64,
    );
}

/// `EESMTrigger::SetConditionOperator(index, operator)` (list 0) / `SetEffectOperator(index, type)` (list 1).
fn trigger_set_operator(trigger: usize, list: i64, a: [i64; 2]) {
    ee_scenario_trigger_member(
        trigger as *mut _,
        EE_SCENARIO_TRM_SET_OPERATOR,
        list,
        a[0] as u32 as i64,
        a[1] as i32 as i64,
        0,
    );
}

/// The save's chunks that differ by run though the editor writes none of them: the checksum (1, over the players),
/// the players (5: per player a few words the computer players' AI thread and timers write), the multiplayer helper
/// (8: the server's times) and the environment manager (12: one byte of its state).
pub fn chunk_by_run(tag: i64) -> bool {
    matches!(tag, 1 | 5 | 8 | 12)
}

/// A chunk's line after "chunk ": its tag, its result, its length and hash (or "differs by run").
pub fn chunk_text(tag: i64, result: i64, data: &[u8]) -> String {
    if chunk_by_run(tag) {
        return format!("{tag} result={result} (differs by run)");
    }
    let mut hash = Hash::default();
    hash.bytes(data);
    format!("{tag} result={result} bytes={} {}", data.len(), hex(hash.value))
}

/// `%g` of a float (the C++ passed every float to printf as a double).
pub fn g(v: f32) -> String {
    format_g(v as f64)
}

/// `std::to_string(float)`: `%f`.
pub fn f6(v: f32) -> String {
    format!("{:.6}", v as f64)
}

/// A rectangle's four sides as "%g,%g,%g,%g" (left, top, right, bottom).
pub fn rect_text(r: [f32; 4]) -> String {
    format!("{},{},{},{}", g(r[0]), g(r[1]), g(r[2]), g(r[3]))
}

const EDITOR_YELLOW: [f32; 3] = [254.0 / 255.0, 247.0 / 255.0, 32.0 / 255.0];

/// `Colour`: "%g,%g,%g".
pub fn colour(c: [f32; 3]) -> String {
    format!("{},{},{}", g(c[0]), g(c[1]), g(c[2]))
}

/// A line count's selection: the index, or "none".
fn selection_text(s: Option<u32>) -> String {
    s.map_or_else(|| "none".to_string(), |v| v.to_string())
}

// ------------------------------------------------------------------------------------------------ the save

/// The save's chunk objects (BuildSaveGameChunks: gamecpp persist_save.rs), each deleted after its line.
fn chunk_list() -> Vec<usize> {
    crate::gamecpp::persist_save::build_chunks()
}

/// The save's body: the game's save chunks (each written as WriteSaveGameChunks writes it) -> one line per chunk:
/// its tag, length and hash. The header (the date, the time) is not written.
pub fn save_digest(out: &mut Vec<String>) {
    for persistent in chunk_list() {
        let mut chunk = gc::persist_save::Chunk::new();
        let mut file = gc::persistent::MemFile::new(0x400, 1000);
        let result = chunk.write_persistent(persistent, file.0);
        out.push(format!("  chunk {}", chunk_text(gc::persistent::tag_of(persistent) as i64, result, file.contents())));
        gc::persistent::delete_handle(persistent);
    }
}

/// A saved file's chunks: the file read whole, its header loaded, then each chunk as written (tags in the order of
/// the save's list).
pub fn file_digest(name: &str, out: &mut Vec<String>) {
    let spec = x::scenario_spec(name);
    if crate::gamecpp::db_text::file_open_read(spec) != 0 {
        out.push("  missing".into());
        gc::h(gc::O::FxFileSpecDelete, spec, &[]);
        return;
    }
    let mut file = gc::persistent::MemFile::new(1000, 1);
    let memory = file.0;
    let header = gc::persist_parts::Header::new();
    let result = file.load(spec);
    crate::gamecpp::gameops_direct::file_close(spec, &[], &[]);
    let done = |out: &mut Vec<String>, line: &str| {
        out.push(line.into());
        gc::h(gc::O::FxFileSpecDelete, spec, &[]);
    };
    if result != 0
        || gc::persist_parts::ee_gamecpp_hdr_load(
            header.0 as *mut c_void,
            core::ptr::with_exposed_provenance_mut::<c_void>(memory as usize),
        ) != 0
    {
        done(out, "  unreadable");
        return;
    }
    let length = file.contents().len() as u32;
    for persistent in chunk_list() {
        let start = x::mem_position(memory);
        let mut chunk = gc::persist_save::Chunk::new();
        let read = if (start as u32) < length { chunk.load_from_file(memory) } else { 9 };
        let end = x::mem_position(memory);
        let data = file.contents().get(start as usize..end as usize).unwrap_or_default();
        out.push(format!("  chunk {}", chunk_text(gc::persistent::tag_of(persistent) as i64, read, data)));
        gc::persistent::delete_handle(persistent as usize);
    }
    let end = x::mem_position(memory);
    done(out, &format!("  rest {}", length.wrapping_sub(end as u32)));
}

/// Preserve the position of a deleted unit in the script's selection line.
pub fn selection_line() -> String {
    let mut line = String::from("  selection");
    for unit in x::selected_units() {
        line.push_str(&format!(" {}", gc::unit_id(unit) as u32));
    }
    line
}

/// The world as the editor left it: the map's tiles and mesh, every player's units, the editor's selection and paint
/// area, the save's body. Under the world's write lock (a step).
pub fn digest(label: &str, out: &mut Vec<String>) {
    out.push(format!("digest {label}"));
    if !super::digest::world_digest(h(O::WorldMap, 0, &[]) as usize, out) {
        return;
    }
    out.push(selection_line());
    out.push(format!("  paint area {}", rect_text(x::editor_snapshot().brush.rect)));
    save_digest(out);
}

// ------------------------------------------------------------------------------------------------ the scenario lists

/// The scenario manager's list in `kind` (triggers, conditions, effects, pending effects, objects, areas): its
/// elements as packed [`ee_sim::ids::ScenarioElementId`] handles.
pub fn sm_list(list: u32) -> Vec<usize> {
    ee_sim::scenario::entry::manager_list(x::sm() as *mut c_void, list)
        .into_iter()
        .map(|id| id.to_raw() as usize)
        .collect()
}

fn with_effect_fields<R>(e: usize, f: impl FnOnce(&mut EeScenarioEffectFields) -> R) -> R {
    let id = ee_sim::ids::ScenarioElementId::from_raw(e as u64).expect("live effect id");
    ee_sim::scenario::store::with_effect_mut(id, |ef| f(&mut ef.mFields)).expect("live effect")
}

fn with_condition_fields<R>(c: usize, f: impl FnOnce(&mut EeScenarioConditionFields) -> R) -> R {
    let id = ee_sim::ids::ScenarioElementId::from_raw(c as u64).expect("live condition id");
    ee_sim::scenario::store::with_condition_mut(id, |cond| f(&mut cond.mFields)).expect("live condition")
}

fn with_object_fields<R>(o: usize, f: impl FnOnce(&mut ee_sim::scenario::fields::EeScenarioObjectFields) -> R) -> R {
    let id = ee_sim::ids::ScenarioElementId::from_raw(o as u64).expect("live object id");
    ee_sim::scenario::store::with_object_mut(id, |obj| f(&mut obj.mFields)).expect("live object")
}

fn with_trigger_fields<R>(t: usize, f: impl FnOnce(&mut ee_sim::scenario::fields::EeScenarioTriggerFields) -> R) -> R {
    let id = ee_sim::ids::ScenarioElementId::from_raw(t as u64).expect("live trigger id");
    ee_sim::scenario::store::with_trigger_mut(id, |tr| f(&mut tr.mFields)).expect("live trigger")
}

fn with_manager_fields<R>(m: usize, f: impl FnOnce(&mut ee_sim::scenario::manager::EeScenarioManagerFields) -> R) -> R {
    let mid = ee_sim::ids::ScenarioManagerId::from_raw(m as u64).expect("live manager id");
    ee_sim::scenario::store::with_manager_mut(mid, |mgr| f(&mut mgr.fields)).expect("live manager")
}

/// A trigger's condition entry (`EESMTConditionWrapper`, from `ScenarioStore`).
fn condition_entry(c: usize) -> EeScenarioTConditionWrapper {
    let id = ee_sim::ids::ScenarioCondEntryId::from_raw(c as u64).expect("live condition entry id");
    ee_sim::scenario::store::cond_entry(id).expect("live condition entry")
}

/// A trigger's effect entry (`EESMTEffectWrapper`, from `ScenarioStore`).
fn effect_entry(e: usize) -> EeScenarioTEffectWrapper {
    let id = ee_sim::ids::ScenarioEffEntryId::from_raw(e as u64).expect("live effect entry id");
    ee_sim::scenario::store::eff_entry(id).expect("live effect entry")
}

/// `gWorld.mGameOptions`.
pub fn with_game_options<R>(f: impl FnOnce(&mut crate::app::game_options::EeAppOptionsFields) -> R) -> R {
    // SAFETY: the world's options under the world's write lock (a step)
    f(gc::records::world_options_mut(gc::records::g_world()))
}

fn effect_objects(e: usize) -> Vec<u32> {
    (0..h(O::EffectObjectCount, e, &[])).map(|k| h(O::EffectObjectAt, e, &[k]) as u32).collect()
}

/// The trigger tab's lists, every element's name, id and index references, the trigger entries, the timed effects
/// and the name lists the screens show.
pub fn scenario_list_state(out: &mut Vec<String>) {
    let m = x::sm();
    for (i, &t) in sm_list(L_TRIGGERS).iter().enumerate() {
        let mut s =
            format!("  trigger {i} {} id {} c", ht(O::TriggerName, t, 0), num(with_trigger_fields(t, |f| f.mID)));
        for k in 0..h(O::TriggerConditionCount, t, &[]) {
            s += &format!(" {}", num(condition_entry(h(O::TriggerConditionAt, t, &[k]) as usize).mValue));
        }
        s += " e";
        for k in 0..h(O::TriggerEffectCount, t, &[]) {
            s += &format!(" {}", num(effect_entry(h(O::TriggerEffectAt, t, &[k]) as usize).mEffectIndex));
        }
        out.push(s);
    }
    // (each name read before its element's fields are borrowed: the store takes no nested access)
    for (i, &c) in sm_list(L_CONDITIONS).iter().enumerate() {
        let name = ht(O::ConditionName, c, 0);
        with_condition_fields(c, |f| {
            out.push(format!(
                "  condition {i} {} id {} type {} object {} trigger {}",
                name,
                num(f.mID),
                num(f.mType),
                num(f.mObjectIndex),
                num(f.mTrigger)
            ));
        });
    }
    let effects = sm_list(L_EFFECTS);
    let mut all = effects.clone();
    all.extend(sm_list(L_PENDING));
    for (i, &e) in all.iter().enumerate() {
        let name = ht(O::EffectName, e, 0);
        let mut s = with_effect_fields(e, |f| {
            format!(
                "{}{i} {} id {} areas {} {} {} {} objects {} {} {} {} {} trigger {} list",
                if i < effects.len() { "  effect " } else { "  pending " },
                name,
                num(f.mID),
                num(f.mTaskArea),
                num(f.mTargetArea),
                num(f.mPlaceArea),
                num(f.mLocationArea),
                num(f.mObject),
                num(f.mLocationObject),
                num(f.mTaskObject),
                num(f.mPlaceObject),
                num(f.mTargetObject),
                num(f.mTrigger)
            )
        });
        for o in effect_objects(e) {
            s += &format!(" {}", num(o));
        }
        out.push(s);
    }
    for (i, &o) in sm_list(L_OBJECTS).iter().enumerate() {
        let name = ht(O::ObjectName, o, 0);
        with_object_fields(o, |f| {
            out.push(format!(
                "  object {i} {} id {} area {} parent {} near {}",
                name,
                num(f.mL64),
                num(f.mArea),
                num(f.mParent),
                num(f.mNearObject)
            ));
        });
    }
    for (i, &a) in sm_list(L_AREAS).iter().enumerate() {
        let id = ee_sim::ids::ScenarioElementId::from_raw(a as u64)
            .and_then(|aid| ee_sim::scenario::store::with_area(aid, |ar| ar.mFields.mID))
            .expect("live area");
        out.push(format!("  area {i} {} id {}", ht(O::AreaName, a, 0), num(id)));
    }
    let mut s = "  timed".to_string();
    for i in 0..h(O::SmTimedCount, m, &[]) {
        s += &format!(" {}@{}", num(h(O::SmTimedEffect, m, &[i]) as u32), num(h(O::SmTimedTime, m, &[i]) as u32));
    }
    out.push(s);
    with_manager_fields(m, |mf| {
        out.push(format!(
            "  next {} {} {} {} {}",
            num(mf.mNextTriggerID),
            num(mf.mNextConditionID),
            num(mf.mNextEffectID),
            num(mf.mNextObjectID),
            num(mf.mNextAreaID)
        ));
    });
    const LABELS: [&str; 9] = [
        "triggers",
        "conditions",
        "user conditions",
        "effects",
        "user effects",
        "objects",
        "user objects",
        "areas",
        "user areas",
    ];
    for debug in 0..2 {
        let old = with_manager_fields(m, |mf| {
            let old = mf.mShowDebugIDs;
            mf.mShowDebugIDs = debug != 0;
            old
        });
        // EE_SCENARIO_NAMES_TRIGGERS .. EE_SCENARIO_NAMES_USER_AREAS
        let names: Vec<Vec<String>> = (0..9).map(x::sm_names).collect();
        with_manager_fields(m, |mf| mf.mShowDebugIDs = old);
        for (k, list) in names.iter().enumerate() {
            let mut s = format!("  {}", LABELS[k]);
            for n in list {
                s += &format!(" |{n}");
            }
            out.push(s);
        }
    }
    let mut s = "  find".to_string();
    for id in 0..8i64 {
        let c = h(O::SmFindCondition, m, &[id]) as usize;
        let e = h(O::SmFindEffect, m, &[id]) as usize;
        let o = h(O::SmFindObject, m, &[id]) as usize;
        let name = |p: usize, op: O| if p != 0 { ht(op, p, 0) } else { "-".to_string() };
        s += &format!(
            " {id}:{}/{}/{}/{}",
            name(c, O::ConditionName),
            name(e, O::EffectName),
            name(o, O::ObjectName),
            if o != 0 { h(O::SmObjectIndex, m, &[o as i64]) as i32 } else { -2 }
        );
    }
    out.push(s);
}

/// Every effect's and condition's name and texts, every player's name.
pub fn text_elements(out: &mut Vec<String>) {
    for e in sm_list(L_EFFECTS) {
        out.push(format!(
            "  effect {} {} |{}|{}|{}|",
            num(with_effect_fields(e, |f| f.mID)),
            ht(O::EffectName, e, 0),
            ht(O::EffectDescription, e, 0),
            ht(O::EffectMessage, e, 0),
            ht(O::EffectNewName, e, 0)
        ));
    }
    for c in sm_list(L_CONDITIONS) {
        out.push(format!(
            "  condition {} {} |{}|",
            num(with_condition_fields(c, |f| f.mID)),
            ht(O::ConditionName, c, 0),
            ht(O::ConditionChatText, c, 0)
        ));
    }
    let mut s = "  players".to_string();
    for p in 0..gc::map::num_players() {
        let player = crate::tech_tree::objects::world_player(p);
        s += &format!(" |{}", if player != 0 { ht(O::PlayerName, player, 0) } else { "-".into() });
    }
    out.push(s);
}

/// The import files of `sm import` (each ends with a new line: a last line without one leaves the original's text
/// list a line short and ImportText reads past it); 4 is made by [`text_file_content`].
pub const TEXT_FILES: [&[u8]; 4] = [
    // 0: valid (version 1): the four media strings, the texts of three effects and a condition, two player names
    b"{1_After Math}\nAftermath text\nline two\n\n{0_Hints}\nHints \xc3\xbc\n\n{3_Instructions}\nDo this.\n\n\n\n\
{2_History}\nLong ago\n\n{5_Effect:<Effect0_Copy>}\nNew briefing\n{2_Effect:<Effect1>}\nNew dialogue\n\n\
{9_Condition:<Condition3_Copy>}\nnew chat\n\n{1_Player Name:Alice}\n{2_Player Name:Bob \xc3\xbc}\n",
    // 1: errors of every kind (validated: listed; not validated: applied up to the first)
    b"preamble before any entry\n{3_Effect:Renamed}\nRenamed class\n\n{0_Hints}\nHints two\n{3_Player Name:Carol}\n\
{0_Player Name:Zero}\n{99_Player Name:Nobody}\n{6_Condition:<Condition5>}\nchat 6\n{4_Effect:<Effect3>}\nchat 4\n\
{7_Bogus}\nbogus\n{99_Effect:x}\ny\n{0_Effect:Do Nothing}\nz\n{99_Condition:x}\ny\n{5_Condition:<Condition4>}\n\
t\n{6_Condition:Wrong}\nt\n{\xc3\xbc3_Effect:x}\nt\nx{y\na{b}c\n{a}{b}\n{}\n{2_History}\nhistory two\n",
    // 2: version 0 entries ("<id>_<name>"; a condition entry reads as an effect's)
    b"{5_<Effect0_Copy>}\nkind zero\n\n{2_Effect:<Effect1>}\nkind zero two\n{9_Condition:<Condition3_Copy>}\nxx\n",
    // 3: empty
    b"",
];

/// Import file `index`'s bytes (4: long lines: fgets reads 511 bytes at a time, so an entry can start inside a
/// line).
pub fn text_file_content(index: u64) -> Vec<u8> {
    if let Some(f) = TEXT_FILES.get(index as usize) {
        return f.to_vec();
    }
    let (a, b, c) = ("a".repeat(600), "b".repeat(511), "c".repeat(509));
    format!("{{2_History}}\n{a}\n{b}{{3_Effect:<Effect2>}}\nafter\n{c}\u{fc}\u{fc}\n{{0_Hints}}\n{b}\n\n").into_bytes()
}

/// `sm text | sm export | sm import FILE KIND VALIDATE`
pub fn scenario_text_step(w: &[String], out: &mut Vec<String>) {
    let m = x::sm();
    let op = w[1].as_str();
    if op == "text" {
        // sm text: types and texts on the effects and conditions the script left
        const MEDIA: u32 = 4; // kSMEffectMedia
        const OBJECT: u32 = 1; // kSMEffectObject
        const CHANGE_TEXT: u32 = 1; // kSMMediaActionChangeText
        let effects: [(u32, u32, &str); 4] = [
            (MEDIA, CHANGE_TEXT, "Briefing \u{fc}\nsecond line"),
            (MEDIA, 2, "Hello \u{65e5}\u{672c}"), // kSMMediaActionSendDialogue
            (OBJECT, 10, "Class X"),              // kSMObjectActionClassName
            (MEDIA, 3, "chat msg"),               // kSMMediaActionSendChatMessage
        ];
        let list = sm_list(L_EFFECTS);
        for i in 1..list.len().min(5) {
            let e = list[i];
            let (kind, action, text) = effects[i - 1];
            with_effect_fields(e, |f| {
                f.mType = kind;
                if f.mType == MEDIA {
                    f.mMediaAction = action;
                } else {
                    f.mObjectAction = action;
                }
            });
            x::hs(O::EffectSetDescription, e, "desc only");
            x::hs(O::EffectSetMessage, e, "message only");
            x::hs(O::EffectSetNewName, e, "new name only");
            if kind == OBJECT {
                x::hs(O::EffectSetNewName, e, text);
            } else if action == CHANGE_TEXT {
                x::hs(O::EffectSetDescription, e, text);
            } else {
                x::hs(O::EffectSetMessage, e, text);
            }
        }
        let chats = ["gg", "multi\nline", "not exported", ""];
        let list = sm_list(L_CONDITIONS);
        for i in 1..list.len().min(5) {
            let c = list[i];
            with_condition_fields(c, |f| f.mType = if i == 3 { 2 } else { 7 }); // kSMConditionChatMessageContains
            x::hs(O::ConditionSetChatText, c, chats[i - 1]);
        }
        text_elements(out);
        return;
    }
    if op == "export" {
        // sm export: ExportText's result and the file's lines
        let spec = x::text_spec(9);
        let result = if x::hs(O::SpecFOpen, spec, "w") == 0 { h(O::SmExportText, m, &[spec as i64]) } else { -1 };
        crate::gamecpp::gameops_direct::file_close(spec, &[], &[]);
        out.push(format!("  export {result}"));
        if x::hs(O::SpecFOpen, spec, "r") == 0 {
            append_export_lines(out, &x::spec_text(spec));
            crate::gamecpp::gameops_direct::file_close(spec, &[], &[]);
        }
        gc::h(gc::O::FxFileSpecDelete, spec, &[]);
        return;
    }
    // sm import FILE KIND VALIDATE: ImportTriggerText over file FILE; its result, the errors, the texts
    let index = super::options::c_atol(&w[2]) as u32;
    let spec = x::text_spec(index as i64);
    if x::hs(O::SpecFOpen, spec, "w") == 0 {
        x::spec_puts(spec, &text_file_content(index as u64));
        crate::gamecpp::gameops_direct::file_close(spec, &[], &[]);
    }
    h(O::SmClearImportErrors, m, &[]);
    let mut result = -1;
    if x::hs(O::SpecFOpen, spec, "r") == 0 {
        let kind = super::options::c_atol(&w[3]) as u32;
        let validate = super::options::c_atol(&w[4]) != 0;
        result = h(O::SmImportText, m, &[spec as i64, kind as i64, validate as i64]);
    }
    crate::gamecpp::gameops_direct::file_close(spec, &[], &[]);
    gc::h(gc::O::FxFileSpecDelete, spec, &[]);
    out.push(format!("  import {} {} {} result {result}", w[2], w[3], w[4]));
    for k in 0..h(O::SmImportErrorCount, m, &[]) {
        out.push(format!("  error {}", ht(O::SmImportError, m, k)));
    }
    text_elements(out);
}

/// `sm OP LIST [INDEX]`: LIST 0 triggers, 1 conditions, 2 effects, 3 objects, 4 areas; OP new, sort, up, down,
/// delete, dup; `sm fill`: every element's index references set from its place (each list's size modulo), two
/// trigger entries of each kind, a timed entry per effect and a pending copy of effect 1; `sm state`: the state.
pub fn scenario_list_step(w: &[String], out: &mut Vec<String>) {
    let m = x::sm();
    let op = w.get(1).map_or("", |s| s.as_str());
    let k = if w.len() > 2 { super::options::c_atol(&w[2]) } else { 0 };
    let i = if w.len() > 3 { super::options::c_atol(&w[3]) as u32 } else { 0 };
    if op == "state" {
        scenario_list_state(out);
        return;
    }
    if op == "text" || op == "export" || op == "import" {
        scenario_text_step(w, out);
        return;
    }
    if op == "fill" {
        let triggers = sm_list(L_TRIGGERS);
        let conditions = sm_list(L_CONDITIONS);
        let effects = sm_list(L_EFFECTS);
        let objects = sm_list(L_OBJECTS);
        let (nt, nc, ne) = (triggers.len() as u32, conditions.len() as u32, effects.len() as u32);
        let (no, na) = (objects.len() as u32, sm_list(L_AREAS).len() as u32);
        for (j, &t) in triggers.iter().enumerate() {
            let j = j as u32;
            trigger_set(t, 0, [0, 0, ((j + 1) % nc) as i64]);
            trigger_set_operator(t, 0, [0, 1]);
            trigger_set(t, 0, [1, 1, ((j + 2) % nc) as i64]);
            trigger_set(t, 1, [0, 0, ((j + 1) % ne) as i64]);
            trigger_set_operator(t, 1, [0, 1]);
            trigger_set(t, 1, [1, 5, ((j + 2) % ne) as i64]);
        }
        for (j, &c) in conditions.iter().enumerate() {
            let j = j as u32;
            with_condition_fields(c, |f| {
                if f.mType != 1 {
                    // kSMConditionObject
                    f.mObjectIndex = (j + 1) % no;
                }
                f.mTrigger = if nt != 0 { (j + 1) % nt } else { 0 };
            });
        }
        for (j, &e) in effects.iter().enumerate() {
            let j = j as u32;
            with_effect_fields(e, |f| {
                f.mTaskArea = j % na;
                f.mTargetArea = (j + 1) % na;
                f.mPlaceArea = (j + 2) % na;
                f.mLocationArea = (j + 3) % na;
                f.mObject = j % no;
                f.mLocationObject = (j + 1) % no;
                f.mTaskObject = (j + 2) % no;
                f.mPlaceObject = (j + 3) % no;
                f.mTargetObject = (j + 4) % no;
                f.mTrigger = if nt != 0 { (j + 1) % nt } else { 0 };
            });
            h(O::EffectClearObjects, e, &[]);
            let mut o = 0;
            while o < no {
                h(O::EffectPushObject, e, &[((o + j) % no) as i64]);
                o += 2;
            }
            h(O::SmAddTimedEffect, m, &[j as i64, (1000 * (ne - j)) as i64]);
        }
        for (j, &o) in objects.iter().enumerate() {
            let j = j as u32;
            with_object_fields(o, |f| {
                f.mArea = (j + 2) % na;
                f.mParent = (j + 1) % no;
                f.mNearObject = (j + 2) % no;
            });
        }
        if ne > 1 {
            h(O::SmAddPendingCopy, m, &[effects[1] as i64]);
        }
        return;
    }
    out.push(format!("  {op} {k} {i}"));
    match op {
        "new" => {
            h(O::SmNewEntry, m, &[k as i64]);
        }
        "sort" => {
            h(O::SmSortList, m, &[k as i64]);
        }
        "up" | "down" => {
            h(O::SmMoveEntry, m, &[k as i64, i as i64, (op == "up") as i64]);
        }
        "delete" => out
            .push(format!("  deleted {}", if h(O::SmDeleteEntry, m, &[k as i64, i as i64]) != 0 { "1" } else { "0" })),
        "dup" => {
            h(O::SmDuplicateEntry, m, &[k as i64, i as i64]);
        }
        _ => {}
    }
}

// ------------------------------------------------------------------------------------------------ the screens

/// The area screen: its state and centre, the brush group's highlight and paint area, every scenario area's name,
/// text, select mode, rectangle and anchor.
pub fn area_digest(out: &mut Vec<String>) {
    let model = x::editor_snapshot();
    let area = model.trigger_area;
    let (flags, r, p) = (area.flags(), area.rectangle, area.point);
    let brush = model.brush;
    let c = area.center().map_or_else(|| "none".into(), |[x, y]| format!("{},{}", f6(x), f6(y)));
    out.push(format!(
        "  areascreen flags={flags} rect={} point={},{} center={c} highlight={} paint={}",
        rect_text(r),
        g(p[0]),
        g(p[1]),
        u8::from(brush.shown),
        rect_text(brush.rect)
    ));
    for (i, &a) in sm_list(L_AREAS).iter().enumerate() {
        let area_rect = ee_sim::ids::ScenarioElementId::from_raw(a as u64)
            .and_then(|id| {
                ee_sim::scenario::store::with_area(id, |ar| {
                    let r = ar.mFields.mRect;
                    [r.mLeft, r.mTop, r.mRight, r.mBottom]
                })
            })
            .unwrap_or([0.0; 4]);
        out.push(format!(
            "  area {i} mode={} rect={} {} anchor={} {},{} '{}' '{}'",
            h(O::AreaSelectMode, a, &[]) as u32,
            h(O::AreaHasRectangle, a, &[]),
            rect_text(area_rect),
            h(O::AreaHasAnchor, a, &[]),
            h(O::AreaAnchorX, a, &[]) as i32,
            h(O::AreaAnchorY, a, &[]) as i32,
            ht(O::AreaName, a, 0),
            ht(O::AreaText, a, 0)
        ));
    }
}

/// A script step must describe a single state, including any transfers between effect lists.
pub fn controls_digest(condition: bool, out: &mut Vec<String>) {
    trigger_controls(&x::editor_snapshot(), condition, out);
}

fn trigger_controls(model: &crate::screens::editor_form::EditorModel, condition: bool, out: &mut Vec<String>) {
    let draft = &model.trigger_draft;
    if condition {
        out.push("  condition controls".into());
        let ty = model.trigger_types.condition;
        for (i, caption) in draft.condition_captions.items.iter().enumerate() {
            let text = caption.text(draft.hour.value(), editor_string);
            out.push(format!("  label{i} mode={} '{text}'", u8::from(caption.visible)));
        }
        out.push("  label4 mode=0 ''".into());
        let mode = u8::from(ty == 6 && draft.condition_checks[2]);
        out.push(format!("  slider0 mode={mode} value={}", draft.hour.value()));
        for (i, checked) in draft.condition_checks.iter().enumerate() {
            let mode = u8::from(ty == 6 || (ty == 4 && i < 2));
            out.push(format!("  check{i} mode={mode} checked={}", u8::from(*checked)));
        }
        let mode = u8::from(ty == 2);
        for i in 0..2 {
            out.push(format!("  radio{i} mode={mode}"));
        }
        for (i, choice) in draft.choices.iter().enumerate() {
            out.push(format!("  combo{i} mode={} lines={}", u8::from(choice.visible), choice.lines.len()));
        }
        let target = &draft.condition_trigger;
        let mode = u8::from(model.trigger_types.condition == 4);
        out.push(format!(
            "  scenario0 mode={mode} kind=0 lines={} selection={}",
            target.names.len(),
            selection_text(target.selected.map(|i| i as u32))
        ));
        // Three reserved rows were never populated.
        for i in 1..4 {
            out.push(format!("  scenario{i} mode=0 kind=0 lines=0 selection=none"));
        }
    } else {
        out.push("  effect controls".into());
        for (i, caption) in draft.effect_captions.iter().enumerate() {
            let first = String::from_utf8_lossy(&caption.text);
            out.push(format!("  label{i} mode={} '{first}'", u8::from(caption.visible)));
        }
        for (i, slider) in draft.effect_sliders.iter().enumerate() {
            out.push(format!("  slider{i} mode={} value={}", u8::from(slider.visible), slider.track.value));
        }
        for (i, field) in draft.effect_checks.iter().enumerate() {
            out.push(format!(
                "  check{i} mode={} checked={}",
                u8::from(field.bounds.is_some()),
                u8::from(field.checked)
            ));
        }
        for (i, radio) in draft.effect_radios.iter().enumerate() {
            out.push(format!("  radio{i} mode={}", u8::from(radio.visible)));
        }
        for (i, choice) in draft.effect_choices[..4].iter().enumerate() {
            out.push(format!("  combo{i} mode={} lines={}", u8::from(choice.bounds.is_some()), choice.lines.len()));
        }
        let targets = &draft.effect_targets;
        for (i, field) in targets.choices.iter().enumerate() {
            out.push(format!(
                "  scenario{i} mode={} kind={} lines={} selection={}",
                u8::from(field.bounds.is_some()),
                targets.pages[i],
                field.lines.len(),
                selection_text(field.selected)
            ));
        }
        let group = &draft.military;
        for i in 0..2 {
            let lines = group.lines(i);
            let mut s = format!("  list{i} mode={} lines={}", u8::from(group.visible), lines.len());
            for (index, line) in lines.iter().enumerate() {
                s += &format!("{}'{line}'", if index == 0 { " " } else { ", " });
            }
            out.push(s);
        }
    }
}

/// `typeid(...).name()` without Microsoft's "class " prefix.
pub fn strip_class(name: String) -> String {
    name.strip_prefix("class ").map(str::to_string).unwrap_or(name)
}

pub(crate) fn brush_label(row: crate::screens::editor_brush::BrushRow) -> &'static str {
    ee_base::util::strings::resource_string(row.string() as u16).unwrap_or_default()
}

pub(crate) fn editor_string(id: u32) -> String {
    ee_base::util::strings::resource_string(id as u16).unwrap_or_default().to_owned()
}

/// The form query exposes logical controls in design coordinates, including the hidden slider.
pub(crate) fn elevation_control(
    index: u32,
    row: crate::screens::editor_elevation::ElevationRow,
    group: &str,
    state: crate::screens::editor_elevation::ElevationState,
    text: &str,
) -> String {
    use crate::screens::editor_elevation::{ElevationRow, ElevationTool};
    let [x, y, w, h] = row.bounds();
    let rect = rect_text([x, y, x + w - 1.0, y + h - 1.0]);
    let fg = colour(EDITOR_YELLOW);
    let label = |height: u32| format!(" fg={fg} tr=1 fh={height} '' lines=1 '{text}'");
    let (kind, style, details) = match row {
        ElevationRow::Radio(tool) => (
            "UIRadioButton",
            "0,0,0,0 b=0",
            format!(" k={}{} btn fg=none e1=EEScreenEvent", u8::from(tool == state.tool), label(14)),
        ),
        ElevationRow::Slider(tool) => {
            let (kind, event) = if tool == ElevationTool::Hills {
                ("EEUIFSEESElevation", "")
            } else {
                ("UISlider", " e0=UIESliderChange")
            };
            (kind, "0.4,0.2,0.2,0.2 b=2", format!(" v={} max={}{event}", state.position(tool), tool.maximum()))
        }
        _ => ("UITextLabel", "0.4,0,0,0 b=0", label(11)),
    };
    format!(
        "  c{index} {kind} id=0x{:x} ix={index} g={group} r={rect} m={} bg={style} h=0{details}",
        row.id(),
        u8::from(row.visible(state.tool))
    )
}

/// Serialize the iced panel in the form query's native control vocabulary.
pub(crate) fn brush_control(
    index: u32,
    row: crate::screens::editor_brush::BrushRow,
    groups: &str,
    selected: u32,
    text: &str,
) -> String {
    use crate::screens::editor_brush::BrushRow;
    let [x, y, w, h] = row.bounds();
    let rect = rect_text([x, y, x + w - 1.0, y + h - 1.0]);
    let fg = colour(EDITOR_YELLOW);
    let label = format!(" fg={fg} tr=1 fh={} '' lines=1 '{}'", g(BrushRow::FONT_HEIGHT), text);
    let (kind, details) = match row {
        BrushRow::Header => ("UITextLabel", label),
        BrushRow::Preset(size) => ("EEUIFSERBBrush", format!(" k={}{label} btn fg=none", u8::from(size == selected))),
    };
    format!(
        "  c{index} {kind} id=0x{:x} ix={index} g={groups} r={rect} m=1 bg={},0,0,0 b=0 h=0{details}",
        row.id(),
        g(BrushRow::OPACITY)
    )
}

fn terrain_control(
    index: u32,
    row: crate::screens::editor_terrain::TerrainRow,
    group: &str,
    mode: crate::screens::editor_terrain::TerrainPaintMode,
) -> String {
    use crate::screens::editor_terrain::TerrainRow;
    let [l, t, r, b] = row.bounds();
    let id = row.id();
    let visible = u8::from(row.visible(mode));
    let fg = colour(EDITOR_YELLOW);
    let label = format!(" fg={fg} tr=1 fh=11 '' lines=1 '{}'", row.text(editor_string));
    let (kind, style, details) = match row {
        TerrainRow::Radio(m) => {
            ("EEUIFSETRBPaintType", "0,0,0,0 b=0", format!(" k={}{label} btn fg=none", u8::from(m == mode)))
        }
        TerrainRow::TypeLabel | TerrainRow::ColourLabel => ("UITextLabel", "0.4,0,0,0 b=0", label),
        TerrainRow::Types | TerrainRow::Colours => (
            if row == TerrainRow::Types { "EESEUITerrainTypeLB" } else { "EESEUITerrainColorLB" },
            "0.4,0,0,0 b=2",
            " e3=EESEERust".into(),
        ),
        TerrainRow::Preview => ("UIBitmap", "0,0,0,0 b=0", String::new()),
    };
    format!("  c{index} {kind} id={id:#x} ix={index} g={group} r={l},{t},{r},{b} m={visible} bg={style} h=0{details}")
}

/// Preserve the script's original form vocabulary, including the elevation selection event.
fn map_control(
    index: u32,
    row: crate::screens::editor_map::MapRow,
    group: &str,
    m: &crate::screens::editor_form::EditorModel,
) -> String {
    use crate::screens::editor_map::MapKind;
    let (text, lines, selected) = row.value(&m.map, &mut editor_string);
    let [l, t, r, b] = row.bounds();
    let id = row.id;
    let visible = u8::from(row.visible(&m.map, m.map_mode));
    let help = row.help_id();
    let fg = colour(EDITOR_YELLOW);
    let label = format!(" fg={fg} tr=1 fh=11 '' lines=1 '{text}'");
    let (kind, style, details) = match row.kind {
        MapKind::Combo => {
            let file = id == 0x75;
            let mut list = format!(" tb=1{label} n={} sel={}", lines.len(), selection_text(selected.map(|v| v as u32)));
            for (k, line) in lines.iter().take(6).enumerate() {
                list += &format!("{}'{line}'", if k == 0 { " " } else { "|" });
            }
            if file {
                list += " e3=EESEERust";
            }
            (if file { "EEUIFileComboBox" } else { "UIComboBox" }, "0,0,0,0 b=0", list)
        }
        MapKind::Radio => {
            ("UIRBMap", "0,0,0,0 b=0", format!(" k={}{label} btn fg=none", u8::from(id == m.map_mode.radio_control())))
        }
        MapKind::Create => ("UIBMap", "1,0,0,0 b=2", format!(" fg=1,1,1 tr=1 fh=11 '{text}'")),
        MapKind::Label if id != 0x71 => ("UITextLabel", "0.4,0,0,0 b=0", label),
        MapKind::Label | MapKind::Edit => {
            let (kind, bg) = if row.kind == MapKind::Label {
                ("UITextLabel", "0.4,0,0,0 b=2")
            } else {
                ("UIEditBox", "1,0,0,0 b=2")
            };
            (kind, bg, format!(" fg=1,1,1 tr=1 fh=11 '' lines=1 '{text}'"))
        }
    };
    format!(
        "  c{index} {kind} id={id:#x} ix={index} g={group} r={l},{t},{r},{b} m={visible} bg={style} h={help}{details}"
    )
}

/// Preserve the external script format for the iced strip, including the original event class names.
fn toolbar_control(
    index: u32,
    row: crate::screens::editor_form::ToolbarRow,
    group: &str,
    state: &crate::screens::editor_form::EditorModel,
) -> String {
    use crate::screens::editor_form::*;
    let (kind, x, y, help, details) = match row {
        ToolbarRow::Tab(i) => {
            let tab = EDITOR_TABS[i];
            let checked = u8::from(state.current_tab == i);
            ("EEUIFSEMainButton", tab.order * 44, 735, tab.help, format!(" k={checked} label=none btn fg=none"))
        }
        ToolbarRow::CivBuilder => (
            "UIButton",
            CIV_LEFT,
            735,
            EE_SCREENS_SEFM_IDS_CIVILIZATION_BUILDER_TOOL,
            " fg=none e8=EEScreenEvent".into(),
        ),
        ToolbarRow::Button(i) => {
            let button = TOOLBAR_BUTTONS[i];
            let event = if matches!(button.id, TOOLBAR_QUICK_LOAD | TOOLBAR_QUICK_SAVE) {
                "EESEERust"
            } else {
                "EEScreenEvent"
            };
            ("UIButton", button.x, button.y, button.help, format!(" fg=none e8={event}"))
        }
        ToolbarRow::HideUi => {
            let checked = u8::from(!state.viewport.hide_requested);
            (
                "UICheckBox",
                849,
                718,
                ee_base::string_ids::IDS_HIDE_UI as u32,
                format!(" k={checked} label=none e1=EESEERust e2=EESEERust"),
            )
        }
    };
    let side = if row == ToolbarRow::HideUi { 19 } else { 31 };
    let (r, b) = (x + side, y + side);
    let visible = u8::from(row.visible(state));
    let id = row.id();
    format!("  c{index} {kind} id={id:#x} ix={index} g={group} r={x},{y},{r},{b} m={visible} bg=0,0,0,0 b=0 h={help}{details}")
}

/// The panel's 23 logical slots, including the bonus labels whose values depend on
/// when the load thread refreshes the technology tree.
fn unit_status_control(
    i: u32,
    slot: u32,
    group: &str,
    status: &crate::screens::editor_unit::status::UnitStatus,
) -> String {
    use crate::screens::editor_unit::status::{UnitStatus, ARMOR};
    let id = 0x41a + slot;
    let head = |kind: &str| format!("  c{i} {kind} id=0x{id:x} ix={i} g={group}");
    let shown = u8::from(status.shown);
    match slot {
        0 => format!("{} r=6,619,36,649 m={shown} bg=0,0,0,0 b=0 h=0", head("EEUICPortrait")),
        1 => format!(
            "{} r=40,619,239,633 m={shown} bg=0,0,0,0 b=0 h=0 fg=0,0,0 tr=1 fh=14 '' lines=1 '{}'",
            head("UITextLabel"),
            status.name
        ),
        2 | 3 => {
            let top = 656 + (slot - 2) * 37;
            let mode = u8::from(status.bars[(slot - 2) as usize].is_some());
            format!("{} r=6,{top},56,{} m={mode} bg=1,0,0,0 b=1 h=0 fg=none", head("EEUIFMGStatusBar"), top + 34)
        }
        4..=21 => {
            let row = (slot as usize - 4) / 2;
            let [x, y, width] = UnitStatus::row_rect(row);
            let right = x + width + 18;
            let bottom = y + 16;
            let mode = u8::from(status.rows[row].is_some());
            if slot.is_multiple_of(2) {
                format!(
                    "{} r={x},{y},{right},{bottom} m={mode} bg=0.14902,0,0,0 b=1 h=0 fg=none",
                    head("EEUIFMGAttribute")
                )
            } else {
                format!(
                    "{} r={},{y},{right},{bottom} m={mode} bg=0,0,0,0 b=0 h=0 (an attribute value)",
                    head("UITextLabel"),
                    x + 19
                )
            }
        }
        _ => format!(
            "{} r=156,634,240,650 m=0 bg=0,0,0,0 b=0 h=0 fg=0,0,0 tr=1 fh=14 '' lines=1 '{}'",
            head("UITextLabel"),
            editor_string(ARMOR)
        ),
    }
}

/// Project the model-backed Units panel into the editor replay's original control format.
fn unit_control(i: u32, group: &str, model: &crate::screens::editor_form::EditorModel) -> Option<String> {
    use crate::screens::editor_unit::{UnitFilter, UnitPalette, EE_SCREENS_SEUN_IDS_SORT};
    let first = model.unit_start?;
    let panel = first + 19;
    if (panel..panel + crate::screens::editor_unit::status::SLOTS).contains(&i) {
        return Some(unit_status_control(i, i - panel, group, &model.unit_status));
    }
    let cargo = &model.cargo;
    let mode = u8::from(cargo.shown);
    if i == first {
        let caption = editor_string(crate::screens::editor_unit::EE_SCREENS_SEUN_IDS_CARGO);
        return Some(format!("  c{i} UITextLabel id=0x3f3 ix={i} g={group} r=260,613,484,628 m={mode} bg=0.4,0,0,0 b=0 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{caption}'"));
    }
    if i == first + 14 {
        let n = cargo.labels.len();
        let selected = selection_text(cargo.selected.map(|index| index as u32));
        let mut line=format!("  c{i} EEUIFSELBCargoList id=0x3f2 ix={i} g={group} r=260,633,484,731 m={mode} bg=0.4,0,0,0 b=3 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' n={n} sel={selected}");
        for (k, label) in cargo.labels.iter().take(6).enumerate() {
            line += &format!("{}'{label}'", if k == 0 { " " } else { "|" });
        }
        return Some(line);
    }
    if i == first + 15 {
        let caption = editor_string(ee_base::string_ids::IDS_SE_REMOVE as u32);
        return Some(format!("  c{i} EEUIFSEBRemoveCargo id=0x3f4 ix={i} g={group} r=486,707,585,731 m={mode} bg=1,0,0,0 b=2 h=0 fg=1,1,1 tr=1 fh=16 '{caption}'"));
    }
    if i == first + 10 {
        let classes = &model.unit_classes;
        let n = classes.labels.len();
        let selected = selection_text(classes.selected.map(|i| i as u32));
        let mut line=format!("  c{i} EEUIFSELBUnitList id=0x3f1 ix={i} g={group} r=0,125,211,605 m=1 bg=0.4,0,0,0 b=3 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=11 '' n={n} sel={selected}");
        for (k, label) in classes.labels.iter().take(6).enumerate() {
            line += &format!("{}'{label}'", if k == 0 { " " } else { "|" });
        }
        return Some(line);
    }
    if let Some(filter) = UnitFilter::at(first, i) {
        let (left, top, right) = match filter {
            UnitFilter::World => (0, 30, 139),
            UnitFilter::Players => (0, 51, 139),
            UnitFilter::Sort(sort) => (145, 47 + 21 * sort as i32, 211),
        };
        let id = filter.id();
        let text = editor_string(filter.string());
        let checked = u8::from(filter.checked(model.unit_filters));
        return Some(format!(
            "  c{i} UIRadioButton id=0x{id:x} ix={i} g={group} r={left},{top},{right},{} m=1 bg=0.4,0,0,0 b=0 h=0 k={checked} fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{text}' btn fg=none e1=EESEERust",
            top + 19
        ));
    }
    if i.checked_sub(first)? == 3 {
        let text = editor_string(EE_SCREENS_SEUN_IDS_SORT);
        return Some(format!("  c{i} UITextLabel id=0x3ed ix={i} g={group} r=145,30,211,45 m=1 bg=0.4,0,0,0 b=0 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{text}'"));
    }
    if i.checked_sub(first)? == 16 {
        return Some(format!(
            "  c{i} EEUIFSEBRotation id=0x3f5 ix={i} g={group} r=500,633,549,682 m=1 bg=0,0,0,0 b=0 h=8516 fg=none"
        ));
    }
    let palette = UnitPalette::at(first, i)?;
    let x = 35 * palette as u32;
    let id = 0x406 + palette as u32;
    let checked = u8::from(model.unit_palette == palette);
    Some(format!(
        "  c{i} EEUIFSEBUnitType id=0x{id:x} ix={i} g={group} r={x},0,{},24 m=1 bg=0,0,0,0 b=0 h={} k={checked} label=none btn fg=none e8=EESEERust",
        x + 34, palette.help()
    ))
}

/// The form's controls: every control with an index in [first, last] or in the entity group `group` (-1: any): its
/// class, id, groups, rectangle, display mode, background, border, help string, text colour and font height, texts,
/// check state, selection and lines, slider value and range, and the trigger events by id.
pub fn form_digest(first: u32, last: u32, group: i32, out: &mut Vec<String>) {
    use crate::screens::editor_brush::BrushRow;
    let snapshot = x::editor_snapshot();
    use crate::screens::editor_elevation::ElevationRow;
    use crate::screens::editor_map::MapRow;
    use crate::screens::editor_terrain::TerrainRow;
    let label = |group: u32| format!("{group}{}", if snapshot.group_enabled(group) { "" } else { "d" });
    let player_groups = [4, 5, 8].map(label);
    let toolbar_group = label(0);
    let effect_group = label(13);
    let unit_group = label(crate::screens::editor_unit::GROUP);
    let terrain_group = label(TerrainRow::GROUP as u32);
    let map_group = label(MapRow::GROUP as u32);
    let elevation_group = label(ElevationRow::GROUP as u32);
    let brush_groups = BrushRow::GROUPS.map(|group| label(group as u32)).join(",");
    use crate::screens::editor_form::{ToolbarRow, TOOLBAR_ROWS};
    // The toolbar is reserved last. Its end is the logical form length, including
    // model-owned entries that never have native control objects.
    let count = snapshot.toolbar_start.map_or(0, |i| i + TOOLBAR_ROWS);
    let mut i = first;
    while i <= last && i < count {
        i += 1;
        let i = i - 1;
        if snapshot.unit_command.slot == Some(i) {
            if group <= 0 {
                let r = snapshot.unit_command.rect;
                let bounds = rect_text([r.left, r.top, r.right, r.bottom]);
                let active = u8::from(snapshot.unit_command.active);
                out.push(format!("  c{i} EEUICCommandUnits id=0x3f7 ix={i} g={toolbar_group} r={bounds} m={active} bg=0,0,0,0 b=0 h=0"));
            }
            continue;
        }
        let selection = [
            (snapshot.object_selection, crate::screens::editor_object::EE_SCREENS_SEOB_SELECT_UNITS),
            (snapshot.unit_selection, 0x3f6),
        ]
        .into_iter()
        .find(|(selection, _)| selection.slot == Some(i));
        if let Some((selection, id)) = selection {
            if group <= 0 {
                let r = selection.rect;
                let bounds = rect_text([r.left, r.top, r.right, r.bottom]);
                out.push(format!(
                    "  c{i} EEUICSelectUnits id=0x{id:x} ix={i} g={toolbar_group} r={bounds} m={} bg=0,0,0,0 b=0 h=0",
                    u8::from(selection.active())
                ));
            }
            continue;
        }
        if let Some(index) = snapshot
            .trigger_draft
            .effect_slider_start
            .and_then(|start| i.checked_sub(start))
            .filter(|&offset| (offset as usize) < crate::screens::editor_tscreen::sliders::COUNT)
        {
            if group < 0 || group == 13 {
                let id = crate::screens::editor_tscreen::sliders::FIRST + index;
                let slider = snapshot.trigger_draft.effect_sliders[index as usize];
                let [l, t, r, b] = slider.track.rect;
                let help = snapshot.trigger_draft.effect_help.string_id(id).unwrap_or(0);
                out.push(format!("  c{i} UISlider id={id:#x} ix={i} g={effect_group} r={l},{t},{r},{b} m={} bg=0.4,0,0,0 b=2 h={help} v={} max={}{}",u8::from(slider.visible),slider.track.value,slider.track.max,slider.event_name()));
            }
            continue;
        }
        if i == crate::screens::editor_form::PLAYER_INDEX {
            if group <= 0 {
                let selector = snapshot.player_selector;
                let [left, top] = selector.origin;
                let (right, bottom) = (left + 139, top + 19);
                let mode = u8::from(selector.visible);
                let labels = selector.labels(editor_string);
                let selected = selection_text(selector.selected.map(|line| line as u32));
                let text = labels.get(selector.index()).map(String::as_str).unwrap_or_default();
                let entries = labels.iter().take(6).map(|label| format!("'{label}'")).collect::<Vec<_>>().join("|");
                out.push(format!(
                    "  c{i} UIComboBox id=0x149 ix={i} g={toolbar_group} r={left},{top},{right},{bottom} m={mode} bg=0,0,0,0 b=0 h=0 tb=1 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{text}' n={} sel={selected} {entries} e3=EEScreenEvent",
                    labels.len()
                ));
            }
            continue;
        }
        if i == crate::screens::editor_form::MINIMAP_INDEX {
            if group <= 0 {
                use crate::screens::editor_form::{MINIMAP_BORDER, MINIMAP_ID, MINIMAP_RECT};
                let rect = rect_text(MINIMAP_RECT);
                let mode = u8::from(snapshot.minimap_visible);
                out.push(format!("  c{i} EEUIMiniMap id=0x{MINIMAP_ID:x} ix={i} g={toolbar_group} r={rect} m={mode} bg=0,0,0,0 b={MINIMAP_BORDER} h=0"));
            }
            continue;
        }
        if let Some(side) = snapshot.player_headings.tech_side_at(i) {
            if group < 0 || group == 5 {
                let list = &snapshot.tech_lists[side as usize];
                let id = side.id();
                let left = 245 + 300 * side as usize;
                let n = list.ids.len();
                let selected = selection_text(list.selected.map(|index| index as u32));
                let mut line=format!("  c{i} EESEUITechListBox id=0x{id:x} ix={i} g={} r={left},74,{},523 m=1 bg=0.4,0,0,0 b=3 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' n={n} sel={selected}",player_groups[1],left+249);
                for (k, label) in list.labels.iter().take(6).enumerate() {
                    line += &format!("{}'{label}'", if k == 0 { " " } else { "|" });
                }
                out.push(line);
            }
            continue;
        }
        if let Some(id) = snapshot.player_headings.player_row_id(i) {
            if let Some(player) = crate::screens::editor_players::civs::Civilization::row(id) {
                if group < 0 || group == 4 {
                    let row = &snapshot.player_civs[player];
                    let y = if player == 0 { 74 } else { 130 + 26 * (player - 1) };
                    let sel = selection_text(row.highlight);
                    let mut line = format!("  c{i} UIComboBox id=0x{id:x} ix={i} g={} r=325,{y},499,{} m={} bg=0,0,0,0 b=0 h=0 tb=1 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{}' n={} sel={sel}",player_groups[0],y+19,u8::from(row.shown),row.label(),row.names().len());
                    for (k, name) in row.names().take(6).enumerate() {
                        line += &format!("{}'{name}'", if k == 0 { " " } else { "|" });
                    }
                    out.push(line);
                }
                continue;
            }
            if let Some(player) = crate::screens::editor_players::engine::EngineChoice::row(id) {
                if group < 0 || group == 4 {
                    let row = snapshot.player_engines[player];
                    let y = 130 + 26 * (player - 1);
                    let sel = selection_text(row.highlight);
                    // The toolkit stored empty strings in these slots. The live UI resolves
                    // localized and manifest labels separately from the raw selection.
                    let mut line = format!("  c{i} UIComboBox id=0x{id:x} ix={i} g={} r=605,{y},779,{} m={} bg=0,0,0,0 b=0 h=0 tb=1 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '' n={} sel={sel}",player_groups[0],y+19,u8::from(row.shown),row.count);
                    for k in 0..row.count.min(6) {
                        line += if k == 0 { " ''" } else { "|''" };
                    }
                    out.push(line);
                }
                continue;
            }
            if let Some(field) = crate::screens::editor_players::epochs::EpochField::by_id(id) {
                if group < 0 || group == 4 {
                    let row = snapshot.player_epochs[field.row];
                    let (x, y) = field.origin();
                    let lines = field.lines(row, editor_string);
                    let label = lines.get(field.index(row) as usize).map_or("", String::as_str);
                    let sel = selection_text(field.highlight(row));
                    let mut line = format!("  c{i} UIComboBox id=0x{id:x} ix={i} g={} r={x},{y},{},{} m={} bg=0,0,0,0 b=0 h=0 tb=1 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{label}' n={} sel={sel}",player_groups[0],x+174,y+19,u8::from(row.shown),lines.len());
                    for (k, name) in lines.iter().take(6).enumerate() {
                        line += &format!("{}'{name}'", if k == 0 { " " } else { "|" });
                    }
                    if field.start {
                        line += " e3=EESEERust";
                    }
                    out.push(line);
                }
                continue;
            }
            if let Some(row) = crate::screens::editor_players::citizens_row(id & !1) {
                if group < 0 || group == 4 {
                    let settings = snapshot.player_checks[row];
                    let mode = u8::from(settings.show_ai);
                    let [left, y, right, bottom] = settings.citizens.rect;
                    let value = settings.citizens.value;
                    let group_name = &player_groups[0];
                    if id.is_multiple_of(2) {
                        out.push(format!("  c{i} UISlider id=0x{id:x} ix={i} g={group_name} r={left},{y},{right},{bottom} m={mode} bg=0,0,0,0 b=2 h=0 v={value} max=100 e0=UIESliderChange"));
                    } else {
                        out.push(format!("  c{i} UITextLabel id=0x{id:x} ix={i} g={group_name} r=690,{y},739,{bottom} m={mode} bg=0.501961,0,0,0 b=0 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{value}'"));
                    }
                }
                continue;
            }
            use crate::screens::editor_players::PlayerIdentity;
            if let Some(player) = PlayerIdentity::color_row(id) {
                if group < 0 || group == 4 {
                    let identity = &snapshot.player_identities[player];
                    let y = 130 + 26 * (player - 1);
                    out.push(format!(
                        "  c{i} EEUIBColor id=0x{id:x} ix={i} g={} r=110,{y},134,{} m={} bg=1,{} b=3 h=0 fg=none",
                        player_groups[0],
                        y + 24,
                        u8::from(identity.title_shown),
                        colour(identity.rgb())
                    ));
                }
                continue;
            }
            if let Some(player) = PlayerIdentity::title_row(id) {
                if group < 0 || group == 4 {
                    let y = 130 + (player - 1) * 26;
                    let title = PlayerIdentity::title(player, editor_string);
                    let mode = u8::from(snapshot.player_identities[player].title_shown);
                    out.push(format!(
                        "  c{i} UITextLabel id=0x13d ix={i} g={} r=5,{y},104,{} m={mode} bg=0.4,0,0,0 b=0 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{title}'",
                        player_groups[0], y+23
                    ));
                }
                continue;
            }
            if let Some(player) = PlayerIdentity::name_row(id) {
                if group < 0 || group == 4 {
                    let y = 130 + (player - 1) * 26;
                    let identity = &snapshot.player_identities[player];
                    out.push(format!(
                        "  c{i} UIEditBox id=0x{id:x} ix={i} g={} r=145,{y},319,{} m={} bg=0.501961,0,0,0 b=2 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{}'",
                        player_groups[0], y+19, u8::from(identity.name_shown), identity.text()
                    ));
                }
                continue;
            }
            if let Some(field) = crate::screens::editor_players::PlayerResource::by_id(id) {
                if group < 0 || group == 4 {
                    let (x, y) = field.origin();
                    let (shown, text) = field.read(&snapshot.player_resources);
                    out.push(format!(
                        "  c{i} UIEditBox id=0x{id:x} ix={i} g={} r={x},{y},{},{} m={} bg=0.4,0,0,0 b=2 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{text}'",
                        player_groups[0], x+54,y+23,u8::from(shown)
                    ));
                }
                continue;
            }
            if let Some(check) = crate::screens::editor_players::PlayerCheck::by_id(id) {
                if group < 0 || group == 4 {
                    let (x, y) = check.origin();
                    let (shown, on) = check.state(&snapshot.player_checks);
                    out.push(format!(
                        "  c{i} UICheckBox id=0x{id:x} ix={i} g={} r={x},{y},{},{} m={} bg=0,0,0,0 b=0 h=0 k={} label=none",
                        player_groups[0], x + 19, y + 19, u8::from(shown), u8::from(on)
                    ));
                }
                continue;
            }
        }
        if let Some(arrow) = snapshot.player_headings.tech_arrow_at(i) {
            if group < 0 || group == 5 {
                let y = 240 + arrow as u32 * 31;
                out.push(format!(
                    "  c{i} EESEBSelect id=0x{:x} ix={i} g={} r=500,{y},539,{} m=1 bg=1,0,0,0 b=3 h=0 fg=1,1,1 tr=1 fh=16 '{}'",
                    0x156 + arrow as u32, player_groups[1], y+24, arrow.caption()
                ));
            }
            continue;
        }
        if let Some(id) = snapshot.game_options.control_at(i) {
            if group < 0 || group == 8 {
                let mut options = snapshot.game_options;
                let group_name = &player_groups[2];
                if let Some(slider) = options.slider(id) {
                    let [left, y, right, bottom] = slider.rect;
                    let event = if id == crate::screens::editor_players::options::UNIT_LIMIT {
                        "EESEERust"
                    } else {
                        "UIESliderChange"
                    };
                    out.push(format!("  c{i} UISlider id=0x{id:x} ix={i} g={group_name} r={left},{y},{right},{bottom} m=1 bg=0.4,0,0,0 b=2 h=0 v={} max={} e0={event}",slider.value,slider.max));
                } else if let Some(label) = options.label(id, snapshot.player_counts.count(), editor_string) {
                    let (kind, [left, top, right, bottom], checked) = match id {
                        0x15f => ("UITextLabel", [600, 100, 774, 113], String::new()),
                        0x16a => ("UITextLabel", [725, 114, 774, 127], String::new()),
                        0x161 => ("UITextLabel", [600, 134, 724, 147], String::new()),
                        0x162 => ("UITextLabel", [725, 134, 774, 147], String::new()),
                        0x163 => ("UITextLabel", [600, 152, 774, 165], String::new()),
                        0x165 => ("UITextLabel", [725, 166, 774, 179], String::new()),
                        _ => {
                            let index =
                                crate::screens::editor_players::options::CHECKS.iter().position(|&k| k == id).unwrap();
                            let y = 190 + 24 * index;
                            ("UICheckBox", [600, y, 774, y + 19], format!(" k={}", u8::from(options.checks[index])))
                        }
                    };
                    out.push(format!("  c{i} {kind} id=0x{id:x} ix={i} g={group_name} r={left},{top},{right},{bottom} m=1 bg=0.4,0,0,0 b=0 h=0{checked} fg=0.996078,0.968627,0.12549 tr=1 fh=14 '' lines=1 '{label}'"));
                }
            }
            continue;
        }
        if let Some(id) = snapshot.diplomacy.label_at(i) {
            if group < 0 || group == 8 {
                if let Some((label, shown, [left, top, right, bottom])) =
                    snapshot.diplomacy.label(id, snapshot.player_counts.count())
                {
                    out.push(format!(
                        "  c{i} UITextLabel id=0x{id:x} ix={i} g={} r={left},{top},{right},{bottom} m={} bg=0.4,0,0,0 b=0 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{label}'",
                        player_groups[2], u8::from(shown)
                    ));
                }
            }
            continue;
        }
        if let Some(control) = snapshot.diplomacy.control_at(i) {
            if group < 0 || group == 8 {
                if let (Some((row, col)), Some(pair)) = (
                    crate::screens::editor_players::DiplomacyGrid::position(control),
                    snapshot.diplomacy.stance(control),
                ) {
                    let x = 274 + (col - 1) * 25;
                    let y = 125 + (row - 1) * 25;
                    out.push(format!(
                        "  c{i} EESEUIBDiplomacy id=0x{control:x} ix={i} g={} r={x},{y},{},{} m={} bg=0,0,0,0 b=0 h={} fg=none",
                        player_groups[2], x+22, y+22, u8::from(col<=snapshot.player_counts.count()), pair.help()
                    ));
                }
            }
            continue;
        }
        if snapshot.player_headings.is_display_epochs(i) {
            if group < 0 || group == 5 {
                out.push(format!(
                    "  c{i} UICheckBox id=0x15e ix={i} g={} r=5,370,154,389 m=1 bg=0.4,0,0,0 b=0 h=0 k={} fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{}' e1=EEScreenEvent e2=EEScreenEvent",
                    player_groups[1], u8::from(snapshot.display_epochs),
                    editor_string(crate::screens::editor_players::EE_SCREENS_SEPL_IDS_DISPLAY_EPOCHS)
                ));
            }
            continue;
        }
        if snapshot.player_headings.is_max_players(i) {
            if group < 0 || group == 4 {
                let counts = snapshot.player_counts;
                let labels =
                    counts.labels(&editor_string(crate::screens::editor_players::EE_SCREENS_SEPL_IDS_SE_PLAYERS));
                let selected = counts.selection().map_or_else(|| "none".to_owned(), |i| i.to_string());
                let visible = labels.iter().take(6).cloned().collect::<Vec<_>>().join("'|'");
                out.push(format!(
                    "  c{i} EESECBMaxPlayer id=0x15c ix={i} g={} r=5,47,129,66 m=1 bg=0,0,0,0 b=0 h=0 tb=1 fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{}' n={} sel={selected} '{visible}'",
                    player_groups[0], labels[counts.selection().unwrap_or(0)], labels.len()
                ));
            }
            continue;
        }
        if snapshot.player_headings.is_set_all(i) {
            if group < 0 || group == 4 {
                out.push(format!(
                    "  c{i} EESEPSSetPlayers id=0x144 ix={i} g={} r=5,91,104,115 m=1 bg=1,0,0,0 b=3 h=0 fg=1,1,1 tr=1 fh=16 '{}'",
                    player_groups[0], editor_string(20522)
                ));
            }
            continue;
        }
        if let Some(filter) = snapshot.player_headings.tech_filter_at(i) {
            if group < 0 || group == 5 {
                let y = 220 + filter as u32 * 25;
                out.push(format!(
                    "  c{i} EESERBUnitTypes id=0x{:x} ix={i} g={} r=5,{y},144,{} m=1 bg=0,0,0,0 b=0 h=0 k={} fg=0.996078,0.968627,0.12549 tr=1 fh=16 '' lines=1 '{}' btn fg=none",
                    0x14a + filter as u32, player_groups[1], y+23, u8::from(filter == snapshot.tech_filter), editor_string(filter.string())
                ));
            }
            continue;
        }
        if let Some(page) = snapshot.player_headings.tab_at(i) {
            if group < 0 || matches!(group, 4 | 5 | 8) {
                let x = page as u32 * 150;
                out.push(format!(
                    "  c{i} EESETab id=0x{:x} ix={i} g={} r={x},0,{},24 m=1 bg=1,0,0,0 b=3 h=0 k={} label=none btn fg=1,1,1 tr=1 fh=16 '{}'",
                    page.id(), player_groups.join(","), x+149, u8::from(page == snapshot.player_page), editor_string(page.string())
                ));
            }
            continue;
        }
        if let Some(heading) = snapshot.player_headings.at(i) {
            if group < 0 || group == heading.group {
                let [left, top, right, bottom] = heading.rect;
                let groups = &player_groups[if heading.group == 8 { 2 } else { heading.group as usize - 4 }];
                out.push(format!(
                    "  c{i} UITextLabel id=0x{:x} ix={i} g={groups} r={left},{top},{right},{bottom} m={} bg=0.4,0,0,0 b=0 h=0 fg=0.996078,0.968627,0.12549 tr=1 fh={} '' lines=1 '{}'",
                    heading.id, u8::from(heading.shown), heading.font_height, editor_string(heading.string)
                ));
            }
            continue;
        }
        if i == crate::screens::editor_form::HELP_INDEX {
            if group <= 0 {
                let help = &snapshot.help;
                let rect = rect_text(help.rect.map(|v| v as f32));
                let mode = u8::from(help.visible);
                let lines = help.lines.len();
                let mut label = format!("  c{i} UITextLabel id=0x10 ix={i} g={toolbar_group} r={rect} m={mode} bg=1,1,1,1 b=0 h=0 fg=0,0,0 tr=1 fh=14 '' lines={lines}");
                for (k, text) in help.lines.iter().take(4).enumerate() {
                    label += &format!("{}'{text}'", if k == 0 { " " } else { "|" });
                }
                out.push(label);
            }
            continue;
        }
        // The status content and fitted bounds are load-thread timing dependent in a full form dump.
        if i == crate::screens::editor_form::STATUS_INDEX {
            if group <= 0 {
                out.push(format!("  c{i} the load text g={toolbar_group}"));
            }
            continue;
        }
        if let Some(row) = snapshot.toolbar_start.and_then(|start| ToolbarRow::at(start, i)) {
            if group <= 0 {
                out.push(toolbar_control(i, row, &toolbar_group, &snapshot));
            }
            continue;
        }
        if let Some(row) = unit_control(i, &unit_group, &snapshot) {
            if group < 0 || group as u32 == crate::screens::editor_unit::GROUP {
                out.push(row);
            }
            continue;
        }
        let canvas = if snapshot.elevation_start == Some(i + 1) {
            Some((ElevationRow::GROUP, &elevation_group, "EEUIFSEPaintElevation", 0xa1))
        } else if snapshot.terrain_start.map(|first| first + 6) == Some(i) {
            Some((TerrainRow::GROUP, &terrain_group, "EEUIFSETerrainPaint", 0xcd))
        } else {
            None
        };
        if let Some((page, groups, name, id)) = canvas {
            if group < 0 || group == page {
                let [l, t, r, b] = crate::screens::editor_paint::bounds();
                out.push(format!(
                    "  c{i} {name} id=0x{id:x} ix={i} g={groups} r={l},{t},{r},{b} m=1 bg=0,0,0,0 b=0 h=0"
                ));
            }
            continue;
        }
        if let Some(row) = snapshot.terrain_start.and_then(|first| TerrainRow::at(first, i)) {
            if group < 0 || group == TerrainRow::GROUP {
                out.push(terrain_control(i, row, &terrain_group, snapshot.terrain.mode));
            }
            continue;
        }
        if let Some(row) = snapshot.map_start.and_then(|first| MapRow::at(first, i)) {
            if group < 0 || group == MapRow::GROUP {
                out.push(map_control(i, row, &map_group, &snapshot));
            }
            continue;
        }
        if let Some(row) = snapshot.elevation_start.and_then(|first| ElevationRow::at(first, i)) {
            if group < 0 || group == ElevationRow::GROUP {
                let text = row.text(snapshot.elevation, editor_string);
                out.push(elevation_control(i, row, &elevation_group, snapshot.elevation, &text));
            }
            continue;
        }
        if let Some(row) = snapshot.brush_start.and_then(|first| BrushRow::at(first, i)) {
            if group < 0 || BrushRow::GROUPS.contains(&group) {
                out.push(brush_control(i, row, &brush_groups, snapshot.brush.size, brush_label(row)));
            }
        }
    }
}

/// The players as the player tab writes them: names, colours, civilizations, epochs, resource caps, shared line of
/// sight, game options, the computer players' settings, stances; the world's game options.
pub fn players_digest(out: &mut Vec<String>) {
    let n = super::sim_ops::h(super::sim_ops::EeSimDriverSim::NumPlayers, 0, &[]) as u32;
    for p in 0..n {
        let q = crate::tech_tree::objects::world_player(p as i64);
        if q == 0 {
            out.push(format!("  player {p} none"));
            continue;
        }
        let (cur_epoch, start_epoch, end_epoch) =
            crate::tech_tree::objects::with_tree(crate::tech_tree::objects::player_tree(q), |t| {
                (t.mCurrentEpoch, t.mStartEpoch, t.mEndEpoch)
            });
        let caps: Vec<String> = (2..7).map(|i| (h(O::PlayerResourceCap, q, &[i]) as i32).to_string()).collect();
        let enemies: String = (0..n).map(|j| (h(O::PlayerEnemy, q, &[j as i64]) as i32).to_string()).collect();
        let (upgrades, points, shared_los) = ee_sim::units::player::with_player(q as u64, |player| {
            let civ = &player.civilization;
            (civ.mPurchasedUpgrades.mCount, civ.mAvailablePoints, player.saved.mSharedLOS)
        })
        .unwrap_or_default();
        let mut line = format!(
            "  player {p} '{}' colour={} civ='{}' epochs={},{},{} caps={} los={} upgrades={} points={} enemies={enemies}",
            ht(O::PlayerName, q, 0),
            colour(gc::pcolor(q)),
            ht(O::PlayerCivilizationFile, q, 0),
            cur_epoch,
            start_epoch,
            end_epoch,
            caps.join(","),
            i64::from(shared_los),
            upgrades,
            format_g(points as f64)
        );
        if p > 0 {
            line += &format!(
                " options={},{}",
                h(O::OptionsPlayerColor, 0, &[p as i64 - 1]) as u32,
                h(O::OptionsPlayerB36, 0, &[p as i64 - 1])
            );
        }
        let c = gc::pobj(q).mComputerPlayer.raw();
        if c != 0 {
            let f = gc::cpf(c);
            let flags: String = [
                f.mActive,
                f.mIsCheating,
                f.mCanAttack,
                f.mCanDefend,
                f.mCanBuild,
                f.mCanExplore,
                f.mIgnoreOthers,
                f.mCanGather,
            ]
            .iter()
            .map(|&k| (k as i64).to_string())
            .collect();
            line += &format!(" ai={flags} citizens={}", format_g(f.mCitizenPercentage as f64));
        }
        out.push(line);
    }
    let w = gc::records::g_fields();
    let rts = gc::records::g_rts();
    with_game_options(|o| {
        out.push(format!(
            "  world max={} population={} wonders={} victory={} teams={} cheats={} improvements={} carbon={} \
             options={},{},{},{},{}",
            w.mMaxPlayers,
            rts.mPopulationLimit,
            w.mNumberOfWondersToWin as i32,
            w.mVictoryEnabled as i64,
            w.mTeamsLocked as i64,
            w.mCheatsEnabled as i64,
            w.mUnitImprovementsAllowed as i64,
            w.mUsingCarbon as i64,
            o.mUnitLimit as i32,
            o.mWondersForVictory as i32,
            o.mVictory as i64,
            o.mLockTeams as i64,
            o.mCheatCodes as i64
        ));
    });
}

/// The editor's load thread drained: every message posted to it so far handled, as
/// EEDataPreLoading::WaitForMessageQueue (its 0x40a sets mMessageQueueDone); the digests that read what it loads
/// (epochs, tech trees, the load text) run after it, so they do not depend on its timing.
pub fn sync_load_thread() {
    x::sync_load_thread();
}

/// The terrain tab: its terrains' and colour types' table ids in order, the selected terrain, the type list (each
/// line's name, preview and colour set), the colour list (each set's size and first colour), their selections, the
/// preview bitmap's texture and corner colours, the paint radios, the controls' display modes, the paint area's
/// centring, the brush group's size, highlight and rectangle.
pub fn terrain_digest(out: &mut Vec<String>) {
    use crate::screens::editor_terrain::*;
    let t = x::tab(2); // kEditorTabTerrain
                       // SAFETY: the terrain tab's Rust object
    let get = |what: u32, k: u32| x::ee_screens_setn_get(t, what, k) as i32;
    let mut s = format!("  terrain selected={} terrains", get(EE_SCREENS_SETN_GET_SELECTED, 0) as u32 as u32 as i32);
    for k in 0..get(EE_SCREENS_SETN_GET_TERRAIN_COUNT, 0) as u32 {
        s += &format!(" {}", get(EE_SCREENS_SETN_GET_TERRAIN_ID, k));
    }
    s += " colors";
    for k in 0..get(EE_SCREENS_SETN_GET_COLOR_COUNT, 0) as u32 {
        s += &format!(" {}", get(EE_SCREENS_SETN_GET_COLOR_ID, k));
    }
    out.push(s);
    let Some(tab) = x::terrain_tab() else { return };
    let m = x::editor_snapshot();
    let state = m.terrain;
    let mut s = format!("  types n={} sel={}:", tab.entries.len(), selection_text(state.kind));
    for (k, (name, _)) in tab.entries.iter().enumerate() {
        let texture = m.terrain_active && tab.previews.get(k).is_some_and(Option::is_some);
        s += &format!(" '{name}'{}{}", if texture { "t" } else { "-" }, tab.sets[k]);
    }
    out.push(s);
    let mut s = format!("  colorsets n={} sel={}:", tab.ramps.len(), selection_text(state.colour));
    for ramp in &tab.ramps {
        s += &format!(" {}", ramp.len());
        if let Some(first) = ramp.first() {
            s += &format!("/{}", colour(*first));
        }
    }
    out.push(s);
    let corners = m.terrain_preview.as_ref().map_or([[1.; 3]; 4], |p| p.corners);
    let mut s = format!(
        "  preview texture={} corners {} {} {} {} modes",
        u8::from(m.terrain_preview.is_some()),
        colour(corners[0]),
        colour(corners[1]),
        colour(corners[2]),
        colour(corners[3])
    );
    for row in
        [TerrainRow::TypeLabel, TerrainRow::Types, TerrainRow::ColourLabel, TerrainRow::Colours, TerrainRow::Preview]
    {
        s += &format!(" {}", u8::from(row.visible(state.mode)));
    }
    s += &format!(
        " radios {}{}",
        u8::from(state.mode == TerrainPaintMode::Terrain),
        u8::from(state.mode == TerrainPaintMode::Bulldozer)
    );
    s += &format!(" centered={}", u8::from(x::editor_snapshot().terrain_centered));
    let brush = x::editor_snapshot().brush;
    out.push(format!("{s} {}", brush_text(brush)));
}

pub(crate) fn brush_text(brush: crate::screens::editor_form::EditorBrush) -> String {
    format!(
        "brush size={} shown={} centered={} rect={}",
        brush.size,
        u8::from(brush.shown),
        u8::from(brush.centered),
        rect_text(brush.rect)
    )
}

/// The player tab's two tech lists: each one's techs (ids, in order), lines, selection and the lines CopyData marks.
pub fn tech_digest(out: &mut Vec<String>) {
    use crate::screens::editor_players::tech::Side;
    let model = x::editor_snapshot();
    for side in Side::ALL {
        let id = side.id();
        let list = &model.tech_lists[side as usize];
        let mut s = format!(
            "  techs {id} n={} lines={} sel={} marked",
            list.ids.len(),
            list.labels.len(),
            selection_text(list.selected.map(|i| i as u32))
        );
        #[cfg(not(test))]
        for row in crate::screens::editor_players::tech::live::marks(list, side, model.player_selector.index() as u32) {
            s += &format!(" {row}");
        }
        s += " ids";
        for t in list.ids.iter() {
            s += &format!(" {t}");
        }
        out.push(s);
        let mut s = "  lines".to_string();
        for (k, label) in list.labels.iter().enumerate() {
            s += &format!("{}'{label}'", if k == 0 { " " } else { "|" });
        }
        out.push(s);
    }
}

/// Stable prefix shared with the model replay of the editor script.
pub(crate) fn form_header(state: &crate::screens::editor_form::EditorModel, units: &str) -> String {
    format!(
        "  form tab={} eg={} on={} cargo={} sel=[{units}] b={}{} sw={} sus={} hid={} exit={}",
        state.current_tab as i32,
        state.entity_group as i32,
        u8::from(state.entity_group_enabled),
        state.cargo_units as i32,
        u8::from(state.b2b1),
        u8::from(state.b2b2),
        u8::from(state.switching),
        u8::from(state.suspended),
        u8::from(state.ui_hidden),
        u8::from(state.exit_after_save),
    )
}

/// The editor form's own state: its tab and control group, the selection and its cargo count, its flags, the mini
/// map's, help label's and load text's display modes (the load text's text after the load thread is idle), the
/// brush highlight, the saved view and panel rectangles, the edge scroll's edges.
pub fn form_state(out: &mut Vec<String>) {
    sync_load_thread();
    let mut units = String::new();
    for (i, u) in x::selected_units().enumerate() {
        units += if i == 0 { "" } else { "," };
        if u == 0 {
            units += "null";
        } else {
            units += &(gc::unit_id(u) as u32).to_string();
            // SAFETY: the editor's selected unit's record
            units += if gc::records::un_rts_mut(u).mIsEditorSelected { "" } else { "!" };
        }
    }
    let state = x::editor_snapshot();
    let mut line = format!(
        "{} mini={} help={} load={} hl={} view={} panel={} edges={}",
        form_header(&state, &units),
        u8::from(state.minimap_visible),
        u8::from(state.help.visible),
        u8::from(state.status.visible),
        u8::from(state.brush.shown),
        rect_text(state.saved_view),
        rect_text(state.panel),
        rect_text(x::scroll_edges())
    );
    if state.status.visible {
        let text = &state.status.text;
        line += &format!(" fg=0.996078,0.968627,0.12549 tr=1 fh=11 '{text}' lines=1 '{text}'");
    }
    out.push(line);
    let mut groups = "  groups".to_string();
    for group in 0..crate::screens::editor_form::EDITOR_GROUP_COUNT {
        groups += if state.group_enabled(group) { " 1" } else { " 0" };
    }
    out.push(groups);
}

/// The trigger-only save's report: a fixed set of changes first with `setup` (a trigger off, looping, timed and
/// described; a NOT and an OR; a wrapper past the conditions and one past the effects; a looping trigger's effect
/// naming the class; an effect of no type; an object in an effect's list, one a parent, an area an object's and one
/// an effect's), then the save's result and ScenarioTriggers.txt's lines.
pub fn trigger_report(setup: bool, out: &mut Vec<String>) {
    let triggers = sm_list(L_TRIGGERS);
    let effects = sm_list(L_EFFECTS);
    let conditions = sm_list(L_CONDITIONS);
    if setup && triggers.len() >= 2 && effects.len() >= 3 && conditions.len() >= 2 {
        let t = triggers[0];
        h(O::TriggerSetIsOn, t, &[0]);
        h(O::TriggerSetIsLooping, t, &[1]);
        h(O::TriggerSetConditionDuration, t, &[7]);
        x::hs(O::TriggerSetName, t, "Report One");
        x::hs(O::TriggerSetText, t, "A described trigger");
        trigger_set(t, 0, [0, 1, 1]);
        trigger_set_operator(t, 0, [0, 2]); // kSMTriggerOperatorOr
        trigger_set(t, 0, [1, 0, conditions.len() as i64 + 3]);
        trigger_set(t, 1, [0, 4, 1]);
        trigger_set_operator(t, 1, [0, 1]); // kSMTriggerOperatorAnd
        trigger_set(t, 1, [1, 0, effects.len() as i64 + 2]);
        with_effect_fields(effects[1], |f| {
            f.mType = 1; // kSMEffectObject
            f.mObjectAction = 10; // kSMObjectActionClassName
        });
        with_effect_fields(effects[2], |f| f.mType = 0); // kSMEffectNone
        let u = triggers[1];
        h(O::TriggerSetIsLooping, u, &[1]);
        trigger_set(u, 1, [0, 0, 2]);
        let objects = sm_list(L_OBJECTS);
        if objects.len() >= 4 && sm_list(L_AREAS).len() >= 4 {
            h(O::EffectPushObject, effects[1], &[1]);
            with_object_fields(objects[3], |f| f.mParent = 2);
            with_object_fields(objects[1], |f| f.mArea = 2);
            with_effect_fields(effects[2], |f| f.mTaskArea = 3);
        }
    }
    out.push(format!(
        "  result {}",
        x::form_call(crate::screens::editor_form::EE_SCREENS_SEFM_SAVE_TRIGGERS, 0, 0, None)
    ));
    let game_path = ht(O::StartupPath, 0, 0) + "ScenarioTriggers.txt";
    #[cfg(unix)]
    let native_path = {
        use std::os::unix::ffi::OsStringExt;
        ee_base::plat_core::path::resolve_path(game_path.as_bytes())
            .map(|bytes| std::path::PathBuf::from(std::ffi::OsString::from_vec(bytes)))
            .unwrap_or_else(|| std::path::PathBuf::from(&game_path))
    };
    #[cfg(not(unix))]
    let native_path = std::path::PathBuf::from(&game_path);
    let Ok(bytes) = std::fs::read(&native_path) else {
        out.push("  no report".into());
        return;
    };
    let mut line: Vec<u8> = Vec::new();
    for &c in &bytes {
        if c == b'\n' {
            out.push(format!("  | {}", String::from_utf8_lossy(&line)));
            line.clear();
        } else if c == b'\r' {
            line.extend_from_slice(b"<CR>");
        } else {
            line.push(c);
        }
    }
    if !line.is_empty() {
        out.push(format!("  | {}<no LF>", String::from_utf8_lossy(&line)));
    }
}

/// A trigger tab sub-screen's selection (`ee_screens_sets_sub`'s).
fn sub_selection(k: u32) -> (i32, bool) {
    let mut selection = 0i32;
    let mut has = false;
    // SAFETY: the trigger tab's Rust object
    x::ee_screens_sets_sub(x::trigger_tab(), k, &mut selection, &mut has);
    (selection, has)
}

/// The trigger tab's open trigger: the sub-screen's selection, then the trigger's flags, timer, conditions (not,
/// condition, operator) and effects (delay, effect, operator).
pub fn trigger_digest(out: &mut Vec<String>) {
    let (selection, has) = sub_selection(0); // kSETriggerScreenTrigger
    let t = h(O::SmGetTrigger, x::sm(), &[selection as i64]) as usize;
    out.push(format!("  trigger selection={selection} has={}", has as i32));
    if t == 0 {
        out.push("  trigger none".into());
        return;
    }
    let mut conditions = String::new();
    for i in 0..h(O::TriggerGetConditionCount, t, &[]) {
        let c = condition_entry(h(O::TriggerGetConditionAt, t, &[i]) as usize);
        conditions += &format!(
            "{}{}{}/{}",
            if i == 0 { "" } else { "," },
            if c.mIsNot { "!" } else { "" },
            c.mValue,
            c.mOperator
        );
    }
    let mut effects = String::new();
    for i in 0..h(O::TriggerGetEffectCount, t, &[]) {
        let e = effect_entry(h(O::TriggerGetEffectAt, t, &[i]) as usize);
        effects += &format!("{}{}:{}/{}", if i == 0 { "" } else { "," }, e.mDelay, e.mEffectIndex, e.mOperator);
    }
    let (name, text) = (ht(O::TriggerName, t, 0), ht(O::TriggerText, t, 0));
    with_trigger_fields(t, |f| {
        out.push(format!(
            "  trigger '{}' text='{}' on={} duration={} looping={} cinematic={} conditions={conditions} effects={effects}",
            name,
            text,
            f.mIsOn as i32,
            f.mConditionDuration,
            f.mIsLooping as i32,
            f.mIsInCinematic as i32
        ));
    });
}

/// The trigger tab's open object: the sub-screen's selection, then the scenario object's fields.
pub fn object_digest(out: &mut Vec<String>) {
    let (selection, has) = sub_selection(3); // kSETriggerScreenObject
    let o = h(O::SmGetObject, x::sm(), &[selection as i64 + 1]) as usize;
    out.push(format!("  object selection={selection} has={}", has as i32));
    if o == 0 {
        out.push("  object none".into());
        return;
    }
    let units: Vec<String> =
        (0..h(O::ObjectUnitCount, o, &[])).map(|i| (h(O::ObjectUnitAt, o, &[i]) as u32).to_string()).collect();
    let name = ht(O::ObjectName, o, 0);
    with_object_fields(o, |f| {
        out.push(format!(
            "  object '{}' map={} units={} count={},{} dynamic={} owner={} family={} class={} parent={} \
             checks={},{},{},{},{},{} area={} near={},{} attribute={},{},{},{} visible={} state={} selected={}",
            name,
            f.mIsSelectOnMap as i32,
            units.join(","),
            f.mMinCount,
            f.mMaxCount,
            f.mIsDynamic as i32,
            f.mOwner,
            f.mFamily,
            f.mClass,
            f.mParent,
            f.mInAreaCheck,
            f.mNearCheck,
            f.mHasAttributeCheck,
            f.mVisibleByCheck,
            f.mHasStateCheck,
            f.mSelectedByCheck,
            f.mArea,
            f.mNearMode,
            f.mNearObject,
            f.mAttribute,
            f.mAttributeMin,
            f.mAttributeMax,
            f.mIsAttributePercent as i32,
            f.mVisibleByPlayer,
            f.mState,
            f.mSelectedByPlayer
        ));
    });
}

/// The condition has trailing alignment padding. Emit only the sixteen numeric fields and six flags.
fn condition_numbers(f: &EeScenarioConditionFields) -> String {
    let words = [
        f.mType,
        f.mOperator,
        f.mDifficulty,
        f.mDiplomacy,
        f.mAttribute,
        f.mOtherAttribute,
        f.mTechnology as u32,
        f.mAmount,
        f.mObjectIndex,
        f.mPlayer,
        f.mOtherPlayer,
        f.mMinTime,
        f.mMaxTime,
        f.mHour,
        f.mTrigger,
        f.mID,
    ];
    let flags = [
        f.mIsTriggerOn,
        f.mHasTriggerFired,
        f.mUsesDifficulty,
        f.mUsesElapsedTime,
        f.mUsesHour,
        f.mUsesPlayerAttribute,
    ];
    let mut text = word_list(&words);
    text.push_str(" b");
    for flag in flags {
        text.push(if flag { '1' } else { '0' });
    }
    text
}

/// The effect digest includes twelve flags, packed four per little-endian word.
fn effect_numbers(f: &EeScenarioEffectFields) -> String {
    let [flags0, flags1, flags2] = [
        [f.mIsOn, f.mUsesTargetArea, f.mIsAttack, f.mUsesFavorites],
        [f.mIsAddTarget, f.mB18D, f.mIsClearText, f.mUsesLocationArea],
        [f.mUsesPercent, f.mIsAddTechnology, f.mUsesPlaceArea, f.mB193],
    ]
    .map(|group| u32::from_le_bytes(group.map(u8::from)));
    word_list(&[
        f.mPlayerAttribute,
        f.mDiplomacy,
        f.mULD0,
        f.mMessagePlayer,
        f.mNewOwner,
        f.mPlayer,
        f.mDiplomacyPlayer,
        f.mAIAction,
        f.mAIAttribute,
        f.mAIToggle,
        f.mMediaAction,
        f.mULF4,
        f.mPlayerAction,
        f.mTriggerState,
        f.mType,
        f.mObjectAction,
        f.mAttributeMode,
        f.mTechnology as u32,
        f.mFloatValue.to_bits(),
        f.mIntValue1 as u32,
        f.mIntValue2 as u32,
        f.mAttributePlayer as u32,
        f.mTargetArea,
        f.mTargetObject,
        f.mPlacedEffect,
        f.mPlaceArea,
        f.mPlaceObject,
        f.mDaylightHour,
        f.mCycleTime,
        f.mGameAction,
        f.mDuration,
        f.mTextObject,
        f.mAttribute,
        f.mAttributeAmount,
        f.mAttributeUnitType,
        f.mAttributeUnit,
        f.mObject,
        f.mStance,
        f.mTaskAction,
        f.mTaskArea,
        f.mTaskObject,
        f.mCivPoints,
        f.mPlayerAttributeMode,
        f.mPlayerAttributeAmount,
        f.mLocationArea,
        f.mLocationObject,
        f.mTrigger,
        f.mID,
        flags0,
        flags1,
        flags2,
    ])
}

/// Every condition: its numbers (EeScenarioConditionFields' words, then its six flags) and texts.
pub fn condition_state(out: &mut Vec<String>) {
    for (i, &c) in sm_list(L_CONDITIONS).iter().enumerate() {
        let f = with_condition_fields(c, |f| *f);
        let mut s = format!("  condition {} '{}' n", num(i as u32), ht(O::ConditionName, c, 0));
        s += &condition_numbers(&f);
        s += &format!(" text '{}' chat '{}'", ht(O::ConditionText, c, 0), ht(O::ConditionChatText, c, 0));
        out.push(s);
    }
}

/// Every effect: its numbers (EeScenarioEffectFields' words), texts and objects.
pub fn effect_state(out: &mut Vec<String>) {
    for (i, &e) in sm_list(L_EFFECTS).iter().enumerate() {
        let f = with_effect_fields(e, |f| *f);
        let mut s = format!("  effect {} '{}' n", num(i as u32), ht(O::EffectName, e, 0));
        s += &effect_numbers(&f);
        s += &format!(
            " new '{}' msg '{}' file '{}' desc '{}' text '{}' objects",
            ht(O::EffectNewName, e, 0),
            ht(O::EffectMessage, e, 0),
            ht(O::EffectFileName, e, 0),
            ht(O::EffectDescription, e, 0),
            ht(O::EffectText, e, 0)
        );
        for o in effect_objects(e) {
            s += &format!(" {}", num(o));
        }
        out.push(s);
    }
}

/// " %lx" per 32-bit word.
fn word_list(words: &[u32]) -> String {
    words.iter().map(|word| format!(" {word:x}")).collect()
}

/// The first `limit` bytes of `text`, cut back to a whole UTF-8 character.
pub fn head_of(text: &[u8], limit: usize) -> &[u8] {
    let mut n = text.len().min(limit);
    while n > 0 && n < text.len() && (text[n] & 0xC0) == 0x80 {
        n -= 1;
    }
    &text[..n]
}

/// Preserve the original 1024-byte fgets buffer. A newline counts toward
/// the 1023-byte payload, even when it occupies a separate read.
fn append_export_lines(out: &mut Vec<String>, text: &[u8]) {
    for line in text.split_inclusive(|&b| b == b'\n') {
        for chunk in line.chunks(1023) {
            let chunk = chunk.split(|&b| b == 0).next().unwrap_or_default();
            let end = chunk.iter().rposition(|&b| !matches!(b, b'\n' | b'\r')).map_or(0, |i| i + 1);
            out.push(format!("  | {}", String::from_utf8_lossy(&chunk[..end])));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scenario_numbers_preserve_signed_words_float_bits_and_flag_packing() {
        let c = EeScenarioConditionFields {
            mTechnology: -1,
            mID: 42,
            mIsTriggerOn: true,
            mUsesPlayerAttribute: true,
            ..Default::default()
        };
        assert_eq!(condition_numbers(&c), " 0 0 0 0 0 0 ffffffff 0 0 0 0 0 0 0 0 2a b100001");
        let e = EeScenarioEffectFields {
            mFloatValue: -0.0,
            mIntValue1: -2,
            mID: 42,
            mIsOn: true,
            mUsesFavorites: true,
            mB18D: true,
            mB193: true,
            ..Default::default()
        };
        let text = effect_numbers(&e);
        let words: Vec<_> = text.split_whitespace().collect();
        assert_eq!(words.len(), 51);
        assert_eq!(&words[18..20], ["80000000", "fffffffe"]);
        assert_eq!(&words[47..], ["2a", "1000001", "100", "1000000"]);
    }

    #[test]
    fn export_lines_preserve_fgets_boundaries_and_c_string_termination() {
        let mut out = Vec::new();
        append_export_lines(&mut out, b"");
        assert!(out.is_empty());
        append_export_lines(&mut out, b"one\r\n\nfoo\0ignored\nlast");
        assert_eq!(out, ["  | one", "  | ", "  | foo", "  | last"]);
        for n in [1022, 1023] {
            out.clear();
            let text = "x".repeat(n);
            append_export_lines(&mut out, format!("{text}\n").as_bytes());
            assert_eq!(out[0], format!("  | {text}"));
            if n == 1023 {
                assert_eq!(out[1..], ["  | "]);
            } else {
                assert_eq!(out.len(), 1);
            }
        }
    }

    #[test]
    fn effect_list_dump_tracks_visible_transfers_and_preserves_unresolved_targets() {
        let mut model = crate::screens::editor_form::EditorModel::default();
        let group = &mut model.trigger_draft.military;
        group.load(vec![vec![], b"Base".to_vec(), b"Tower".to_vec(), b"Camp".to_vec()], vec![2, 99]);
        let dump = |model: &crate::screens::editor_form::EditorModel| {
            let mut out = Vec::new();
            trigger_controls(model, false, &mut out);
            out.into_iter().filter(|line| line.starts_with("  list")).collect::<Vec<_>>()
        };
        assert_eq!(dump(&model), ["  list0 mode=0 lines=2 'Base', 'Camp'", "  list1 mode=0 lines=1 'Tower'"]);
        model.trigger_draft.military.visible = true;
        model.trigger_draft.military.move_line(0, 1);
        assert_eq!(dump(&model), ["  list0 mode=1 lines=1 'Base'", "  list1 mode=1 lines=2 'Tower', 'Camp'"]);
        assert_eq!(model.trigger_draft.military.added, [2, 3, 99]);
        model.trigger_draft.military.move_line(1, 0);
        assert_eq!(dump(&model), ["  list0 mode=1 lines=2 'Base', 'Tower'", "  list1 mode=1 lines=1 'Camp'"]);
    }

    #[test]
    fn unit_controls_reflect_the_active_editor_filters() {
        use crate::screens::editor_unit::{UnitFilter, UnitPalette};
        let mut m = crate::screens::editor_form::EditorModel { unit_start: Some(55), ..Default::default() };
        assert!(unit_control(56, "6d", &m).unwrap().contains("g=6d r=0,30,139,49 m=1 bg=0.4,0,0,0 b=0 h=0 k=0"));
        UnitFilter::World.select(&mut m.unit_filters);
        UnitFilter::SORTS[1].select(&mut m.unit_filters);
        m.unit_palette = UnitPalette::Naval;
        for (slot, checked) in [(56, 1), (57, 0), (59, 0), (61, 1), (66, 0), (67, 1), (68, 0)] {
            assert!(unit_control(slot, "6", &m).unwrap().contains(&format!(" k={checked} ")));
        }
        assert!(unit_control(65, "6", &m).unwrap().contains("EEUIFSELBUnitList id=0x3f1"));
        assert!(unit_control(71, "6", &m).unwrap().contains("EEUIFSEBRotation id=0x3f5"));
        assert!(unit_control(74, "6d", &m).unwrap().contains("EEUICPortrait id=0x41a ix=74 g=6d r=6,619,36,649 m=0"));
        assert!(unit_control(95, "6", &m).unwrap().contains("r=175,714,222,730 m=0"));
        assert!(unit_control(96, "6", &m).unwrap().contains("id=0x430"));
        assert_eq!(unit_control(97, "6", &m), None);
    }

    #[test]
    fn chunk_lines() {
        assert_eq!(chunk_text(5, 0, b"x"), "5 result=0 (differs by run)");
        assert_eq!(chunk_text(2, 0, b""), "2 result=0 bytes=0 14650fb0739d0383");
        assert!(chunk_by_run(12) && !chunk_by_run(2));
    }

    #[test]
    fn formats() {
        assert_eq!(g(0.5), "0.5");
        assert_eq!(rect_text([0.0, 1.5, 100.0, 2.0]), "0,1.5,100,2");
        assert_eq!(colour([1.0, 0.25, 0.0]), "1,0.25,0");
        assert_eq!(f6(1.5), "1.500000");
        assert_eq!(strip_class("class UIButton".into()), "UIButton");
        assert_eq!(strip_class("UIButton".into()), "UIButton");
        assert_eq!(word_list(&[1, u32::MAX]), " 1 ffffffff");
    }

    #[test]
    fn heads_and_files() {
        assert_eq!(head_of("ab\u{fc}".as_bytes(), 3), b"ab");
        assert_eq!(head_of(b"abc", 60), b"abc");
        let long = text_file_content(4);
        assert!(long.starts_with(b"{2_History}\n") && long.ends_with(b"\n\n"));
        assert_eq!(long.len(), 12 + 601 + 511 + 27 + 509 + 5 + 10 + 513);
        assert!(text_file_content(3).is_empty());
        assert!(text_file_content(0).ends_with(b"Bob \xc3\xbc}\n"));
    }
}
