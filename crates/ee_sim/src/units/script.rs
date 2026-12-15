//! The unit AI scripts whole in Rust (RUST_PLAN R5b.4, the twentieth round): `Unit AI Scripts\<name>.tai` parsed into
//! actions (states) whose triggers name the next action, the action and trigger name tables, the scripts' cache
//! (`EEUnitAction.cpp` 0x22a509..0x22d95f: `EEGetScriptToken`, `EEStripScript`, `RegisterAll` for both tables,
//! `GetActionID`/`GetTriggerID` and the names, `EELoadScript`, `AddTrigger`, `Link`, `GetScript`, `DeleteScripts`).
//!
//! Scripts own boxed actions at stable addresses until teardown. A command handle
//! identifies an action, not a pointer to a standalone action number. The caller
//! provides the archive-aware script source.
//!
//! The parser is the original's, byte for byte: the comment strip and blank folding, the quote-aware tokens, the
//! `anyof(`/`allof(` lists re-read with `", "` after rewinding the cursor, the `true(`/`false(` names cut as
//! `UString::Copy` cut them (start after the parenthesis, `length - 6` characters, ending at the token's end), the
//! includes' names (`#include("X.tai")`: from the 11th character, `length - 16` characters), a `remove()` token
//! ignored, a single-event trigger replacing (or, with no actions, removing) the action's trigger on that event. The
//! name tables keep the first registration of a name and of an id (`std::map::insert`): two triggers share 12007.

use std::collections::BTreeMap;

use crate::units::ai::EeUnitsTrigger;

include!("script_names.rs");

/// `kActionIdle`
const ACTION_IDLE: i32 = 5000;

/// The action id of a name (0 unknown): the first registration.
pub fn action_id(name: &[u8]) -> i32 {
    lookup_id(&ACTION_NAMES, name)
}

/// The trigger id of a name (0 unknown).
pub fn trigger_id(name: &[u8]) -> i32 {
    lookup_id(&TRIGGER_NAMES, name)
}

fn lookup_id(table: &[(&[u8], u32)], name: &[u8]) -> i32 {
    table.iter().find(|(n, _)| &n[..n.len() - 1] == name).map_or(0, |(_, v)| *v as i32)
}

/// The NUL-terminated name of an action id ("" unknown).
pub fn action_name(id: u32) -> &'static [u8] {
    ACTION_NAMES.iter().find(|(_, v)| *v == id).map_or(b"\0", |(n, _)| n)
}

/// One trigger: its events (all of or any of them), the actions it names (resolved by the link).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Trigger {
    pub conditions: Vec<i64>,
    pub any_of: bool,
    pub all_of: bool,
    pub true_id: i32,
    pub false_id: i32,
    pub true_action: u64,
    pub false_action: u64,
}

/// The SendParatrooperPlaneOffMap instruction. The script supplies the
/// ownership transfer because it can grant upgrades to a new owner, including
/// for passengers. Only the departing plane's action needs this operation.
#[derive(Clone, Copy, Debug)]
pub struct AircraftDeparture {
    pub distance: f32,
    pub flight_time_ms: i64,
    pub transfer_to_neutral: fn(u64) -> u64,
}

/// A script action and its triggers. No external layout is required.
#[derive(Debug)]
pub struct Action {
    pub kind: u32,
    pub triggers: Vec<Trigger>,
    departure: Option<Box<AircraftDeparture>>,
}

impl Action {
    pub fn new(kind: u32) -> Self {
        Self { kind, triggers: Vec::new(), departure: None }
    }
}
fn new_action(kind: i32) -> Box<Action> {
    Box::new(Action::new(kind as u32))
}

/// A script: its actions by id.
#[derive(Debug, Default)]
pub struct Script {
    pub actions: BTreeMap<i32, Box<Action>>,
}

#[derive(Debug, Default)]
pub(crate) struct Scripts {
    by_name: BTreeMap<Vec<u8>, Box<Script>>,
    by_action: BTreeMap<u64, (Vec<u8>, i32)>,
}

