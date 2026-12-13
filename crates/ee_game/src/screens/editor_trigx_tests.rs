//! The trigger tab family's composed ops as statement streams.

use std::collections::HashMap;

use super::*;

/// A statement as the tests see it: its op, p0, p1 and integers (a text passed in: its bytes as the last item).
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    op: u32,
    p0: usize,
    p1: usize,
    i: [i32; 4],
    f: [f32; 4],
    text: Vec<u8>,
}

/// The statements whose p2 is an out word (a found or made object): answered with `0x1000 + op`, unless the table
/// says 0 (none found).
const FINDS: &[u32] = &[
    EE_SCREENS_SEETX_OBJECT,
    EE_SCREENS_SEETX_TRIGGER,
    EE_SCREENS_SEETX_CALAMITY,
    EE_SCREENS_SEETX_GRAPHIC,
    EE_SCREENS_SEETX_UNIT_TYPE_CLASS,
    EE_SCREENS_SEETX_TECH_NODE,
    EE_SCREENS_SEETX_EFFECT_ENTRY,
    EE_SCREENS_SEETX_CONDITION_ENTRY,
    EE_SCREENS_SETRX_CONDITION,
    EE_SCREENS_SETRX_EFFECT,
    EE_SCREENS_SETRX_TRIGGER_TAB,
    EE_SCREENS_SEARX_AREA,
    EE_SCREENS_SEARX_TILE_AT,
];

/// The statements that read a text into p2's buffer: answered "t<op>".
const TEXTS: &[u32] = &[
    EE_SCREENS_TRGX_R_TRIGGER_NAME,
    EE_SCREENS_TRGX_R_TRIGGER_DESCRIPTION,
    EE_SCREENS_SEETX_EFFECT_TEXT + 3,
    EE_SCREENS_SEETX_OBJECT_NAME,
    EE_SCREENS_SEETX_TRIGGER_NAME,
    EE_SCREENS_SETRX_NAME,
    EE_SCREENS_SETRX_TEXT,
    EE_SCREENS_SEARX_NAME,
    EE_SCREENS_SEARX_TEXT,
];

/// The statements that take a text (p1's i0 bytes; p0's for those on no object).
const PUTS: &[u32] = &[
    EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT,
    EE_SCREENS_SEOBX_SET_NAME,
    EE_SCREENS_SETRX_SET_NAME,
    EE_SCREENS_SETRX_SET_TEXT,
    EE_SCREENS_SEARX_SET_NAME,
    EE_SCREENS_SEARX_SET_TEXT,
    EE_SCREENS_SEETX_SET_CONDITION_TEXT + 2,
];

const PLAYER_LABEL: i32 = 20000;

struct Fake {
    answers: HashMap<u32, i32>,
    seen: Vec<Seen>,
    /// The scenario object `EE_SCREENS_SEETX_OBJECT` finds when set (a packed store id), else its usual handle.
    object: Option<usize>,
}

impl Fake {
    fn new(answers: &[(u32, i32)]) -> Fake {
        Fake { answers: answers.iter().copied().collect(), seen: Vec::new(), object: None }
    }

    fn statement(&mut self, op: u32, p: &mut Statement<'_>, i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let text = if PUTS.contains(&op) {
            assert_eq!(p.input.len(), i[0] as usize);
            p.input.to_vec()
        } else {
            Vec::new()
        };
        match op {
            EE_SCREENS_SEARX_VIEW_LEFT => f[0] = 10.0,
            EE_SCREENS_SEARX_VIEW_TOP => f[0] = 20.0,
            EE_SCREENS_SEARX_VIEW_RIGHT => f[0] = 1034.0,
            EE_SCREENS_SEARX_VIEW_BOTTOM => f[0] = 467.0,
            EE_SCREENS_SEARX_WINDOW_WIDTH => f[0] = 1024.0,
            EE_SCREENS_SEARX_WINDOW_HEIGHT => f[0] = 768.0,
            _ => {}
        }
        self.seen.push(Seen { op, p0: p.args[0], p1: p.args[1], i: *i, f: *f, text });
        let answer = self.answers.get(&op).copied();
        if let (EE_SCREENS_SEETX_OBJECT, Some(o)) = (op, self.object) {
            return p.found(o);
        }
        if FINDS.contains(&op) {
            let v = if answer == Some(0) { 0 } else { 0x1000 + op as usize };
            return p.found(v);
        }
        if TEXTS.contains(&op) || op == EE_SCREENS_TRGX_R_STRING {
            if op == EE_SCREENS_TRGX_R_STRING && answer == Some(-1) {
                return -1;
            }
            let t = match (op, i[0]) {
                (EE_SCREENS_TRGX_R_STRING, PLAYER_LABEL) => "Player %02lu %%\0ignored".to_owned(),
                (EE_SCREENS_TRGX_R_STRING, id) => format!("s{id}"),
                _ => format!("t{op}"),
            };
            assert_eq!(p.output.len(), i[3] as usize);
            return p.write(t.as_bytes());
        }
        if op == EE_SCREENS_SEARX_RECT + 2 {
            f[0] = 7.5;
        }
        answer.unwrap_or(0)
    }

    fn ops(&self) -> Vec<u32> {
        self.seen.iter().map(|s| s.op).collect()
    }

    fn of(&self, op: u32) -> Vec<Seen> {
        self.seen.iter().filter(|s| s.op == op).cloned().collect()
    }
}

