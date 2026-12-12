use super::*;

/// A `UWideString` in place.
fn wide(text: &str) -> CppWide {
    CppWide::from_bytes(text.as_bytes())
}

fn free(w: &mut CppWide) {
    unsafe { w.free() };
}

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
    let differs = |a: &[u8], b: &[u8]| {
        let (a, b) = (ee_base::plat_ui::font::c_terminated(a), ee_base::plat_ui::font::c_terminated(b));
        // SAFETY: two NUL-terminated strings.
        unsafe { ee_base::plat_core::string::PlatMbsCmp(a.as_ptr(), b.as_ptr()) != 0 }
    };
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
    let mut w = wide("hello");
    assert_eq!(unsafe { wide_bytes(&w) }, b"hello");
    unsafe { wide_assign(&mut w, b"bye\0rest") };
    assert_eq!(unsafe { wide_bytes(&w) }, b"bye");
    assert_eq!(unsafe { (*w.rec).length }, 3);
    free(&mut w);
    for handle in [core::ptr::null(), &CppWide::null()] {
        // SAFETY: both the null pointer and the live empty handle are valid inputs.
        assert!(unsafe { wide_bytes(handle) }.is_empty());
    }
}

fn head(text: &str) -> FormCallHead {
    // SAFETY: the objects are pointers and a number, all zero.
    FormCallHead { o: unsafe { core::mem::zeroed() }, text: wide(text) }
}

#[test]
fn the_held_text_goes_both_ways() {
    let mut h = head("old");
    let mut io = EeScreensMainFormIo::default();
    let t = b"new text";
    let r = unsafe { main_form(&mut h, EE_SCREENS_MF_OP_TEXT_SET, t.len() as i64, t.as_ptr() as i64, &mut io) };
    assert_eq!(r, Some(0));
    assert_eq!(unsafe { main_form(&mut h, EE_SCREENS_MF_OP_TEXT_GET, 0, 0, &mut io) }, Some(8));
    let mut out = [0u8; 3];
    assert_eq!(unsafe { main_form(&mut h, EE_SCREENS_MF_OP_TEXT_GET, 3, out.as_mut_ptr() as i64, &mut io) }, Some(8));
    assert_eq!(&out, b"new");
    free(&mut h.text);
}

#[test]
fn a_string_op_falls_through_for_a_missing_string() {
    let mut h = head("kept");
    let mut io = EeScreensMainFormIo::default();
    let missing = (0..=u16::MAX).find(|&i| ee_base::util::strings::resource_string(i).is_none()).unwrap();
    assert_eq!(unsafe { main_form(&mut h, EE_SCREENS_MF_OP_TEXT_STRING, missing as i64, 0, &mut io) }, None);
    assert_eq!(unsafe { wide_bytes(&h.text) }, b"kept");
    let (id, text) = present(1);
    assert_eq!(unsafe { main_form(&mut h, EE_SCREENS_MF_OP_TEXT_STRING, id as i64, 0, &mut io) }, Some(0));
    assert_eq!(unsafe { wide_bytes(&h.text) }, text.as_bytes());
    free(&mut h.text);
}

#[test]
fn the_toolkit_ops_answer_zero_without_a_form() {
    let mut h = head("");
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
        assert_eq!(unsafe { main_form(&mut h, op, 1, 1, &mut io) }, Some(0), "op {op}");
    }
    // an op the C++ answers
    assert_eq!(unsafe { main_form(&mut h, EE_SCREENS_MF_OP_POPULATION, 0, 0, &mut io) }, None);
    free(&mut h.text);
}

#[test]
fn the_view_rectangle_is_zero_before_the_viewport_is_registered() {
    let mut h = head("");
    let mut io = EeScreensMainFormIo::default();
    io.f[..4].fill(9.0);
    // SAFETY: h holds a live text record and no form is required for the viewport.
    assert_eq!(unsafe { main_form(&mut h, EE_SCREENS_MF_OP_VIEW_RECT, 0, 0, &mut io) }, Some(0));
    assert_eq!(io.f[..4], [0.0; 4]);
    free(&mut h.text);
}