/// `EEStripScript`: the comments (a slash to the line's end) out, white space folded into single blanks (none
/// leading), a comma before the closing bracket of each `anyof(`/`allof(` list.
pub fn strip(text: &[u8]) -> Vec<u8> {
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    let text = &text[..end];
    let mut out = Vec::with_capacity(text.len());
    let (mut comment, mut blank, mut in_list) = (false, false, false);
    let mut i = 0;
    while i < text.len() {
        let c = text[i];
        if comment {
            if c == b'\n' {
                comment = false;
            }
            i += 1;
        } else if c == b'/' {
            comment = true;
            i += 1;
        } else if c == b'\r' || c == b'\n' || c == b' ' || c == b'\t' {
            if !blank && !out.is_empty() {
                out.push(b' ');
                blank = true;
            }
            i += 1;
        } else {
            if text[i..].starts_with(b"anyof(") || text[i..].starts_with(b"allof(") {
                in_list = true;
            }
            if c == b')' && in_list {
                out.push(b',');
                in_list = false;
            }
            out.push(c);
            i += 1;
            blank = false;
        }
    }
    out
}

/// `EEGetScriptToken`: the next token up to one of the delimiters outside quotes (the delimiter consumed); `None` at
/// the text's end with an empty token.
pub fn token(delimiters: &[u8], text: &[u8], cursor: &mut usize) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut quoted = false;
    while *cursor < text.len() && text[*cursor] != 0 {
        let c = text[*cursor];
        if delimiters.contains(&c) && !quoted {
            *cursor += 1;
            break;
        }
        if c == b'"' {
            quoted = !quoted;
        }
        out.push(c);
        *cursor += 1;
    }
    (!out.is_empty()).then_some(out)
}

/// `UString::Find`: the first position of `needle`, else the length.
fn find(hay: &[u8], needle: &[u8]) -> usize {
    if needle.len() > hay.len() {
        return hay.len();
    }
    (0..=hay.len() - needle.len()).find(|&i| hay[i..].starts_with(needle)).unwrap_or(hay.len())
}

/// `UString::Copy(token, start, count, 0, false)` as the parser uses it: from `start`, `count` characters (a
/// negative count wraps), ending at the token's end.
fn cut(token: &[u8], start: usize, count: isize) -> Vec<u8> {
    if start > token.len() {
        return Vec::new();
    }
    let end = if count < 0 { token.len() } else { (start + count as usize).min(token.len()) };
    token[start..end.max(start)].to_vec()
}

/// `EEUnitAction::AddTrigger`: a single-event any-of trigger replaces the action's triggers on that one event (or,
/// with no actions, removes them); otherwise it is appended.
pub fn add_trigger(triggers: &mut Vec<Trigger>, t: Trigger) {
    let mut replaced = false;
    if t.any_of && t.conditions.len() == 1 {
        let mut i = 0;
        while i < triggers.len() {
            let e = &triggers[i];
            if !e.any_of || e.conditions.len() != 1 || e.conditions[0] != t.conditions[0] {
                i += 1;
                continue;
            }
            replaced = true;
            if t.true_id == 0 && t.false_id == 0 {
                triggers.remove(i);
            } else {
                triggers[i] = t.clone();
                i += 1;
            }
        }
    }
    if !replaced {
        triggers.push(t);
    }
}

/// Where the parser gets a script's text.
pub trait ScriptSource {
    /// Bind only a departure instruction found in the fully linked script.
    fn departure(&self) -> AircraftDeparture;

    /// the bytes of `Unit AI Scripts\<name>.tai`, `None` when it is missing or does not open
    fn read(&mut self, name: &[u8]) -> Option<Vec<u8>>;
}

fn action_addr(a: &Action) -> u64 {
    std::ptr::from_ref(a) as u64
}

fn ensure_action(script: &mut Script, id: i32) {
    script.actions.entry(id).or_insert_with(|| new_action(id));
}