/// Runs `body` over a fake whose statements answer by `answers`.
fn with(answers: &[(u32, i32)], body: impl FnOnce(&mut Trgx) -> Option<i32>) -> (Option<i32>, Fake) {
    let mut fake = Fake::new(answers);
    let r = {
        let mut x = |op: u32, p: &mut Statement<'_>, i: &mut [i32; 4], f: &mut [f32; 4]| fake.statement(op, p, i, f);
        body(&mut x)
    };
    (r, fake)
}

fn handle(op: u32) -> usize {
    0x1000 + op as usize
}

// ---- the generic host

#[test]
fn target_names_follow_the_requested_scenario_list_and_return_its_size() {
    use crate::screens::editor_effects::{NAMES_AREAS, NAMES_OBJECTS};
    for (kind, count) in [(NAMES_AREAS, 0), (NAMES_OBJECTS, 3)] {
        let (r, fake) = with(&[(EE_SCREENS_SEETX_NAMES_GET, count)], |x| {
            seet(x, false, EE_SCREENS_SEET_OP_NAMES, &mut Statement::default(), &mut [0, 0, kind, 0], &mut [0.0; 4])
        });
        assert_eq!(r, Some(count));
        assert_eq!(fake.ops(), [EE_SCREENS_SEETX_NAMES_GET]);
        assert_eq!(fake.seen[0].i[0], kind);
    }
}

#[test]
fn an_op_the_cpp_answers_is_not_composed() {
    let (r, fake) = with(&[], |x| {
        seet(
            x,
            false,
            EE_SCREENS_SEET_OP_GRAPHIC_COUNT,
            &mut Statement { args: [1, 0, 0], ..Default::default() },
            &mut [0; 4],
            &mut [0.0; 4],
        )
    });
    assert_eq!(r, None);
    assert!(fake.seen.is_empty());
    let (r, _) = with(&[], |x| {
        seet(
            x,
            true,
            EE_SCREENS_SEET_OP_SET_OBJECTS,
            &mut Statement { args: [1, 0, 0], ..Default::default() },
            &mut [0; 4],
            &mut [0.0; 4],
        )
    });
    assert_eq!(r, None, "the condition host has no objects");
}

#[test]
fn the_entry_is_its_id_alone() {
    // the entry's id only: its record is the store's, never looked up as an address
    let mut out = Statement { object: 7, ..Default::default() };
    let (_, fake) = with(&[], |x| seet(x, true, EE_SCREENS_SEET_OP_ENTRY, &mut out, &mut [0, 0, 4, 0], &mut [0.0; 4]));
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_CONDITION_ENTRY]);
    assert_eq!(out.object, handle(EE_SCREENS_SEETX_CONDITION_ENTRY));
    let (_, fake) = with(&[(EE_SCREENS_SEETX_EFFECT_ENTRY, 0)], |x| {
        seet(x, false, EE_SCREENS_SEET_OP_ENTRY, &mut out, &mut [0, 0, 4, 0], &mut [0.0; 4])
    });
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_EFFECT_ENTRY]);
    assert_eq!(out.object, 0);
}

#[test]
fn the_entry_texts_by_field() {
    let mut buf = [0u8; 16];
    let (r, fake) = with(&[], |x| {
        seet(
            x,
            false,
            EE_SCREENS_SEET_OP_EFFECT_TEXT,
            &mut Statement { args: [0, 5, 0], output: &mut buf, ..Default::default() },
            &mut [0, 16, EE_SCREENS_SEET_S_DESCRIPTION, 0],
            &mut [0.0; 4],
        )
    });
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_EFFECT_TEXT + 3]);
    assert_eq!(r, Some(3));
    let text = b"Hello";
    let (_, fake) = with(&[], |x| {
        seet(
            x,
            true,
            EE_SCREENS_SEET_OP_SET_EFFECT_TEXT,
            &mut Statement { args: [0, 5, 0], input: text, ..Default::default() },
            &mut [0, 0, EE_SCREENS_SEET_S_NAME, 5],
            &mut [0.0; 4],
        )
    });
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_SET_CONDITION_TEXT + 2]);
    assert_eq!(fake.seen[0].text, b"Hello");
    assert_eq!(fake.seen[0].p0, 5);
}

