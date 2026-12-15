use super::*;

/// The `n`th string of the language table: its id and text.
fn present(n: usize) -> (u16, &'static str) {
    (0..=u16::MAX).filter_map(|i| ee_base::util::strings::resource_string(i).map(|t| (i, t))).nth(n).unwrap()
}

#[test]
fn atoi_is_the_crt_s() {
    assert_eq!(atoi(b"42"), 42);
    assert_eq!(atoi(b"  -17x"), -17);
    assert_eq!(atoi(b"+8"), 8);
    assert_eq!(atoi(b"\t\n 3 4"), 3);
    assert_eq!(atoi(b""), 0);
    assert_eq!(atoi(b"abc"), 0);
    assert_eq!(atoi(b"2147483648"), i32::MIN);
    assert_eq!(atoi(b"-"), 0);
}

#[test]
fn strings_differ_as_platmbscmp() {
    let differs = |a: &[u8], b: &[u8]| ee_base::ustring::compare(a, b) != 0;
    assert!(!differs(b"abc", b"abc"));
    assert!(differs(b"abc", b"abd"));
    assert!(differs(b"", b"a"));
    // the comparison stops at a NUL, as the C strings did
    assert!(!differs(b"ab\0c", b"ab"));
}

#[test]
fn resource_strings_are_the_table_s() {
    let (id, text) = present(0);
    assert_eq!(resource_string(id as i64), Some(text.as_bytes()));
    // the id is cut to 16 bits, as GetString's (uint16_t) cast
    assert_eq!(resource_string(id as i64 + 0x10000), resource_string(id as i64));
    let missing = (0..=u16::MAX).find(|&i| ee_base::util::strings::resource_string(i).is_none()).unwrap();
    assert_eq!(resource_string(missing as i64), None);
}

#[test]
fn wide_strings_read_and_assign_in_place() {
    let mut text = CallText::default();
    assert!(text.bytes().is_empty());
    text.assign_bytes(b"hello");
    assert_eq!(text.bytes(), b"hello");
    text.with_wide(|wide| {
        wide.assign_bytes(b"bye\0rest");
        assert_eq!(wide.length(), 3);
    });
    assert_eq!(text.bytes(), b"bye");
    assert!(CppWide::null().bytes().is_empty());
}

fn head<'a>(scope: &'a crate::sim_world::WorldScope, text: &str) -> FormCallHead<'a> {
    let mut call = FormCallHead::new(scope);
    call.text.assign_bytes(text.as_bytes());
    call
}

#[test]
fn call_text_is_copied_before_the_next_operation() {
    let scope = crate::sim_world::WorldScope::read();
    let mut h = head(&scope, "first");
    let line = h.text.bytes().to_vec();
    h.text.assign_bytes(b"second\0ignored");
    assert_eq!(line, b"first");
    assert_eq!(h.text.bytes(), b"second");
}

#[test]
fn cursor_snapshot_preserves_the_previous_target() {
    let token = ee_sim::world::WorldRead::unpublished();
    let mut read = EeScreensCursorRead::empty(&token);
    let previous = read.target;
    let mut item = 0u8;
    let target = core::ptr::from_mut(&mut item).cast::<c_void>();
    read.target = target;
    assert!(previous.is_null());
    assert_eq!(read.target, target);
}

#[test]
fn nested_form_actions_own_independent_buffers() {
    let scope = crate::sim_world::WorldScope::read();
    let mut outer = head(&scope, "first");
    {
        let scope = crate::sim_world::WorldScope::read();
        let mut inner = head(&scope, "second");
        let replacement = "abc".repeat(512);
        inner.text.with_wide(|text| text.assign_bytes(replacement.as_bytes()));
        assert_eq!(outer.text.bytes(), b"first");
        assert_eq!(inner.text.bytes(), replacement.as_bytes());
    }
    outer.text.assign_bytes(b"new text");
    assert_eq!(outer.text.bytes(), b"new text");
}

#[test]
fn a_string_op_falls_through_for_a_missing_string() {
    let scope = crate::sim_world::WorldScope::read();
    let mut h = head(&scope, "kept");
    let mut io = EeScreensMainFormIo::default();
    let missing = (0..=u16::MAX).find(|&i| ee_base::util::strings::resource_string(i).is_none()).unwrap();
    assert_eq!(main_form(&mut h, EE_SCREENS_MF_OP_TEXT_STRING, missing as i64, 0, &mut io), None);
    assert_eq!(h.text.bytes(), b"kept");
    let (id, text) = present(1);
    assert_eq!(main_form(&mut h, EE_SCREENS_MF_OP_TEXT_STRING, id as i64, 0, &mut io), Some(0));
    assert_eq!(h.text.bytes(), text.as_bytes());
}