/// `EELoadScript`: the file's actions and triggers into the script (the includes first where they stand).
pub fn load(name: &[u8], script: &mut Script, source: &mut (impl ScriptSource + ?Sized)) {
    let Some(bytes) = source.read(name) else { return };
    let text = strip(&bytes);
    let mut cursor = 0usize;
    let mut delimiters: &[u8] = b" ";
    let mut state = 0;
    let mut pending: Vec<u8> = Vec::new();
    let mut current_action = 0i32;
    let mut trigger = Trigger::default();
    let mut include: Vec<u8> = Vec::new();
    let mut action_name: Vec<u8> = Vec::new();
    loop {
        let t = if !pending.is_empty() {
            std::mem::take(&mut pending)
        } else {
            match token(delimiters, &text, &mut cursor) {
                Some(t) => t,
                None => break,
            }
        };
        match state {
            0 => {
                if find(&t, b"#include(") < t.len() {
                    if 10 <= t.len() + 1 {
                        include = cut(&t, 10, t.len() as isize - 16);
                    }
                    load(&include, script, source);
                } else {
                    current_action = action_id(&t);
                    ensure_action(script, current_action);
                    state = 1;
                }
            }
            1 => {
                if t[0] == b'{' {
                    trigger = Trigger { any_of: true, ..Default::default() };
                    state = 2;
                }
            }
            2 => {
                trigger.any_of = find(&t, b"anyof(") < t.len();
                trigger.all_of = find(&t, b"allof(") < t.len();
                if !trigger.any_of && !trigger.all_of {
                    trigger.any_of = true;
                    trigger.conditions.push(i64::from(trigger_id(&t)));
                    state = 4;
                } else {
                    delimiters = b", ";
                    cursor = cursor.wrapping_sub(t.len() - 5);
                    state = 3;
                }
            }
            3 => {
                if t[0] == b')' {
                    delimiters = b" ";
                    state = 4;
                } else {
                    trigger.conditions.push(i64::from(trigger_id(&t)));
                }
            }
            _ => {
                let at = find(&t, b"true(");
                if at < t.len() {
                    action_name = cut(&t, at + 5, t.len() as isize - 6);
                    trigger.true_id = action_id(&action_name);
                } else {
                    let at = find(&t, b"false(");
                    if at < t.len() {
                        action_name = cut(&t, at + 6, t.len() as isize - 7);
                        trigger.false_id = action_id(&action_name);
                    } else if find(&t, b"remove()") >= t.len() {
                        if let Some(act) = script.actions.get_mut(&current_action) {
                            add_trigger(&mut act.triggers, std::mem::take(&mut trigger));
                        }
                        if t[0] == b'}' {
                            state = 0;
                        } else {
                            trigger = Trigger { any_of: true, ..Default::default() };
                            pending = t;
                            state = 2;
                        }
                    }
                }
            }
        }
    }
    let _ = action_name;
}

/// `EEUnitAction::Link` over the script: every trigger's actions resolved, an empty action made for one missing.
pub fn link(script: &mut Script) {
    let mut needed = Vec::new();
    for act in script.actions.values() {
        for t in &act.triggers {
            if t.true_id != 0 {
                needed.push(t.true_id);
            }
            if t.false_id != 0 {
                needed.push(t.false_id);
            }
        }
    }
    for id in needed {
        ensure_action(script, id);
    }
    let addrs: BTreeMap<i32, u64> = script.actions.iter().map(|(&id, a)| (id, action_addr(a))).collect();
    for act in script.actions.values_mut() {
        for t in &mut act.triggers {
            if t.true_id != 0 {
                t.true_action = addrs[&t.true_id];
            }
            if t.false_id != 0 {
                t.false_action = addrs[&t.false_id];
            }
        }
    }
}

/// File reads, linking and departure callbacks run outside the class owner.
pub(super) fn prepare_script(name: &[u8], source: &mut (impl ScriptSource + ?Sized)) -> Box<Script> {
    let mut script = Box::new(Script::default());
    load(name, &mut script, source);
    link(&mut script);
    let depart = crate::unit_ids::EEUnitActionID::kActionSendParatrooperPlaneOffMap as i32;
    if let Some(action) = script.actions.get_mut(&depart) {
        action.departure = Some(Box::new(source.departure()));
    }
    script.actions.entry(ACTION_IDLE).or_insert_with(|| new_action(ACTION_IDLE));
    script
}