#[test]
fn the_lists_entry_operations() {
    for (op, want, entry) in [
        (EE_SCREENS_SEOB_SM_SORT, EE_SCREENS_SEETX_SM_SORT, [2, 0, 0]),
        (EE_SCREENS_SEOB_SM_DOWN, EE_SCREENS_SEETX_SM_MOVE, [2, 6, 0]),
        (EE_SCREENS_SEOB_SM_UP, EE_SCREENS_SEETX_SM_MOVE, [2, 6, 1]),
        (EE_SCREENS_SEOB_SM_DELETE, EE_SCREENS_SEETX_SM_DELETE, [2, 6, 0]),
        (EE_SCREENS_SEOB_SM_DUPLICATE, EE_SCREENS_SEETX_SM_DUPLICATE, [2, 6, 0]),
        (EE_SCREENS_SEOB_SM_NEW, EE_SCREENS_SEETX_SM_NEW, [2, 0, 0]),
    ] {
        let (_, fake) = with(&[], |x| {
            seet(x, false, EE_SCREENS_SEET_OP_LIST, &mut Statement::default(), &mut [0, 0, op, 6], &mut [0.0; 4])
        });
        assert_eq!(fake.ops(), [want]);
        assert_eq!(fake.seen[0].i[..3], entry);
    }
}

#[test]
fn techs_keep_the_shown_then_sort() {
    // the node ids 10, 11, 12, then the two epochs pushed; 11 not shown, 12 makes a unit (dropped with i2 != 0)
    let mut kept: Vec<i32> = vec![10, 11, 12];
    let mut seen = Vec::new();
    let mut x = |op: u32, _p: &mut Statement<'_>, i: &mut [i32; 4], _f: &mut [f32; 4]| -> i32 {
        seen.push(op);
        match op {
            EE_SCREENS_SEETX_EPOCH_COUNT => 2,
            EE_SCREENS_SEETX_TECHS_PUSH => {
                kept.push(i[0]);
                0
            }
            EE_SCREENS_SEETX_TECHS_COUNT => kept.len() as i32,
            EE_SCREENS_SEETX_TECHS_AT => kept[i[0] as usize],
            EE_SCREENS_SEETX_TECH_SHOWN => (i[0] != 11) as i32,
            EE_SCREENS_SEETX_TECH_NO_UNIT => (i[0] != 12) as i32,
            EE_SCREENS_SEETX_TECHS_ERASE => {
                kept.remove(i[0] as usize);
                0
            }
            _ => 0,
        }
    };
    let r = seet(&mut x, true, EE_SCREENS_SEET_OP_TECHS, &mut Statement::default(), &mut [0, 0, 1, 0], &mut [0.0; 4]);
    drop(x);
    assert_eq!(r, Some(3));
    assert_eq!(
        seen[..6],
        [
            EE_SCREENS_SEETX_TECHS_CLEAR,
            EE_SCREENS_SEETX_TECHS_NODE_IDS,
            EE_SCREENS_SEETX_EPOCH_COUNT,
            EE_SCREENS_SEETX_TECHS_PUSH,
            EE_SCREENS_SEETX_EPOCH_COUNT,
            EE_SCREENS_SEETX_TECHS_PUSH,
        ]
    );
    assert_eq!(seen[seen.len() - 2..], [EE_SCREENS_SEETX_TECHS_SORT, EE_SCREENS_SEETX_TECHS_COUNT]);
    assert_eq!(kept, [10, 0, 1]);
}

#[test]
fn tech_names_take_the_unit_class_when_there_is_one() {
    let (_, fake) = with(
        &[
            (EE_SCREENS_SEETX_NODE_UNIT_CLASS, 4),
            (EE_SCREENS_SEETX_CLASS_EXISTS, 1),
            (EE_SCREENS_SEETX_CLASS_NAME_ID, 77),
        ],
        |x| {
            assert_eq!(tech_name(x, 3), b"s77");
            None
        },
    );
    assert_eq!(fake.of(EE_SCREENS_SEETX_NODE_NAME_ID).len(), 0);
    let (_, _) = with(&[(EE_SCREENS_SEETX_NODE_UNIT_CLASS, -1), (EE_SCREENS_SEETX_NODE_NAME_ID, 9)], |x| {
        assert_eq!(tech_name(x, 3), b"s9");
        None
    });
    let (_, _) = with(&[(EE_SCREENS_SEETX_TECH_NODE, 0)], |x| {
        assert!(tech_name(x, 3).is_empty());
        None
    });
}

#[test]
fn a_fonts_tech_line_names_its_node() {
    let mut buf = [0u8; 64];
    let mut x = |op: u32, p: &mut Statement<'_>, _i: &mut [i32; 4], _f: &mut [f32; 4]| -> i32 {
        match op {
            EE_SCREENS_SEETX_TECH_NODE => p.found(5),
            EE_SCREENS_SEETX_NODE_UNIT_CLASS => -1,
            EE_SCREENS_SEETX_NODE_ID => 42,
            EE_SCREENS_TRGX_R_STRING => p.write(b"FONTS"),
            _ => 0,
        }
    };
    let r = seet(
        &mut x,
        false,
        EE_SCREENS_SEET_OP_TECH_LINE,
        &mut Statement { output: &mut buf, ..Default::default() },
        &mut [0, 64, 3, 0],
        &mut [0.0; 4],
    );
    let want = b"BAD Node 42 - (name not available in release)";
    assert_eq!(r, Some(want.len() as i32));
    assert_eq!(&buf[..want.len()], want);
}

