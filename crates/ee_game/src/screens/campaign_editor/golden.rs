//! The campaign editor against the real C++: a scratch driver (`build/sc12/ce_driver.cpp`) ran the unmodified
//! `EEUIECampaignEditorEvents.cpp` over fakes of form 24's controls (edit boxes, labels, list boxes with the toolkit's
//! selection rules, the background file combo box; each control's class drawn per case behind a type-checking
//! `dynamic_cast`), its entity groups, the editor's model (`EECampaignEditorBehavior`: every call printed, its answers
//! drawn), the strings, `EETranslateString`, the manager's messages and questions and the posted events: 2,000 cases of
//! the form's 14 events, the questions' answers (yes or no to a pending question), the messages' closes and the posted
//! saves' runs (`golden_campaign_editor.txt`, seed 5: one that reaches every answer). The replay draws each case's
//! state with the driver's generator, runs [`dispatch`] over a host that prints what the driver's fakes print for each
//! host call, and compares every line. The driver relinked over `EEScreens.cpp` and this crate prints the same file,
//! and the same on seeds 1-4 (2-4 at ten times the size).

use std::collections::BTreeMap;

use super::*;
use crate::iced_ui::nav::Model;
use ee_base::plat_core::utf8;

const GOLDEN: &[u8] = include_bytes!("../golden_campaign_editor.txt");

const TEXTS: [&str; 8] = ["", "Rome", "Campaign One", "\u{c9}gypte", "abc", "ABC", "x y", "rome.JPG"];
const IMAGES: [&str; 6] = ["a.jpg", "B.JPG", "Rome.jpg", "\u{e9}t\u{e9}.jpg", "rome.JPG", "S1"];
const SCENARIOS: [&str; 6] = ["Scen1", "Scen2", "Atlantis", "\u{c9}cosse", "", "rome.jpg"];
const EDITS: [u32; 6] = [2, 3, 7, 11, 35, 47];
const LABELS: [u32; 5] = [25, 26, 27, 45, 48];
const LISTS: [u32; 4] = [10, 14, 15, 40];
const COMBO_LIST: u32 = 50;
const SETTERS: [&str; 7] = [
    "SetName",
    "SetAuthorName",
    "SetAuthorEmail",
    "SetBackgroundImage",
    "SetRequiredCiv",
    "SetDescription",
    "SetPassword",
];
const GETTERS: [&str; 6] = ["m.name", "m.author", "m.email", "m.background", "m.civ", "m.description"];

#[derive(Default, Clone)]
struct List {
    data: Vec<Vec<u8>>,
    has: bool,
    sel: u32,
}

#[derive(Default)]
struct Driver {
    seed: u32,
    out: Vec<Vec<u8>>,
    types: [Vec<u32>; 4],
    edits: BTreeMap<u32, Vec<Vec<u8>>>,
    lists: BTreeMap<u32, List>,
    combo: u32,
    extensions: Vec<Vec<u8>>,
    images: Vec<Vec<u8>>,
    answers: BTreeMap<&'static str, bool>,
    new_answer: u32,
    fields: [Vec<u8>; 6],
    model: [Vec<Vec<u8>>; 4],
    error: Vec<u8>,
    entered: bool,
    password: Vec<u8>,
    last_error: Vec<u8>,
    list_ok: bool,
    translated: Vec<u8>,
    questions: Vec<(u32, Option<u32>)>,
    messages: Vec<bool>,
    posted: Vec<u32>,
    /// the screen's model, taking each control call as the fakes take it
    shadow: Model,
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}
fn quoted(items: &[Vec<u8>], sep: &[u8]) -> Vec<u8> {
    items.iter().flat_map(|s| cat(&[sep, b"'", s, b"'"])).collect()
}