impl Scripts {
    /// A cache miss lets the caller release the world for file access. A
    /// recursive load can register the name first, so keep its action index.
    pub(super) fn get_or_publish(&mut self, name: &[u8], loaded: Option<Box<Script>>) -> Option<&Script> {
        let Some(script) = loaded else {
            return self.by_name.get(name).map(Box::as_ref);
        };
        let entry = self.by_name.entry(name.to_vec()).or_insert_with(|| {
            for (&id, act) in &script.actions {
                self.by_action.insert(action_addr(act), (name.to_vec(), id));
            }
            script
        });
        Some(entry)
    }
}

#[cfg(test)]
pub(super) fn get_script(name: &[u8], source: &mut (impl ScriptSource + ?Sized)) -> u64 {
    let publish = |loaded| {
        crate::world::game_hooks::with_world_mut(|w| {
            Some(std::ptr::from_ref(w.scripts.get_or_publish(name, loaded)?) as u64)
        })
    };
    publish(None).unwrap_or_else(|| publish(Some(prepare_script(name, source))).unwrap())
}

/// Read the script of a class already resolved in this world.
pub fn class_action(world: &crate::World, class: &crate::world::UnitClass, id: i32) -> u64 {
    find_action_in(&world.scripts, class.links.mAIScript.raw() as u64, id)
}

#[cfg(test)]
pub(super) fn find_action(script: u64, id: i32) -> u64 {
    crate::world::game_hooks::with_world(|w| find_action_in(&w.scripts, script, id))
}

fn find_action_in(scripts: &Scripts, script: u64, id: i32) -> u64 {
    if script == 0 {
        return 0;
    }
    scripts
        .by_name
        .values()
        .find(|s| std::ptr::from_ref(s.as_ref()) as u64 == script)
        .and_then(|s| s.actions.get(&id))
        .map_or(0, |a| action_addr(a))
}

/// The kind (`mType`) of a registered action handle (`None` for 0 or unknown), using a borrowed [`Scripts`].
pub(crate) fn action_kind_in(scripts: &Scripts, action: u64) -> Option<u32> {
    if action == 0 {
        return None;
    }
    scripts.by_action.get(&action).map(|(_, id)| *id as u32)
}

/// The registered action, distinguishing an unknown command from action zero.
pub fn registered_command(world: &crate::World, command: Option<crate::ids::ActionHandle>) -> Option<u32> {
    action_kind_in(&world.scripts, crate::ids::ActionHandle::opt_u64(command))
}

/// Resolve an optional unit command while its owning world is already borrowed.
pub fn command_kind(world: &crate::World, command: Option<crate::ids::ActionHandle>) -> u32 {
    registered_command(world, command).unwrap_or(0)
}

/// Copy the instruction while the command is registered. The transfer runs
/// outside the world borrow and can therefore replace the unit and its command.
pub(crate) fn departure(scripts: &Scripts, action: u64) -> Option<AircraftDeparture> {
    let (name, id) = scripts.by_action.get(&action)?;
    scripts.by_name.get(name)?.actions.get(id)?.departure.as_deref().copied()
}

/// Copy just one trigger. Evaluating its conditions can run arbitrary game code,
/// so the next trigger must be looked up again after those callbacks.
pub fn trigger_view(world: &crate::World, action: u64, index: u32) -> Option<(EeUnitsTrigger, Vec<i64>)> {
    let scripts = &world.scripts;
    let (name, id) = scripts.by_action.get(&action)?;
    let a = scripts.by_name.get(name)?.actions.get(id)?;
    let t = a.triggers.get(index as usize)?;
    let view = EeUnitsTrigger {
        conditions: std::ptr::null(),
        count: t.conditions.len() as u32,
        all_of: u8::from(t.all_of),
        any_of: u8::from(t.any_of),
        true_id: i64::from(t.true_id),
        false_id: i64::from(t.false_id),
        true_action: t.true_action,
        false_action: t.false_action,
    };
    Some((view, t.conditions.clone()))
}

/// `EEUnitAction::DeleteScripts`: every script and its actions freed.
pub(crate) fn delete_all(scripts: &mut Scripts) {
    scripts.by_name.clear();
    scripts.by_action.clear();
}