#[test]
fn unit_types_put_type_zero_first() {
    let (_, fake) = with(&[], |x| {
        assert!(unit_type_less(x, 0, 5));
        None
    });
    assert!(fake.seen.is_empty());
}

#[test]
fn the_unit_type_domain() {
    for (domains, want) in [
        (1, EE_SCREENS_SEET_D_AIR),
        (5, EE_SCREENS_SEET_D_AIR),
        (4, EE_SCREENS_SEET_D_SEA),
        (2, EE_SCREENS_SEET_D_LAND),
    ] {
        let mut i = [0, 0, 3, 0];
        let (r, _) = with(
            &[
                (EE_SCREENS_SEETX_CLASS_SELECTABLE, 1),
                (EE_SCREENS_SEETX_CLASS_TYPE, 17),
                (EE_SCREENS_SEETX_CLASS_DOMAINS, domains),
            ],
            |x| seet(x, false, EE_SCREENS_SEET_OP_UNIT_TYPE, &mut Statement::default(), &mut i, &mut [0.0; 4]),
        );
        assert_eq!(r, Some(want));
        assert_eq!(i[2], 17);
    }
    let (r, _) = with(&[], |x| {
        seet(x, false, EE_SCREENS_SEET_OP_UNIT_TYPE, &mut Statement::default(), &mut [0, 0, 3, 0], &mut [0.0; 4])
    });
    assert_eq!(r, Some(-1), "not selectable");
}

#[test]
fn calamity_and_graphic_reads() {
    let mut i = [0, 0, 2, 0];
    let (r, _) = with(&[(EE_SCREENS_SEETX_CALAMITY_ID, 8), (EE_SCREENS_SEETX_CALAMITY_NAME, 9)], |x| {
        seet(x, false, EE_SCREENS_SEET_OP_CALAMITY, &mut Statement::default(), &mut i, &mut [0.0; 4])
    });
    assert_eq!((r, i[2], i[3]), (Some(1), 8, 9));
    let (r, fake) = with(&[], |x| {
        seet(x, false, EE_SCREENS_SEET_OP_GRAPHIC, &mut Statement::default(), &mut [0, 0, 2, 0], &mut [0.0; 4])
    });
    assert_eq!(r, Some(0), "not listed");
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_GRAPHIC, EE_SCREENS_SEETX_GRAPHIC_LISTED]);
    let (r, _) = with(&[], |x| {
        seet(x, false, EE_SCREENS_SEET_OP_BEHAVIOR, &mut Statement::default(), &mut [0, 0, 2, 99], &mut [0.0; 4])
    });
    assert_eq!(r, Some(0));
    let (_, fake) = with(&[], |x| {
        seet(x, false, EE_SCREENS_SEET_OP_BEHAVIOR, &mut Statement::default(), &mut [0, 0, 2, 99], &mut [0.0; 4])
    });
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_BEHAVIOR + EE_SCREENS_SEET_B_FLOAT_SCALE as u32]);
}

#[test]
fn player_label_formats_the_localized_number_and_reports_its_full_length() {
    let mut buf = [0u8; 10];
    let (r, fake) = with(&[], |x| {
        seet(
            x,
            false,
            EE_SCREENS_SEET_OP_FORMAT_NUMBER,
            &mut Statement { output: &mut buf, ..Default::default() },
            &mut [0, 10, PLAYER_LABEL, 7],
            &mut [0.0; 4],
        )
    });
    assert_eq!(fake.ops(), [EE_SCREENS_TRGX_R_STRING]);
    assert_eq!(r, Some(11));
    assert_eq!(&buf, b"Player 07 ");
}

// ---- the object screen

#[test]
fn an_object_op_on_a_missing_object_does_nothing() {
    let (r, fake) = with(&[(EE_SCREENS_SEETX_OBJECT, 0)], |x| {
        seob(x, EE_SCREENS_SEOB_OP_OBJ_SET, &mut Statement::default(), &mut [4, 1, 2, 0], &mut [0.0; 4])
    });
    assert_eq!(r, Some(0));
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_OBJECT]);
    let (r, _) = with(&[(EE_SCREENS_SEETX_OBJECT, 0)], |x| {
        seob(x, EE_SCREENS_SEOB_OP_OBJ_EXISTS, &mut Statement::default(), &mut [4, 0, 0, 0], &mut [0.0; 4])
    });
    assert_eq!(r, Some(0));
    let (r, _) = with(&[], |x| {
        seob(x, EE_SCREENS_SEOB_OP_OBJ_EXISTS, &mut Statement::default(), &mut [4, 0, 0, 0], &mut [0.0; 4])
    });
    assert_eq!(r, Some(1));
    let (r, fake) = with(&[], |x| {
        seob(x, EE_SCREENS_SEOB_OP_SELECTED_COUNT, &mut Statement::default(), &mut [0; 4], &mut [0.0; 4])
    });
    assert_eq!(r, None);
    assert!(fake.seen.is_empty(), "no object for the other ops");
}

