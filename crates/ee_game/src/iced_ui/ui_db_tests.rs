use super::*;

fn repo_text(name: &str) -> Option<Vec<u8>> {
    let ext = ee_data::content::text_extension(name.as_bytes())?;
    std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../../data/db/{name}{ext}"))).ok()
}

#[test]
fn controls_take_their_font_record_and_scaling_from_the_tables() {
    let db = UiDb::repo();
    // form 18 (chat pop-up): the title is tahoma_16_bold scaled to its control
    assert_eq!(db.control_font("chat_title"), Ok(ControlFont::tahoma(16, true, FontScale::Control)));
    assert_eq!(db.control_at(18, 0).map(|c| c.alignment), Ok(2));
    assert_eq!(db.control_font_at(18, 0), db.control_font("chat_title"));
    // a combo box scales to the window (a control with lines of text)
    let combo = db.control("chat_text_edit_box").unwrap();
    assert_eq!(combo.border, 2);
    // the civilization builder's bonus lists: user-defined, scaled to the window by CreateUserDefinedControl
    assert_eq!(db.control_font("cb_available_bonuses_list_box").map(|f| f.scale), Ok(FontScale::Window));
    // an unscaled control keeps the table's size; the shadow is the record's mStyle10
    assert_eq!(db.control_font("si_title"), Ok(ControlFont::tahoma(24, false, FontScale::Table)));
    assert_eq!(db.font("tahoma_12_shadow").map(|f| (f.px, f.bold, f.shadow)), Some((12, true, true)));
    assert_eq!(db.font("times_new_roman36_bold").map(|f| f.face), Some(Face::Serif));
    assert_eq!(db.font("no_font"), None);
    // forms: their designed size
    assert_eq!(db.form(11).map(|f| (f.designed_width, f.designed_height)), Some((1600.0, 1200.0)));
    assert_eq!(db.form(18).map(|f| f.designed_height), Some(600.0));
}

#[test]
fn unknown_controls_and_fontless_controls_are_errors() {
    let db = UiDb::repo();
    assert!(db.control_font("no_such_control").unwrap_err().contains("no_such_control"));
    // form 11's plain bitmap buttons have no font
    let fontless = db.controls.iter().find(|c| c.font == 0).expect("a control without a font");
    assert_eq!(db.record_font(fontless), None);
    assert!(db.control_at(18, 99).is_err());
}

#[test]
fn an_edited_table_reaches_the_screens_at_run_time() {
    // the tables are read when the runtime loads them, not built into the binary: an edit to Data/db/dbuifonts.csv
    // (tahoma_16_bold made 20 px, not bold, shadowed) changes the control's font
    let db = UiDb::load(|name| {
        let text = repo_text(name)?;
        if name != "dbuifonts" {
            return Some(text);
        }
        let s = String::from_utf8(text).ok()?;
        let line = s.lines().find(|l| l.contains(",tahoma_16_bold,"))?.to_owned();
        let mut cells: Vec<&str> = line.split(',').collect();
        // row,id,mFontName,mStringID,mSize,mQuality,mBold,mItalic,mUnderline,mStyle10,mStyle08
        cells[4] = "20";
        cells[6] = "0";
        cells[9] = "1";
        Some(s.replace(&line, &cells.join(",")).into_bytes())
    })
    .unwrap();
    let f = db.control_font("chat_title").unwrap();
    assert_eq!((f.px, f.bold, f.shadow, f.scale), (20, false, true, FontScale::Control));
}

#[test]
fn a_missing_or_broken_table_fails_with_its_name() {
    let err = UiDb::load(|name| if name == "dbuifonts" { None } else { repo_text(name) }).unwrap_err();
    assert!(err.contains("dbuifonts"), "{err}");
    let err = UiDb::load(|name| {
        let text = repo_text(name)?;
        Some(if name == "dbuicontrols" {
            String::from_utf8(text).ok()?.replace(",tahoma_14,", ",no_such_font,").into_bytes()
        } else {
            text
        })
    })
    .unwrap_err();
    assert!(err.contains("no_such_font"), "{err}");
    let missing = std::env::temp_dir().join("ee_ui_db_missing_dir");
    assert!(UiDb::load_dir(&missing).is_err());
}

#[test]
fn no_remaining_toolkit_form_uses_a_database_lifecycle_event() {
    let table = spec::table("dbuiformevents");
    let bytes = Content::new(Box::new(repo_text)).compile(table).map_err(failure).unwrap();
    for rec in records(table, &bytes).unwrap() {
        let event = field(table, rec, "mEventID").unwrap() as i32;
        if event >= 0 {
            let form = field(table, rec, "mOwnerID").unwrap();
            assert!(!crate::iced_ui::creates_toolkit_form(form), "form {form} event {event}");
        }
    }
}

#[test]
fn only_gameplay_needs_a_form_from_the_retail_database() {
    let db = UiDb::repo();
    let mut live: Vec<_> = db.forms.keys().copied().filter(|&id| crate::iced_ui::creates_toolkit_form(id)).collect();
    live.sort_unstable();
    assert_eq!(live, [11]);
}