/// One script lookup owns its file until close, including on failed opens.
pub trait ScriptFile {
    fn find(&mut self, path: &[u8]) -> bool;
    fn open(&mut self) -> bool;
    fn length(&self) -> u32;
    fn read_bytes(&mut self, bytes: &mut [u8]);
    fn close(&mut self);
}

pub fn read_script(file: &mut impl ScriptFile, name: &[u8]) -> Option<Vec<u8>> {
    let mut path = b"Unit AI Scripts\\".to_vec();
    path.extend_from_slice(name);
    path.extend_from_slice(b".tai");
    let bytes = if file.find(&path) && file.open() {
        let mut bytes = vec![0; file.length() as usize];
        file.read_bytes(&mut bytes);
        Some(bytes)
    } else {
        None
    };
    file.close();
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Files(Vec<(&'static str, &'static str)>);

    impl ScriptSource for Files {
        fn departure(&self) -> AircraftDeparture {
            AircraftDeparture { distance: 120., flight_time_ms: 800, transfer_to_neutral: |unit| unit + 17 }
        }

        fn read(&mut self, name: &[u8]) -> Option<Vec<u8>> {
            self.0.iter().find(|(n, _)| n.as_bytes() == name).map(|(_, t)| t.as_bytes().to_vec())
        }
    }

    fn script_action_kind(script: &Script, action: u64) -> u32 {
        script.actions.values().find(|a| action_addr(a) == action).map_or(0, |a| a.kind)
    }

    fn triggers(script: &Script, id: i32) -> Vec<Trigger> {
        script.actions[&id].triggers.clone()
    }

    fn free(script: Script) {
        drop(script);
    }

    #[test]
    fn the_name_tables_keep_the_first_registration() {
        assert_eq!(action_id(b"Idle"), 5000);
        assert_eq!(action_id(b"MoveToRepairSite"), 8017);
        assert_eq!(action_id(b"NoSuchAction"), 0);
        assert_eq!(trigger_id(b"BuildingDestroyed"), 2001);
        assert_eq!(action_name(5000), b"Idle\0");
        assert_eq!(action_name(123_456), b"\0");
        // two triggers share 12007: the first registered keeps the id's name
        assert_eq!(trigger_id(b"GarrisonUpgrade"), 12007);
        assert_eq!(trigger_id(b"LoadableUnitLoaded"), 12007);
        let first = TRIGGER_NAMES.iter().find(|(_, v)| *v == 12007).unwrap().0;
        assert_eq!(first, b"GarrisonUpgrade\0");
    }

    #[test]
    fn every_name_is_a_header_enumerator_comment() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
        let text = String::from_utf8_lossy(&std::fs::read(root.join("unit_ids.rs")).expect("unit_ids.rs")).into_owned();
        for (name, id) in ACTION_NAMES.iter().chain(TRIGGER_NAMES.iter()) {
            let n = std::str::from_utf8(&name[..name.len() - 1]).unwrap();
            assert!(text.contains(&format!("Register(\"{n}\", {id})")), "{n} {id}");
        }
    }

    #[test]
    fn strip_and_tokens() {
        let t = strip(b"// head\n\tA\r\n{\n  anyof(X,  Y) true(B) // c\n}\n");
        assert_eq!(t, b"A { anyof(X, Y,) true(B) } ");
        let mut c = 0;
        assert_eq!(token(b" ", b"#include(\"a b.tai\") X", &mut c).unwrap(), b"#include(\"a b.tai\")");
        assert_eq!(token(b" ", b"#include(\"a b.tai\") X", &mut c).unwrap(), b"X");
        assert_eq!(token(b" ", b"#include(\"a b.tai\") X", &mut c), None);
        assert_eq!(cut(b"true(Idle)", 5, 4), b"Idle");
        // a token that does not start with the keyword: the cut runs to the token's end
        assert_eq!(cut(b"xtrue(Idle)", 6, 5), b"Idle)");
    }

    #[test]
    fn a_script_with_includes_lists_replacements_and_removals() {
        let mut files = Files(vec![
            (
                "main",
                "#include(\"base.tai\")\nIdle\n{\n  allof(BuildingDestroyed,AlwaysTrue) true(MoveToRepairSite)\n  \
                 AlwaysTrue false(RepairBuilding)\n}\nRepairBuilding\n{\n  BuildingDestroyed remove()\n  \
                 BuildingRepaired\n}\n",
            ),
            ("base", "RepairBuilding\n{\n  BuildingDestroyed true(Idle)\n  BuildingRepaired true(Idle) \n}\n"),
        ]);
        let mut s = Script::default();
        load(b"main", &mut s, &mut files);
        link(&mut s);
        assert_eq!(s.actions.keys().copied().collect::<Vec<_>>(), [4002, 5000, 8017]);
        let idle = triggers(&s, 5000);
        assert_eq!(idle.len(), 2);
        assert!(idle[0].all_of && !idle[0].any_of);
        assert_eq!(idle[0].conditions, [2001, i64::from(trigger_id(b"AlwaysTrue"))]);
        assert_eq!((idle[0].true_id, script_action_kind(&s, idle[0].true_action)), (8017, 8017));
        assert_eq!((idle[1].false_id, script_action_kind(&s, idle[1].false_action)), (4002, 4002));
        // the include's BuildingDestroyed trigger: "remove()" is skipped, so the next trigger closes it with no
        // actions and removes it; BuildingRepaired with no actions removes the include's too
        let repair = triggers(&s, 4002);
        assert!(repair.is_empty(), "{repair:?}");
        // the made action (MoveToRepairSite) has no triggers
        assert!(triggers(&s, 8017).is_empty());
        free(s);
    }

    #[test]
    fn a_single_event_trigger_replaces_the_one_before() {
        let one = |c: i64, t: i32| Trigger { conditions: vec![c], any_of: true, true_id: t, ..Default::default() };
        let mut v =
            vec![one(1, 10), Trigger { conditions: vec![1, 2], any_of: true, ..Default::default() }, one(1, 11)];
        add_trigger(&mut v, one(1, 12));
        assert_eq!(v.iter().map(|t| t.true_id).collect::<Vec<_>>(), [12, 0, 12]);
        add_trigger(&mut v, one(1, 0));
        assert_eq!(v.len(), 1);
        add_trigger(&mut v, one(3, 0));
        assert_eq!(v.len(), 2);
    }

    #[test]
    fn only_the_linked_departure_action_owns_the_transfer() {
        let name = b"linked departure";
        let mut files = Files(vec![("linked departure", "Idle\n{\n AlwaysTrue true(SendParatrooperPlaneOffMap)\n}\n")]);
        let script = get_script(name, &mut files);
        let idle = find_action(script, ACTION_IDLE);
        let depart = find_action(script, 1023);
        let instruction = crate::world::game_hooks::with_world(|world| {
            assert!(departure(&world.scripts, idle).is_none());
            assert!(departure(&world.scripts, 0).is_none());
            assert_eq!(trigger_view(world, idle, 0).unwrap().0.true_action, depart);
            departure(&world.scripts, depart).unwrap()
        });
        assert_eq!(instruction.distance, 120.);
        assert_eq!(instruction.flight_time_ms, 800);
        assert_eq!((instruction.transfer_to_neutral)(8), 25);
    }

    #[test]
    fn publishing_after_a_recursive_load_keeps_the_original_indexes() {
        let mut scripts = Scripts::default();
        let name = b"recursive script";
        let first = prepare_script(name, &mut Files(vec![]));
        let second = prepare_script(name, &mut Files(vec![("recursive script", "GetNextPatrolPoint\n{\n}\n")]));
        let registered = std::ptr::from_ref(scripts.get_or_publish(name, Some(first)).unwrap());
        assert_eq!(std::ptr::from_ref(scripts.get_or_publish(name, Some(second)).unwrap()), registered);
        assert_eq!(scripts.by_action.len(), 1);
        assert_ne!(find_action_in(&scripts, registered as u64, ACTION_IDLE), 0);
    }

    #[test]
    fn class_script_is_resolved_only_in_the_supplied_world() {
        use crate::world::unit_class_fields::AiScriptHandle;
        let mut owner = crate::World::new();
        let mut class = crate::world::UnitClass::new();
        assert_eq!(class_action(&owner, &class, ACTION_IDLE), 0);
        let name = b"world-owned action";
        let script = owner.scripts.get_or_publish(name, Some(prepare_script(name, &mut Files(vec![])))).unwrap();
        class.links.mAIScript = AiScriptHandle::from_raw(std::ptr::from_ref(script) as usize);
        let idle = action_addr(&script.actions[&ACTION_IDLE]);
        assert_eq!(class_action(&owner, &class, ACTION_IDLE), idle);
        assert_eq!(class_action(&crate::World::new(), &class, ACTION_IDLE), 0);
    }

    #[test]
    fn release_drops_both_script_indexes() {
        let mut scripts = Scripts::default();
        let name = b"worker".to_vec();
        let mut script = Box::new(Script::default());
        ensure_action(&mut script, ACTION_IDLE);
        let handle = std::ptr::from_ref(script.as_ref()) as u64;
        let action = action_addr(&script.actions[&ACTION_IDLE]);
        scripts.by_action.insert(action, (name.clone(), ACTION_IDLE));
        scripts.by_name.insert(name, script);
        assert_eq!(find_action_in(&scripts, handle, ACTION_IDLE), action);
        delete_all(&mut scripts);
        assert_eq!(find_action_in(&scripts, handle, ACTION_IDLE), 0);
        assert_eq!(action_kind_in(&scripts, action), None);
    }

    #[test]
    fn the_cache_the_idle_action_and_the_lookup() {
        let mut files = Files(vec![("cached test script", "Idle\n{\n  AlwaysTrue true(Idle)\n}\n")]);
        let h = get_script(b"cached test script", &mut files);
        assert_eq!(get_script(b"cached test script", &mut Files(vec![])), h);
        let idle = find_action(h, 5000);
        crate::world::game_hooks::with_world(|world| {
            assert_eq!(registered_command(world, crate::ids::ActionHandle::from_u64(idle)), Some(5000));
            assert_eq!(registered_command(world, None), None);
            assert_eq!(registered_command(world, crate::ids::ActionHandle::from_u64(1)), None);
            assert_eq!(command_kind(world, crate::ids::ActionHandle::from_u64(idle)), 5000);
            assert_eq!(command_kind(world, None), 0);
            let (view, ids) = trigger_view(world, idle, 0).unwrap();
            assert_eq!((view.true_action, view.any_of, ids.len()), (idle, 1, 1));
            assert!(trigger_view(world, idle, 1).is_none());
        });
        assert_eq!(find_action(h, 1), 0);
        // a missing file: only the idle action
        let empty = get_script(b"no such script", &mut Files(vec![]));
        assert_ne!(find_action(empty, 5000), 0);
    }
}