#[test]
fn the_object_fields_by_kind() {
    // the parent through SetParent; the flags and numbers in the object's record
    let (_, fake) = with(&[], |x| {
        seob(
            x,
            EE_SCREENS_SEOB_OP_OBJ_SET,
            &mut Statement::default(),
            &mut [4, EE_SCREENS_SEOB_F_PARENT, -1, 0],
            &mut [0.0; 4],
        )
    });
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_OBJECT, EE_SCREENS_SEOBX_SET_PARENT]);
    assert_eq!(fake.seen[1].i[..2], [EE_SCREENS_SEOB_F_PARENT, -1]);
    assert_eq!(fake.seen[1].p0, handle(EE_SCREENS_SEETX_OBJECT));
    // the flags and numbers: in the object's record in the scenario store, by its id
    let oid = ee_sim::scenario::store::new_element(ee_sim::scenario::lists::EE_SCENARIO_LIST_OBJECTS).unwrap();
    let mut fake = Fake::new(&[]);
    fake.object = Some(oid.to_raw() as usize);
    {
        let mut x = |op: u32, p: &mut Statement<'_>, i: &mut [i32; 4], f: &mut [f32; 4]| fake.statement(op, p, i, f);
        for (field, v) in [(EE_SCREENS_SEOB_F_DYNAMIC, 5), (EE_SCREENS_SEOB_F_OWNER, -1), (EE_SCREENS_SEOB_F_STATE, 7)]
        {
            seob(&mut x, EE_SCREENS_SEOB_OP_OBJ_SET, &mut Statement::default(), &mut [4, field, v, 0], &mut [0.0; 4]);
        }
        let get = |x: &mut Trgx, field| {
            seob(x, EE_SCREENS_SEOB_OP_OBJ_GET, &mut Statement::default(), &mut [4, field, 0, 0], &mut [0.0; 4])
        };
        assert_eq!(get(&mut x, EE_SCREENS_SEOB_F_DYNAMIC), Some(1));
        assert_eq!(get(&mut x, EE_SCREENS_SEOB_F_PERCENT), Some(0));
        assert_eq!(get(&mut x, EE_SCREENS_SEOB_F_OWNER), Some(-1));
        assert_eq!(get(&mut x, EE_SCREENS_SEOB_F_STATE), Some(7));
    }
    let record = ee_sim::scenario::store::with_object(oid, |o| o.mFields).unwrap();
    assert!(record.mIsDynamic);
    assert_eq!(record.mOwner, u32::MAX, "a none selection is all ones");
    assert_eq!(record.mState, 7);
    // the fields go through the store alone: no statement but the object's lookup
    assert!(fake.ops().iter().all(|&op| op == EE_SCREENS_SEETX_OBJECT));
    // an object gone from the store reads 0 and takes no write (never a dereference of its id)
    ee_sim::scenario::store::remove_element(oid);
    {
        let mut x = |op: u32, p: &mut Statement<'_>, i: &mut [i32; 4], f: &mut [f32; 4]| fake.statement(op, p, i, f);
        let set = seob(
            &mut x,
            EE_SCREENS_SEOB_OP_OBJ_SET,
            &mut Statement::default(),
            &mut [4, EE_SCREENS_SEOB_F_STATE, 3, 0],
            &mut [0.0; 4],
        );
        assert_eq!(set, Some(0));
        let get = seob(
            &mut x,
            EE_SCREENS_SEOB_OP_OBJ_GET,
            &mut Statement::default(),
            &mut [4, EE_SCREENS_SEOB_F_STATE, 0, 0],
            &mut [0.0; 4],
        );
        assert_eq!(get, Some(0));
    }
}