#[test]
fn the_toolkit_ops_answer_zero_without_a_form() {
    let scope = crate::sim_world::WorldScope::read();
    let mut h = head(&scope, "");
    let mut io = EeScreensMainFormIo::default();
    for op in [
        EE_SCREENS_MF_OP_LABEL_INT,
        EE_SCREENS_MF_OP_LABEL_DIFFERS,
        EE_SCREENS_MF_OP_INFO_HAS_TEXT,
        EE_SCREENS_MF_OP_INFO_HAS_PORTRAIT,
        EE_SCREENS_MF_OP_MOUSE_CAPTURED,
        crate::screens::mouse_modes::EE_SCREENS_MF_OP_MD_CAPTURED,
        EE_SCREENS_MF_OP_FORM_VISIBLE,
        EE_SCREENS_MF_OP_BASE_COPY_DATA,
        EE_SCREENS_MF_OP_ALL_DIRTY,
    ] {
        assert_eq!(main_form(&mut h, op, 1, 1, &mut io), Some(0), "op {op}");
    }
    // an op the C++ answers
    assert_eq!(main_form(&mut h, EE_SCREENS_MF_OP_POPULATION, 0, 0, &mut io), None);
}

#[test]
fn the_view_rectangle_is_zero_before_the_viewport_is_registered() {
    let scope = crate::sim_world::WorldScope::read();
    let mut h = head(&scope, "");
    let mut io = EeScreensMainFormIo::default();
    io.f[..4].fill(9.0);
    // SAFETY: h holds a live text record and no form is required for the viewport.
    assert_eq!(main_form(&mut h, EE_SCREENS_MF_OP_VIEW_RECT, 0, 0, &mut io), Some(0));
    assert_eq!(io.f[..4], [0.0; 4]);
}

#[test]
fn the_cursor_reads_answer_zero_without_units() {
    use crate::screens::cursor::*;
    let token = ee_sim::world::WorldRead::unpublished();
    let read = EeScreensCursorRead::empty(&token);
    let mut f = [1.0f32; 3];
    for op in [
        EE_SCREENS_CURSOR_OP_FIRST,
        EE_SCREENS_CURSOR_OP_T_KIND,
        EE_SCREENS_CURSOR_OP_T_HP,
        EE_SCREENS_CURSOR_OP_T_ATTACK,
        EE_SCREENS_CURSOR_OP_SEL_COUNT,
        EE_SCREENS_CURSOR_OP_SEL_CARGO,
    ] {
        assert_eq!(cursor(&read, op, 0, 0, &mut f), Some(0), "op {op}");
    }
    // the owner of no target is no player: "not ours", and no war with nobody
    assert_eq!(cursor(&read, EE_SCREENS_CURSOR_OP_T_OWNER, 0, 0, &mut f), Some(0));
    assert_eq!(cursor(&read, EE_SCREENS_CURSOR_OP_SEL_POSITION, 0, 0, &mut f), Some(0));
    assert_eq!(f, [0.0; 3]);
    // the method tests stay the C++'s
    assert_eq!(cursor(&read, EE_SCREENS_CURSOR_OP_CAN_HEAL, 0, 0, &mut f), None);
}

#[test]
fn the_main_groups_button_ops_pass_the_others_on() {
    use crate::screens::main_group::*;
    assert_eq!(main_group(EE_SCREENS_MGR_OP_UI_STATE, 0, 0), None);
    assert_eq!(main_group(EE_SCREENS_MGR_OP_COPY_BITMAPS, 1, 2), Some(0));
    assert_eq!(main_group(EE_SCREENS_MGR_OP_BUTTON_TECH, 1, 0), Some(EE_SCREENS_MGR_COMMAND));
}

#[test]
fn the_status_box_starts_with_no_assigned_attribute_slots() {
    let fields = crate::screens::main_form_fields::EeScreensStatusBoxFields::default();
    assert_eq!(fields.mAttributes, [-1; 14]);
    assert_eq!((fields.mArmorAttributeCount, fields.mAttributeCount), (0, 0));
    assert!(!fields.mIsResourceShown);
}