#[test]
fn the_cursor_reads_answer_zero_without_units() {
    use crate::screens::cursor::*;
    let read = EeScreensCursorRead {
        player: core::ptr::null_mut(),
        group: core::ptr::null_mut(),
        first: core::ptr::null_mut(),
        target: core::ptr::null_mut(),
    };
    let mut f = [1.0f32; 3];
    for op in [
        EE_SCREENS_CURSOR_OP_FIRST,
        EE_SCREENS_CURSOR_OP_T_KIND,
        EE_SCREENS_CURSOR_OP_T_HP,
        EE_SCREENS_CURSOR_OP_T_ATTACK,
        EE_SCREENS_CURSOR_OP_SEL_COUNT,
        EE_SCREENS_CURSOR_OP_SEL_CARGO,
    ] {
        assert_eq!(unsafe { cursor(&read, op, 0, 0, &mut f) }, Some(0), "op {op}");
    }
    // the owner of no target is no player: "not ours", and no war with nobody
    assert_eq!(unsafe { cursor(&read, EE_SCREENS_CURSOR_OP_T_OWNER, 0, 0, &mut f) }, Some(0));
    assert_eq!(unsafe { cursor(&read, EE_SCREENS_CURSOR_OP_SEL_POSITION, 0, 0, &mut f) }, Some(0));
    assert_eq!(f, [0.0; 3]);
    // the method tests stay the C++'s
    assert_eq!(unsafe { cursor(&read, EE_SCREENS_CURSOR_OP_CAN_HEAL, 0, 0, &mut f) }, None);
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
fn the_status_box_fields_and_formats() {
    use crate::screens::status_box::*;
    let mut r = crate::screens::main_form_fields::EeScreensStatusBoxFields::default();
    let mut call = BoxCallHead {
        o: crate::screens::hud_fields::EeScreensStatusBoxCallObjects {
            mBox: &mut r as *mut _ as *mut c_void,
            mUnit: core::ptr::null_mut(),
            mComplex: core::ptr::null_mut(),
        },
        text: wide("x"),
    };
    let op = |call: &mut BoxCallHead, op, a, b, c| unsafe { status_box(call, op, a, b, c) };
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
        assert_eq!(unsafe { wide_bytes(&call.text) }, want.as_bytes());
    }
    // the C++'s ops (the unit's, the bars', the bitmaps')
    assert_eq!(op(&mut call, EE_SCREENS_BOX_OP_NAME, 0, 0, 0), None);
    assert_eq!(r.mAttributeCount, 5);
    free(&mut call.text);
}

#[test]
fn the_main_game_events_ops_on_the_form_record() {
    use crate::screens::main_form_fields::*;
    use crate::screens::main_game::*;
    let mut object = [0u64; 64];
    let form = object.as_mut_ptr() as *mut c_void;
    // (the offset main_form_fields.rs' own test registers: the tests may run at once)
    let fields = unsafe { (form as *mut u8).add(0x40) } as *mut EeScreensMainFormFields;
    ee_screens_main_form_fields(form, fields);
    unsafe { (*fields).mUIState = 6 };
    assert_eq!(main_game(form, EE_SCREENS_GAME_MG_UI_STATE, 0), Some(6));
    assert_eq!(main_game(form, EE_SCREENS_GAME_MG_CURSOR_LOCK, 1), Some(0));
    assert_eq!(main_game(form, EE_SCREENS_GAME_MG_CURRENT_GROUP, 3), Some(0));
    unsafe {
        assert!((*fields).mIsCursorLocked);
        assert_eq!((*fields).mCurrentGroup, 3);
    }
    // no form: the C++'s (never asked so); (the dialog test reads the world's views: a live game only)
    assert_eq!(main_game(core::ptr::null_mut(), EE_SCREENS_GAME_MG_UI_STATE, 0), None);
    assert_eq!(main_game(form, EE_SCREENS_GAME_MG_CLEAR_GHOSTS, 0), None);
}