#[test]
fn unit_types_skip_projectiles_and_missiles() {
    // classes 1..4: 1 a projectile, 2 missing, 3 selectable, then the sort; two types kept
    let mut out = [0u32; 4];
    let mut x = |op: u32, _p: &mut Statement<'_>, i: &mut [i32; 4], _f: &mut [f32; 4]| -> i32 {
        match op {
            EE_SCREENS_SEETX_CLASS_COUNT => 4,
            EE_SCREENS_SEETX_CLASS_EXISTS => (i[0] != 2) as i32,
            EE_SCREENS_SEETX_CLASS_CATEGORY => {
                if i[0] == 1 {
                    9
                } else {
                    0
                }
            }
            EE_SCREENS_SEETX_CLASS_SELECTABLE_AT => 1,
            EE_SCREENS_SEOBX_TYPES_COUNT => 2,
            EE_SCREENS_SEOBX_TYPES_AT => 30 + i[0],
            EE_SCREENS_SEOBX_TYPES_PUSH => {
                assert!(i[0] == 0 || i[0] == 3, "pushed {}", i[0]);
                0
            }
            _ => 0,
        }
    };
    let r = seob(
        &mut x,
        EE_SCREENS_SEOB_OP_UNIT_TYPES,
        &mut Statement { types: &mut out, ..Default::default() },
        &mut [1, 0, 0, 0],
        &mut [0.0; 4],
    );
    assert_eq!(r, Some(2));
    assert_eq!(out, [30, 0, 0, 0], "only i0 written");
}

// ---- the trigger screen and the trigger tab

#[test]
fn trigger_values_and_wrappers() {
    let (r, fake) =
        with(&[(EE_SCREENS_SETRX_GET + 5, 3)], |x| setr(x, EE_SCREENS_SETR_OP_GET, [0; 3], &mut [1, 9, 0, 0]));
    assert_eq!(r, Some(3), "past the counts: the effects'");
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_TRIGGER, EE_SCREENS_SETRX_GET + 5]);
    let (_, fake) = with(&[], |x| setr(x, EE_SCREENS_SETR_OP_SET, [0; 3], &mut [1, 4, 1, 0]));
    assert_eq!(fake.ops(), [EE_SCREENS_SEETX_TRIGGER], "the counts are not set");
    let (r, fake) = with(&[(EE_SCREENS_SETRX_EFFECT_INDEX, 6)], |x| {
        setr(x, EE_SCREENS_SETR_OP_ENTRY, [0; 3], &mut [1, 1, 2, EE_SCREENS_SETR_W_VALUE])
    });
    assert_eq!(r, Some(6));
    assert_eq!(fake.seen[1].i[0], 2);
    let (r, _) = with(&[], |x| setr(x, EE_SCREENS_SETR_OP_ENTRY, [0; 3], &mut [1, 0, 2, 9]));
    assert_eq!(r, Some(1));
    let (r, _) =
        with(&[(EE_SCREENS_SETRX_CONDITION, 0)], |x| setr(x, EE_SCREENS_SETR_OP_ENTRY, [0; 3], &mut [1, 0, 2, 9]));
    assert_eq!(r, Some(0));
    let (r, _) =
        with(&[(EE_SCREENS_SEETX_TRIGGER, 0)], |x| setr(x, EE_SCREENS_SETR_OP_EXISTS, [0; 3], &mut [1, 0, 0, 0]));
    assert_eq!(r, Some(0));
    let (r, _) = with(&[], |x| setr(x, EE_SCREENS_SETR_OP_EXISTS, [0; 3], &mut [1, 0, 0, 0]));
    assert_eq!(r, Some(1));
    let (r, _) = with(&[], |x| setr(x, u32::MAX, [0; 3], &mut [0; 4]));
    assert_eq!(r, None);
}

#[test]
fn the_trigger_texts_go_both_ways() {
    let (_, fake) = with(&[], |x| setr(x, EE_SCREENS_SETR_OP_TEXTS_FROM_SCREEN, [0; 3], &mut [1, 0, 0, 0]));
    assert_eq!(
        fake.ops(),
        [
            EE_SCREENS_SEETX_TRIGGER,
            EE_SCREENS_TRGX_R_TRIGGER_NAME,
            EE_SCREENS_SETRX_SET_NAME,
            EE_SCREENS_TRGX_R_TRIGGER_DESCRIPTION,
            EE_SCREENS_SETRX_SET_TEXT
        ]
    );
    assert_eq!(fake.seen[4].text, format!("t{EE_SCREENS_TRGX_R_TRIGGER_DESCRIPTION}").into_bytes());
    let (_, fake) = with(&[], |x| setr(x, EE_SCREENS_SETR_OP_TEXTS_TO_SCREEN, [0; 3], &mut [1, 0, 0, 0]));
    let updates = fake.of(EE_SCREENS_TRGX_R_SET_TRIGGER_TEXT);
    assert_eq!(updates.len(), 2);
    assert_eq!(updates[0].i[1], 0);
    assert_eq!(updates[1].i[1], 1);
}