impl Driver {
    fn below(&mut self, n: u32) -> u32 {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        (self.seed >> 8) % n
    }
    fn draw(&mut self, pool: &[&str]) -> Vec<u8> {
        pool[self.below(pool.len() as u32) as usize].as_bytes().to_vec()
    }
    fn line(&mut self, text: &[u8]) {
        self.out.push(cat(&[b"  ", text]));
    }
    fn says(&mut self, text: String) {
        self.line(text.as_bytes());
    }
    fn list(&mut self, control: u32) -> &mut List {
        self.lists.entry(control).or_default()
    }
    fn field(&mut self, which: u32) -> Vec<u8> {
        if which == EE_SCREENS_CE_FIELD_PASSWORD {
            return self.password.clone();
        }
        self.says(GETTERS[which as usize].to_string());
        self.fields[which as usize].clone()
    }
    fn create_entries(&mut self) {
        let ext = quoted(&self.extensions, b" ");
        self.line(&cat(&[b"createentries 44 1 ext", &ext]));
        let images = self.images.clone();
        self.list(COMBO_LIST).data = images;
    }
    fn none_line(&mut self) {
        let list = &mut self.lists.entry(COMBO_LIST).or_default().data;
        list.insert(0, b"S20009".to_vec());
        self.line(b"comboinsert 44 'S20009' 0");
        self.line(b"combosel 44 0");
        self.combo = 0;
    }
    fn draw_list(&mut self, control: u32, pool: &[&str]) {
        let n = self.below(5);
        let mut data = Vec::new();
        for _ in 0..n {
            data.push(self.draw(pool));
        }
        let mut has = self.below(4) != 0;
        let sel = if data.is_empty() { self.below(2) } else { self.below(data.len() as u32) };
        if data.is_empty() && control == COMBO_LIST {
            has = false;
        }
        *self.list(control) = List { data, has, sel };
    }

    /// The driver's `State()`: the case's draws and its state line.
    fn state(&mut self) {
        let mut s = b"state types".to_vec();
        for (k, controls) in [&EDITS[..], &LABELS[..], &LISTS[..], &[44][..]].iter().enumerate() {
            self.types[k].clear();
            for &c in controls.iter() {
                if self.below(12) != 0 {
                    self.types[k].push(c);
                } else {
                    s.extend(format!(" -{c}").bytes());
                }
            }
        }
        s.extend(b" edits");
        for c in EDITS {
            if self.below(3) == 0 {
                let n = 1 + self.below(2);
                let lines = (0..n).map(|_| self.draw(&TEXTS)).collect();
                self.edits.insert(c, lines);
            }
            let lines = self.edits.entry(c).or_insert_with(|| vec![Vec::new()]);
            s.extend(cat(&[b" [", &quoted(lines, b""), b"]"]));
        }
        s.extend(b" lists");
        for c in LISTS {
            if self.below(3) == 0 {
                self.draw_list(c, if c == 10 { &TEXTS } else { &SCENARIOS });
            }
            let l = self.list(c).clone();
            s.extend(cat(&[format!(" [{} {}", l.has as u8, l.sel).as_bytes(), &quoted(&l.data, b" "), b"]"]));
        }
        if self.below(3) == 0 {
            self.draw_list(COMBO_LIST, &IMAGES);
            let n = self.list(COMBO_LIST).data.len() as u32;
            self.combo = if self.below(4) == 0 || n == 0 { u32::MAX } else { self.below(n) };
        }
        let combo = self.list(COMBO_LIST).data.clone();
        s.extend(cat(&[format!(" combo {}", self.combo as i32).as_bytes(), &quoted(&combo, b" ")]));
        let n = self.below(4);
        self.images = (0..n).map(|_| self.draw(&IMAGES)).collect();
        s.extend(cat(&[b" images", &quoted(&self.images, b" ")]));
        s.extend(b" answers");
        for a in ["add", "remove", "move", "delete", "unlocked", "list", "save", "load"] {
            let v = self.below(4) != 0;
            self.answers.insert(a, v);
            s.extend(format!(" {}", v as u8).bytes());
        }
        self.new_answer = if self.below(4) != 0 { 0 } else { self.below(5) };
        s.extend(format!(" new {}", self.new_answer).bytes());
        if self.below(3) == 0 {
            for i in 0..6 {
                self.fields[i] = self.draw(&TEXTS);
            }
        }
        if self.below(3) == 0 {
            for k in 0..4 {
                let n = self.below(4);
                self.model[k] =
                    (0..n).map(|_| if k == 0 { self.draw(&TEXTS) } else { self.draw(&SCENARIOS) }).collect();
            }
        }
        self.error = self.draw(&TEXTS);
        self.entered = self.below(3) == 0;
        if self.below(3) == 0 {
            self.password = self.draw(&TEXTS);
        }
        s.extend(cat(&[b" fields", &quoted(&self.fields, b" ")]));
        for l in &self.model {
            s.extend(cat(&[b" (", &quoted(l, b""), b")"]));
        }
        s.extend(cat(&[
            b" error '",
            &self.error,
            format!("' entered {} password '", self.entered as u8).as_bytes(),
            &self.password,
            format!("' pending {} {} {}", self.questions.len(), self.messages.len(), self.posted.len()).as_bytes(),
        ]));
        self.line(&s);
    }
}