#[cfg(test)]
mod file_tests {
    use super::*;

    #[derive(Default)]
    struct File {
        found: bool,
        opens: bool,
        log: Vec<&'static str>,
    }
    impl ScriptFile for File {
        fn find(&mut self, path: &[u8]) -> bool {
            assert_eq!(path, br"Unit AI Scripts\Citizen.tai");
            self.log.push("find");
            self.found
        }
        fn open(&mut self) -> bool {
            self.log.push("open");
            self.opens
        }
        fn length(&self) -> u32 {
            4
        }
        fn read_bytes(&mut self, bytes: &mut [u8]) {
            self.log.push("read");
            bytes.copy_from_slice(b"abcd");
        }
        fn close(&mut self) {
            self.log.push("close");
        }
    }

    #[test]
    fn a_found_file_is_read_whole_then_closed() {
        let mut file = File { found: true, opens: true, ..File::default() };
        assert_eq!(read_script(&mut file, b"Citizen").as_deref(), Some(&b"abcd"[..]));
        assert_eq!(file.log, ["find", "open", "read", "close"]);
    }

    #[test]
    fn a_file_that_does_not_open_is_none_but_still_closed() {
        let mut file = File { found: true, ..File::default() };
        assert_eq!(read_script(&mut file, b"Citizen"), None);
        assert_eq!(file.log, ["find", "open", "close"]);
        let mut file = File::default();
        assert_eq!(read_script(&mut file, b"Citizen"), None);
        assert_eq!(file.log, ["find", "close"]);
    }
}