#[test]
fn a_trigger_jump_selects_the_target_before_switching_pages() {
    // condition 0 not an object condition, 1 one: the object conditions' first is 1
    let (_, fake) = with(&[(EE_SCREENS_SETRX_CONDITION_COUNT, 3), (EE_SCREENS_SETRX_CONDITION_IS_OBJECT, 0)], |x| {
        trigger_jump(x, 0, 1);
        None
    });
    let ops = fake.ops();
    assert_eq!(ops[0], EE_SCREENS_SETRX_TRIGGER_TAB);
    assert_eq!(fake.of(EE_SCREENS_SETRX_CONDITION_IS_OBJECT).len(), 3);
    let Some((screen, entry)) = crate::screens::editor_trigger::trigger_jump(0, 1, 3, 3) else {
        assert_eq!(*ops.last().unwrap(), EE_SCREENS_SETRX_CONDITION_IS_OBJECT);
        return;
    };
    assert_eq!(ops[ops.len() - 2..], [EE_SCREENS_TRGX_R_SETS_SUB_SELECT, EE_SCREENS_TRGX_R_SETS_CALL,]);
    assert_eq!(fake.of(EE_SCREENS_TRGX_R_SETS_CALL)[0].i[..2], [8, 0x7d0 + screen as i32]);
    assert_eq!(fake.of(EE_SCREENS_TRGX_R_SETS_SUB_SELECT)[0].i[..2], [screen as i32, entry as u32 as i32]);
}

#[test]
fn the_views_leave_and_enter() {
    let (_, fake) = with(&[], |x| sets(x, EE_SCREENS_SETS_OP_VIEW, [1, 0, 0], &mut [0; 4], &mut [0.0; 4]));
    assert_eq!(
        fake.ops(),
        [
            EE_SCREENS_SETSX_SET_GAME_VIEW,
            EE_SCREENS_SETSX_CLEAR_529066,
            EE_SCREENS_SETSX_CLEAR_FOLLOWING,
            EE_SCREENS_SETSX_CLEAR_529068,
            EE_SCREENS_SETSX_MINIMAP,
            EE_SCREENS_SETSX_REDRAW_ALL,
        ]
    );
    assert_eq!(fake.seen[0].f[3], 606.0);
    let (_, fake) = with(&[(EE_SCREENS_SETSX_MINIMAP, 1)], |x| {
        sets(x, EE_SCREENS_SETS_OP_VIEW, [1, 0, 0], &mut [1, 0, 0, 0], &mut [0.0; 4])
    });
    let ops = fake.ops();
    assert_eq!(
        ops[..3],
        [EE_SCREENS_SETSX_GAME_VIEW_RECT, EE_SCREENS_SETSX_SET_GAME_VIEW, EE_SCREENS_SETSX_CLEAR_529066]
    );
    assert!(ops.ends_with(&[EE_SCREENS_SETSX_MINIMAP_REFRESH, EE_SCREENS_SETSX_REDRAW_ALL]));
    assert_eq!(fake.seen[1].f, [0.0, 0.0, crate::screens::editor_form::editor_width(), 447.0]);
}

// ---- the area screen

#[test]
fn the_area_loads_into_the_screen() {
    let mut i = [2, 0, 0, 0];
    let mut f = [0.0f32; 4];
    let (r, fake) =
        with(&[(EE_SCREENS_SEARX_ANCHOR_X, 5), (EE_SCREENS_SEARX_HAS, 3), (EE_SCREENS_SEARX_SELECT_MODE, 1)], |x| {
            sear(x, EE_SCREENS_SEAR_OP_LOAD, &mut i, &mut f)
        });
    assert_eq!(r, Some(1));
    assert_eq!(f, [0.0, 0.0, 7.5, 0.0]);
    assert_eq!(i, [1, 5, 0, 3]);
    let ops = fake.ops();
    assert_eq!(ops[..3], [EE_SCREENS_SEARX_AREA, EE_SCREENS_SEETX_TRIGGER_CALL, EE_SCREENS_SEARX_NAME]);
    assert_eq!(*ops.last().unwrap(), EE_SCREENS_SEARX_SELECT_MODE);
    let (r, fake) =
        with(&[(EE_SCREENS_SEARX_AREA, 0)], |x| sear(x, EE_SCREENS_SEAR_OP_LOAD, &mut [2, 0, 0, 0], &mut [0.0; 4]));
    assert_eq!((r, fake.ops()), (Some(0), vec![EE_SCREENS_SEARX_AREA]));
}

#[test]
fn the_area_stores_the_mode_even_without_a_combo() {
    let (_, fake) = with(&[], |x| sear(x, EE_SCREENS_SEAR_OP_STORE, &mut [2, 1, 0, 0], &mut [0.0; 4]));
    let mode = fake.of(EE_SCREENS_SEARX_SET_SELECT_MODE);
    assert_eq!(mode[0].i[0], 1);
}