impl CampaignEditorHost for Driver {
    fn call(&mut self, op: u32, a: u32, b: u32, _: u32) -> u32 {
        match op {
            EE_SCREENS_GAME_CE_RESET => self.line(b"m.reset"),
            EE_SCREENS_GAME_CE_NEW => {
                self.says(format!("m.new -> {}", self.new_answer));
                return self.new_answer;
            }
            EE_SCREENS_GAME_CE_UNLOCKED => {
                let v = self.answers["unlocked"];
                self.says(format!("m.unlocked -> {}", v as u8));
                return v as u32;
            }
            EE_SCREENS_GAME_CE_PASSWORD_ENTERED => return self.entered as u32,
            EE_SCREENS_GAME_CE_SAVE => {
                let v = self.answers["save"];
                self.says(format!("m.save -> {}", v as u8));
                self.last_error.clear();
                if v {
                    let name = self.fields[0].clone();
                    self.model[0].push(name);
                } else {
                    self.last_error = cat(&[b"save error ", &self.error]);
                }
                return v as u32;
            }
            EE_SCREENS_GAME_CE_LIST_OK => return self.list_ok as u32,
            EE_SCREENS_GAME_CE_CHANGED => {
                let field = self.field(b);
                return (self.edits[&a][0] != field) as u32;
            }
            EE_SCREENS_OP_POST_EVENT => {
                self.line(b"post null");
                self.posted.push(a);
            }
            EE_SCREENS_OP_CLOSE_FORM => self.line(b"closeform null"),
            EE_SCREENS_GAME_CREATE_EDITOR => self.line(b"createeditor"),
            EE_SCREENS_GAME_START_EDITOR => self.line(b"starteditor"),
            _ => panic!("op {op:#x}"),
        }
        0
    }
    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        match which {
            EE_SCREENS_TEXT_CE_FIELD => self.field(arg),
            EE_SCREENS_TEXT_CE_LIST => {
                let name = ["m.campaigns", "m.available", "m.scenarios"];
                if arg == EE_SCREENS_CE_LIST_SCENARIO_LIST {
                    self.list_ok = self.answers["list"];
                    self.says(format!("m.list -> {}", self.list_ok as u8));
                    self.last_error = if self.list_ok { Vec::new() } else { cat(&[b"list error ", &self.error]) };
                } else {
                    self.says(name[arg as usize].to_string());
                }
                self.model[arg as usize].iter().flat_map(|s| cat(&[s, b"\0"])).collect()
            }
            EE_SCREENS_TEXT_CE_ERROR => self.last_error.clone(),
            EE_SCREENS_TEXT_STRING => {
                self.says(format!("string {arg}"));
                format!("S{arg}").into_bytes()
            }
            EE_SCREENS_TEXT_CAMPAIGN_EXTENSION => b".cpn".to_vec(),
            EE_SCREENS_TEXT_CE_TRANSLATED => self.translated.clone(),
            _ => panic!("text {which:#x}"),
        }
    }
    fn put_text(&mut self, which: u32, arg: u32, text: &[u8]) -> u32 {
        let answer = |d: &mut Self, name: &'static str, verb: &str, extra: String| -> bool {
            let v = d.answers[name];
            d.line(&cat(&[verb.as_bytes(), b" '", text, format!("'{extra} -> {}", v as u8).as_bytes()]));
            v
        };
        match which {
            EE_SCREENS_TEXT_CE_SET_FIELD => {
                self.line(&cat(&[b"m.", SETTERS[arg as usize].as_bytes(), b" '", text, b"'"]));
                if arg == EE_SCREENS_CE_FIELD_PASSWORD {
                    self.password = text.to_vec();
                    self.entered = true;
                } else {
                    self.fields[arg as usize] = text.to_vec();
                }
            }
            EE_SCREENS_TEXT_CE_ADD => {
                let v = answer(self, "add", "m.add", String::new());
                if v {
                    self.model[2].push(text.to_vec());
                }
                return v as u32;
            }
            EE_SCREENS_TEXT_CE_REMOVE => {
                let v = answer(self, "remove", "m.remove", String::new());
                if v {
                    self.model[2].pop();
                }
                return v as u32;
            }
            EE_SCREENS_TEXT_CE_MOVE => {
                return answer(self, "move", "m.move", format!(" {}", arg as i32)) as u32;
            }
            EE_SCREENS_TEXT_CE_DELETE => {
                let v = answer(self, "delete", "m.delete", String::new());
                self.last_error.clear();
                if v {
                    self.model[0].pop();
                } else {
                    self.last_error = cat(&[b"delete error ", &self.error]);
                }
                return v as u32;
            }
            EE_SCREENS_TEXT_CE_LOAD => {
                let v = answer(self, "load", "m.load", String::new());
                self.last_error = if v { Vec::new() } else { cat(&[b"load error ", &self.error]) };
                return v as u32;
            }
            EE_SCREENS_TEXT_CE_QUESTION => {
                self.line(&cat(&[
                    b"question '",
                    text,
                    format!("' 1 24 1 {}", (arg != EE_SCREENS_CE_ASK_DELETE) as u8).as_bytes(),
                ]));
                self.questions.push(match arg {
                    EE_SCREENS_CE_ASK_OPEN => (EE_SCREENS_CE_SAVE_BEFORE_OPEN, Some(EE_SCREENS_CE_DISCARD_BEFORE_OPEN)),
                    EE_SCREENS_CE_ASK_NEW => (EE_SCREENS_CE_SAVE_BEFORE_NEW, Some(EE_SCREENS_CE_DISCARD_BEFORE_NEW)),
                    EE_SCREENS_CE_ASK_MAIN => (EE_SCREENS_CE_SAVE_BEFORE_MAIN, Some(EE_SCREENS_CE_SHOW_MAIN)),
                    EE_SCREENS_CE_ASK_EDITOR => (EE_SCREENS_CE_SAVE_BEFORE_EDITOR, Some(EE_SCREENS_CE_SHOW_EDITOR)),
                    _ => (EE_SCREENS_CE_DELETE_YES, None),
                });
            }
            EE_SCREENS_TEXT_CE_TRANSLATE => {
                self.line(&cat(&[b"translate '", text, b"'"]));
                self.translated = cat(&[b"T:", text]);
            }
            EE_SCREENS_TEXT_MESSAGE => {
                self.line(&cat(&[b"message '", text, format!("' 1 null 0 {arg}").as_bytes()]));
                self.messages.push(false);
            }
            EE_SCREENS_TEXT_MESSAGE_NONE_FOUND => {
                self.line(&cat(&[b"message '", text, b"' 1 null 1 1"]));
                self.messages.push(true);
            }
            _ => panic!("put {which:#x}"),
        }
        0
    }
    fn control(&mut self, a: u32, call: ControlOp<'_>) -> ControlAnswer {
        use ControlAnswer::{Text, Value};
        // the model beside the fakes takes the same call (the files and the "none" line the fakes list)
        let mut shadow = call.clone();
        if let ControlOp::FillBackgrounds { lines, none, .. } = &mut shadow {
            *lines = self.images.clone();
            *none = b"S20009".to_vec();
        }
        apply(&mut self.shadow, a, shadow);
        match call {
            ControlOp::IsKind(kind) => Value(self.types[kind as usize].contains(&a) as u32),
            ControlOp::FillBackgrounds { setup: true, .. } => {
                assert_eq!(a, 44);
                self.line(b"volume 'C:'");
                self.line(b"directory '\\Game\\data\\Scenarios\\'");
                self.line(b"adddirectory 1");
                self.line(b"string 20009");
                self.extensions.push(b".jpg".to_vec());
                self.extensions.push(b".JPG".to_vec());
                self.line(b"searchpaths 44 1");
                self.create_entries();
                self.none_line();
                self.line(b"deletepath");
                Value(0)
            }
            ControlOp::FillBackgrounds { setup: false, .. } => {
                self.line(b"string 20009");
                self.create_entries();
                self.none_line();
                Value(0)
            }
            ControlOp::ListSelected => {
                let l = self.list(a);
                Value(if !l.data.is_empty() && l.has { l.sel } else { u32::MAX })
            }
            ControlOp::ListCount => Value(self.list(a).data.len() as u32),
            ControlOp::ListLine(line) => Text(self.list(a).data.get(line as usize).cloned().unwrap_or_default()),
            ControlOp::ListAppend(text) => {
                let parts: Vec<Vec<u8>> = text.split(|&b| b == 0).map(|p| p.to_vec()).collect();
                let parts = &parts[..parts.len() - 1];
                self.line(&cat(&[format!("appendarray {a}").as_bytes(), &quoted(parts, b" ")]));
                self.list(a).data.extend(parts.iter().cloned());
                Value(0)
            }
            ControlOp::ListSelect { line, scroll } => {
                self.says(format!("listselect {a} {line} 0 {}", scroll as u32));
                let l = self.list(a);
                let n = l.data.len() as u32;
                l.sel = if n > 0 && line >= n { n - 1 } else { line };
                l.has = true;
                Value(0)
            }
            ControlOp::ListClearSelection => {
                self.says(format!("clearselection {a}"));
                self.list(a).has = false;
                Value(0)
            }
            ControlOp::ListClear => {
                self.says(format!("deleteall {a}"));
                *self.list(a) = List::default();
                Value(0)
            }
            ControlOp::ComboSelection => Value(self.combo),
            ControlOp::ComboCount => Value(self.list(COMBO_LIST).data.len() as u32),
            ControlOp::ComboLine(line) => {
                assert_eq!(a, 44);
                Text(self.list(COMBO_LIST).data.get(line as usize).cloned().unwrap_or_default())
            }
            ControlOp::ComboSelect(line) => {
                self.says(format!("combosel {a} {line}"));
                self.combo = line;
                Value(0)
            }
            ControlOp::ComboEquals(line, text) => {
                let mut line = self.list(COMBO_LIST).data[line as usize].clone();
                let mut other = text.to_vec();
                utf8::map_in_place(&mut line, utf8::fold);
                utf8::map_in_place(&mut other, utf8::fold);
                Value((line == other) as u32)
            }
            ControlOp::Group(enabled) => {
                self.says(format!("group {a} {}", if enabled { "enable" } else { "disable" }));
                Value(0)
            }
            ControlOp::EditText => Text(self.edits[&a][0].clone()),
            ControlOp::AllText => Text(self.edits[&a].join(&b'|')),
            ControlOp::SetEditText(text) => {
                self.line(&cat(&[format!("edit {a} '").as_bytes(), text, b"'"]));
                self.edits.insert(a, vec![text.to_vec()]);
                Value(0)
            }
            ControlOp::SetLabel(text) => {
                self.line(&cat(&[format!("label {a} '").as_bytes(), text, b"' 1"]));
                Value(0)
            }
        }
    }
}