#[test]
fn replacing_a_group_preserves_only_in_flight_status_updates() {
    use crate::screens::main_form_fields::EEUIFMGMainGroup;
    use crate::screens::status_box::*;
    let make_group = || Box::new(EEUIFMGMainGroup { fields: Default::default(), owner: 0, status: Default::default() });
    let mut group = make_group();
    let previous = std::sync::Arc::downgrade(&group.status);
    let mut fill = BoxCallHead::default();
    fill.o.mBox = group.status.clone();
    let field = EE_SCREENS_BOX_FIELD_ATTRIBUTES + 2;
    assert_eq!(status_box(&mut fill, EE_SCREENS_BOX_OP_SET, field, 42, 0), Some(0));
    let mut refresh = BoxCallHead::default();
    refresh.o.mBox = group.status.clone();
    drop(fill);
    group = make_group();
    assert_eq!(status_box(&mut refresh, EE_SCREENS_BOX_OP_GET, field, 0, 0), Some(42));
    assert_eq!(group.status.lock().unwrap().mAttributes[2], -1);
    drop(refresh);
    assert!(previous.upgrade().is_none());
}

#[test]
fn the_status_box_fields_and_formats() {
    use crate::screens::status_box::*;
    let mut call = BoxCallHead::default();
    call.text.assign_bytes(b"x\0ignored");
    assert_eq!(call.text.bytes(), b"x");
    let op = status_box;
    assert_eq!(op(&mut call, EE_SCREENS_BOX_OP_SET, EE_SCREENS_BOX_FIELD_COUNT, 5, 0), Some(0));
    assert_eq!(op(&mut call, EE_SCREENS_BOX_OP_SET, EE_SCREENS_BOX_FIELD_ATTRIBUTES + 3, 9, 0), Some(0));
    assert_eq!(op(&mut call, EE_SCREENS_BOX_OP_SET, EE_SCREENS_BOX_FIELD_RESOURCE_SHOWN, 2, 0), Some(0));
    assert_eq!(op(&mut call, EE_SCREENS_BOX_OP_GET, EE_SCREENS_BOX_FIELD_COUNT, 0, 0), Some(5));
    assert_eq!(op(&mut call, EE_SCREENS_BOX_OP_GET, EE_SCREENS_BOX_FIELD_ATTRIBUTES + 3, 0, 0), Some(9));
    assert_eq!(op(&mut call, EE_SCREENS_BOX_OP_GET, EE_SCREENS_BOX_FIELD_RESOURCE_SHOWN, 0, 0), Some(1));
    for (fmt, b, c, want) in [
        (EE_SCREENS_BOX_FMT_PAIR, 3, 40, "3/40"),
        (EE_SCREENS_BOX_FMT_BONUS, 2, 0, "+ 2"),
        (EE_SCREENS_BOX_FMT_SUM, -1, 7, "-1+7"),
        (EE_SCREENS_BOX_FMT_ONE, 12, 0, "12"),
        (EE_SCREENS_BOX_FMT_EMPTY, 1, 1, ""),
    ] {
        assert_eq!(op(&mut call, EE_SCREENS_BOX_OP_FORMAT, fmt, b, c), Some(0));
        assert_eq!(call.text.bytes(), want.as_bytes());
    }
    // the C++'s ops (the unit's, the bars', the bitmaps')
    assert_eq!(op(&mut call, EE_SCREENS_BOX_OP_NAME, 0, 0, 0), None);
    assert_eq!(call.o.mBox.lock().unwrap().mAttributeCount, 5);
}

#[test]
fn the_main_game_events_ops_on_the_form_record() {
    use crate::screens::main_form_fields::*;
    use crate::screens::main_game::*;
    let form = crate::screens::world_form::register_hud(
        crate::screens::world_form::FormSpec { form_id: crate::iced_ui::FORM_MAIN_GAME, ..Default::default() },
        crate::sim_world::cell(),
        Default::default(),
    );
    with_fields(form as usize, |fields| fields.mUIState = 6);
    assert_eq!(main_game(form, EE_SCREENS_GAME_MG_UI_STATE, 0), Some(6));
    assert_eq!(main_game(form, EE_SCREENS_GAME_MG_CURSOR_LOCK, 1), Some(0));
    assert_eq!(main_game(form, EE_SCREENS_GAME_MG_CURRENT_GROUP, 3), Some(0));
    assert_eq!(with_fields(form as usize, |f| (f.mIsCursorLocked, f.mCurrentGroup)), Some((true, 3)));
    // no form: the C++'s (never asked so); (the dialog test reads the world's views: a live game only)
    assert_eq!(main_game(core::ptr::null_mut(), EE_SCREENS_GAME_MG_UI_STATE, 0), None);
    assert_eq!(main_game(form, EE_SCREENS_GAME_MG_CLEAR_GHOSTS, 0), None);
    crate::screens::world_form::get(form).unwrap().unregister();
    remove_objects(form as usize);
    assert_eq!(main_game(form, EE_SCREENS_GAME_MG_UI_STATE, 0), None);
}