#[test]
fn the_pick_and_the_ground_reset_their_coordinates() {
    let mut i = [1, 0, 0, 0];
    let (r, fake) = with(&[(EE_SCREENS_SEARX_PICK, 1), (EE_SCREENS_SEARX_X, 4), (EE_SCREENS_SEARX_Y, 6)], |x| {
        sear(x, EE_SCREENS_SEAR_OP_PICK, &mut i, &mut [0.0; 4])
    });
    assert_eq!((r, i[1], i[2]), (Some(1), 4, 6));
    assert_eq!(
        fake.ops(),
        [
            EE_SCREENS_SEARX_XY_RESET,
            EE_SCREENS_SEARX_POINT,
            EE_SCREENS_SEARX_PICK,
            EE_SCREENS_SEARX_X,
            EE_SCREENS_SEARX_Y
        ]
    );
    let (_, fake) = with(&[], |x| sear(x, EE_SCREENS_SEAR_OP_GROUND, &mut [0; 4], &mut [0.0; 4]));
    assert_eq!(fake.of(EE_SCREENS_SEARX_SOLVE)[0].p0, handle(EE_SCREENS_SEARX_TILE_AT));
    let (r, _) = with(&[(EE_SCREENS_SEARX_LBUTTON_DOWN, 1), (EE_SCREENS_SEARX_LBUTTON_UNPRESSED, 1)], |x| {
        sear(x, EE_SCREENS_SEAR_OP_LBUTTON, &mut [0; 4], &mut [0.0; 4])
    });
    assert_eq!(r, Some(5));
}

#[test]
fn ending_the_drag_restores_the_window_bounds() {
    let mut f = [0.0f32; 4];
    let (_, fake) = with(&[], |x| sear(x, EE_SCREENS_SEAR_OP_PAINT_END, &mut [0; 4], &mut f));
    assert_eq!(
        fake.ops(),
        [
            EE_SCREENS_SEARX_BOUNDS_WINDOW,
            EE_SCREENS_SEARX_WINDOW_WIDTH,
            EE_SCREENS_SEARX_WINDOW_HEIGHT,
            EE_SCREENS_SEARX_SET_EDGES,
        ]
    );
    // the window less one
    assert_eq!(fake.of(EE_SCREENS_SEARX_SET_EDGES)[0].f, [0.0, 0.0, 1023.0, 767.0]);
}

#[test]
fn the_paint_begins_with_the_view_less_one() {
    let (_, fake) = with(&[], |x| sear(x, EE_SCREENS_SEAR_OP_PAINT_BEGIN, &mut [0; 4], &mut [0.0; 4]));
    assert_eq!(fake.of(EE_SCREENS_SEARX_SET_EDGES)[0].f, [10.0, 20.0, 1033.0, 466.0]);
    assert_eq!(fake.ops()[0], EE_SCREENS_SEARX_BOUNDS_VIEW);
}

#[test]
fn typed_statement_preserves_long_text_and_full_width_handles() {
    let bytes: Vec<_> = (0..513).map(|n| n as u8).collect();
    let mut capacities = Vec::new();
    let mut host = |op, call: &mut Statement<'_>, _: &mut [i32; 4], _: &mut [f32; 4]| match op {
        EE_SCREENS_SEETX_OBJECT => call.found(usize::MAX - 1),
        EE_SCREENS_SEETX_OBJECT_NAME => {
            assert_eq!(call.args[0], usize::MAX - 1);
            capacities.push(call.output.len());
            call.write(&bytes)
        }
        EE_SCREENS_SEOBX_SET_NAME => {
            assert_eq!(call.input, bytes.as_slice());
            0
        }
        _ => panic!("unexpected statement"),
    };
    let object = find(&mut host, EE_SCREENS_SEETX_OBJECT, 0, 0, [0; 4]);
    let name = text(&mut host, EE_SCREENS_SEETX_OBJECT_NAME, object, 0, [0; 3]);
    assert_eq!(name, bytes);
    put(&mut host, EE_SCREENS_SEOBX_SET_NAME, object, &name, [0; 3]);
    assert_eq!(capacities, [256, 513]);
}

#[test]
fn name_sort_compares_bytes_up_to_the_first_nul() {
    assert!(!mbs_less(b"same\0a", b"same\0b"));
    assert!(mbs_less(b"ab\0z", b"abc"));
    assert!(mbs_less("é".as_bytes(), "ë".as_bytes()));
}

#[test]
fn effect_object_ids_are_borrowed_and_replacement_can_be_empty() {
    let mut received = Vec::new();
    let mut host = |op, request: &mut Statement<'_>, i: &mut [i32; 4], _: &mut [f32; 4]| {
        assert_eq!(op, EE_SCREENS_SEETX_SET_OBJECTS);
        assert_eq!(request.args[0], 27);
        assert_eq!(i[0] as usize, request.ids.len());
        received.push(request.ids.to_vec());
        0
    };
    for ids in [&[5, 9, u32::MAX][..], &[]] {
        let mut request = Statement { args: [0, 27, 0], ids, ..Default::default() };
        assert_eq!(
            seet(
                &mut host,
                false,
                EE_SCREENS_SEET_OP_SET_OBJECTS,
                &mut request,
                &mut [0, 0, ids.len() as i32, 0],
                &mut [0.0; 4]
            ),
            Some(0)
        );
    }
    assert_eq!(received, [vec![5, 9, u32::MAX], vec![]]);
}