const KINDS: [u32; 14] = [
    EE_SCREENS_CE_OPEN,
    EE_SCREENS_CE_CLOSE,
    EE_SCREENS_CE_ADD_SCENARIO,
    EE_SCREENS_CE_REMOVE_SCENARIO,
    EE_SCREENS_CE_MOVE_UP,
    EE_SCREENS_CE_MOVE_DOWN,
    EE_SCREENS_CE_SAVE,
    EE_SCREENS_CE_SELECTED,
    EE_SCREENS_CE_PASSWORD,
    EE_SCREENS_CE_DELETE,
    EE_SCREENS_CE_NEW,
    EE_SCREENS_CE_MAIN_SCREEN,
    EE_SCREENS_CE_EDITOR,
    EE_SCREENS_CE_NAME_CHANGED,
];

/// The model beside the fakes: each of the events' calls on form 24's controls goes to the driver's fakes (which
/// print the golden's lines and answer) and, through [`apply`], to the screen's model; after each case the model's
/// lists, background combo box and edit boxes must hold what the fakes hold (the toolkit-only lines checked on the
/// model).
impl Driver {
    /// The model set to the case's drawn state (the fakes' lists, combo box and edit boxes).
    fn sync(&mut self) {
        self.shadow = Model::default();
        for (&control, list) in &self.lists {
            let control = if control == COMBO_LIST { continue } else { control };
            self.shadow.list_clear(control);
            for line in &list.data {
                self.shadow.list_append(control, line);
            }
            if list.has {
                self.shadow.list_select(control, list.sel, false);
            }
        }
        let combo = self.lists.get(&COMBO_LIST).map(|l| l.data.clone()).unwrap_or_default();
        self.shadow.combo_fill(BACKGROUND_COMBO, combo);
        if self.combo != u32::MAX {
            self.shadow.combo_select(BACKGROUND_COMBO, self.combo);
        }
        for (&control, lines) in &self.edits {
            self.shadow.set_edit_text(control, &lines[0]);
        }
    }

    /// Whether the case's controls could be compared (every control of its class this case), and they agree.
    fn check(&self, case: u32) -> bool {
        if self.types.iter().zip([&EDITS[..], &LABELS[..], &LISTS[..], &[44][..]]).any(|(t, all)| t.len() != all.len())
        {
            return false;
        }
        for control in LISTS {
            let list = self.lists.get(&control).cloned().unwrap_or_default();
            let selected = (list.has && !list.data.is_empty()).then_some(list.sel);
            let model = self.shadow.list_selection_checked(control).filter(|_| self.shadow.list_count(control) > 0);
            assert_eq!((self.shadow.list_lines(control), model), (list.data, selected), "case {case} list {control}");
        }
        let combo = self.lists.get(&COMBO_LIST).map(|l| l.data.clone()).unwrap_or_default();
        let selected = (self.combo != u32::MAX).then_some(self.combo);
        let model = (self.shadow.combo_lines(BACKGROUND_COMBO), self.shadow.combo_selection_checked(BACKGROUND_COMBO));
        assert_eq!(model, (combo, selected), "case {case} combo");
        for (&control, lines) in &self.edits {
            if lines.len() == 1 {
                assert_eq!(self.shadow.edit_text(control), lines[0], "case {case} edit {control}");
            }
        }
        true
    }
}

#[test]
fn replays_the_cpp_golden() {
    // the driver's text-mode stdout ends its lines CR LF
    let want: Vec<&[u8]> =
        GOLDEN.split(|&b| b == b'\n').map(|l| l.strip_suffix(b"\r").unwrap_or(l)).filter(|l| !l.is_empty()).collect();
    let mut s = Driver { seed: 5, combo: u32::MAX, ..Driver::default() };
    let mut checked = 0;
    let mut seen = [0usize; 18];
    for n in 0..2000 {
        let kind = if s.below(3) == 0 { 14 + s.below(4) } else { s.below(14) };
        s.out.push(format!("case {n} kind {kind}").into_bytes());
        s.state();
        s.sync();
        match kind {
            0..=13 => {
                let r = dispatch(&mut s, KINDS[kind as usize]).unwrap();
                s.says(format!("result {r}"));
            }
            14 | 15 => {
                if !s.questions.is_empty() {
                    let i = s.below(s.questions.len() as u32) as usize;
                    let (yes, no) = s.questions[i];
                    s.questions.clear();
                    let f = if kind == 14 { Some(yes) } else { no };
                    s.says(format!("answer {i} 24 {}", f.is_some() as u8));
                    if let Some(code) = f {
                        dispatch(&mut s, code).unwrap();
                    }
                }
            }
            16 => {
                if !s.messages.is_empty() {
                    let i = s.below(s.messages.len() as u32) as usize;
                    let callback = s.messages.remove(i);
                    s.says(format!("closemessage {i} null {}", callback as u8));
                    if callback {
                        // (EEScreensNoCustomCampaigns: the custom campaign form's close, gUserInterface->CloseForm)
                        s.line(b"closeform null");
                    }
                }
            }
            _ => {
                for code in std::mem::take(&mut s.posted) {
                    let r = dispatch(&mut s, code).unwrap();
                    s.says(format!("posted result {r}"));
                }
            }
        }
        if s.questions.len() > 4 {
            s.questions.remove(0);
        }
        if s.messages.len() > 4 {
            s.messages.remove(0);
        }
        checked += s.check(n) as usize;
        seen[kind as usize] += 1;
    }
    for (i, (got, want)) in s.out.iter().zip(&want).enumerate() {
        assert_eq!(String::from_utf8_lossy(got), String::from_utf8_lossy(want), "line {i}");
    }
    assert_eq!(s.out.len(), want.len());
    assert!(seen.iter().all(|&s| s > 30), "{seen:?}");
    assert!(checked > 400, "{checked} cases checked against the model");
}
