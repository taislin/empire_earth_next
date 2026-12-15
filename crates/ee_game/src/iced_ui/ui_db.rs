//! The UI database's forms, fonts and controls for the iced screens (`dbuiforms`, `dbuifonts`, `dbuicontrols`),
//! read at run time from the game's `Data/db` and compiled by `ee_data`'s text compiler, as the toolkit's own tables
//! are (`gamecpp::db_text`): a font or control edited in `Data/db` reaches iced the next time the screens' runtime
//! starts, with the ids resolved to rows and every value checked by the same compiler.
//!
//! The runtime owns one [`UiDb`] (made on the first screen); each screen resolves the fonts it draws with from it
//! when its assets load. There is no copy of the tables in the binary.

use std::collections::HashMap;
use std::path::Path;

use ee_data::content::Content;
use ee_data::spec::{self, Table, Type};

use super::toolkit_text::{ControlFont, Face, FontScale};

/// The game's db folder below its data root (the toolkit finds its tables there: `db\dbuicontrols.dat` is served
/// as `Data/db/dbuicontrols.csv`).
pub const DB_DIR: &str = "Data/db";

/// One font record (`dbuifonts`: `mStringID` the face, `mSize`, `mBold`, `mStyle10` the drop shadow).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DbUiFontSpec {
    pub face: Face,
    pub px: u32,
    pub bold: bool,
    pub shadow: bool,
}

/// One form record (`dbuiforms`): the size it was designed at (its fonts scale by the window's height over it).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FormRecord {
    pub designed_width: f32,
    pub designed_height: f32,
}

/// What the iced screens read of a control record (`dbuicontrols`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ControlRecord {
    /// `mFormID`: the form's row.
    pub form: u32,
    pub form_index: u32,
    pub control_type: u32,
    pub border: i32,
    /// `mFontTableIndex`: the font's row (0: no font).
    pub font: u32,
    pub scale_to_control: bool,
    /// `mTextAlignment`: 0 left, 1 centred, any other right.
    pub alignment: i32,
    pub fit_rect_to_text: bool,
    pub text_rgb: [u8; 3],
    /// `mIsVisible`, `mStartChecked`.
    pub visible: bool,
    pub start_checked: bool,
    /// A slider's `mStartRange`, `mEndRange`, `mCurrentRange`.
    pub range: [i32; 3],
    /// `mStringTableBegin`, `mStringTableEnd`: the control's strings (0: none).
    pub strings: [i32; 2],
}

/// A control event (`dbuicontrolevents`): its control's row, its event id (`mEventID`), its trigger (`mEventType`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlEvent {
    pub control_row: u32,
    pub event_id: u32,
    pub trigger: u32,
}

/// The UI database's forms, fonts and controls.
#[derive(Clone, Debug, Default)]
pub struct UiDb {
    forms: HashMap<u32, FormRecord>,
    fonts: HashMap<u32, DbUiFontSpec>,
    font_ids: HashMap<String, u32>,
    controls: Vec<ControlRecord>,
    control_ids: HashMap<String, usize>,
    by_form_index: HashMap<(u32, u32), usize>,
    by_row: HashMap<u32, usize>,
    control_events: Vec<ControlEvent>,
}

/// A compiled table's records (the `Count` container: the row count, then the records).
fn records<'a>(t: &Table, bytes: &'a [u8]) -> Result<Vec<&'a [u8]>, String> {
    let size = t.record.size as usize;
    let count = bytes.get(..4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    match count {
        Some(n) if bytes.len() == 4 + n * size => Ok(bytes[4..].chunks_exact(size).collect()),
        _ => Err(format!("{}: compiled to {} bytes, not a row count and whole records", t.name, bytes.len())),
    }
}

/// A record's numeric field `name` (the first element), as the compiler wrote it.
fn field(t: &Table, rec: &[u8], name: &str) -> Result<u32, String> {
    let f = t.find_field(name).ok_or_else(|| format!("{}: no field {name}", t.name))?;
    let at = f.offset as usize;
    let raw = |n: usize| rec.get(at..at + n).ok_or_else(|| format!("{}: field {name} past the record", t.name));
    Ok(match f.ty {
        Type::U8 | Type::Bool => u32::from(raw(1)?[0]),
        Type::S8 => raw(1)?[0] as i8 as i32 as u32,
        Type::U16 => u32::from(u16::from_le_bytes(raw(2)?.try_into().expect("two bytes"))),
        Type::S16 => i16::from_le_bytes(raw(2)?.try_into().expect("two bytes")) as i32 as u32,
        Type::S32 | Type::U32 | Type::F32 => u32::from_le_bytes(raw(4)?.try_into().expect("four bytes")),
        Type::PairF32 | Type::Str => return Err(format!("{}: field {name} is not a number", t.name)),
    })
}

/// A record's numeric field `name` as a float (a float field's value, or an integer field's).
fn float(t: &Table, rec: &[u8], name: &str) -> Result<f32, String> {
    let bits = field(t, rec, name)?;
    Ok(match t.find_field(name).map(|f| f.ty) {
        Some(Type::F32) => f32::from_bits(bits),
        Some(Type::S8 | Type::S16 | Type::S32) => bits as i32 as f32,
        _ => bits as f32,
    })
}

/// The compiler's failure as text.
fn failure(e: ee_data::text::Failure) -> String {
    String::from_utf8_lossy(&e.text).into_owned()
}

impl UiDb {
    /// Compiles the three tables, each text read by `read` (a table's name, e.g. `dbuicontrols` -> its text).
    pub fn load(read: impl FnMut(&str) -> Option<Vec<u8>> + 'static) -> Result<UiDb, String> {
        let mut content = Content::new(Box::new(read));
        let mut compiled = |name: &str| -> Result<(&'static Table, Vec<u8>), String> {
            let t = spec::table(name);
            content.compile(t).map(|bytes| (t, bytes)).map_err(failure)
        };
        let mut db = UiDb::default();

        let (t, bytes) = compiled("dbuiforms")?;
        for (row, rec) in records(t, &bytes)?.into_iter().enumerate() {
            let height = float(t, rec, "mDesignedHeight")?;
            if height > 0.0 {
                let width = float(t, rec, "mDesignedWidth")?;
                db.forms.insert(row as u32, FormRecord { designed_width: width, designed_height: height });
            }
        }

        let (t, bytes) = compiled("dbuifonts")?;
        for (row, rec) in records(t, &bytes)?.into_iter().enumerate() {
            let px = field(t, rec, "mSize")?;
            if px == 0 {
                continue; // no font
            }
            let face = if field(t, rec, "mStringID")? == 2 { Face::Serif } else { Face::Sans };
            let bold = field(t, rec, "mBold")? != 0;
            let shadow = field(t, rec, "mStyle10")? != 0;
            db.fonts.insert(row as u32, DbUiFontSpec { face, px, bold, shadow });
        }

        let (t, bytes) = compiled("dbuicontrols")?;
        let recs = records(t, &bytes)?;
        let mut rows = Vec::with_capacity(recs.len());
        for rec in recs {
            let color = |name: &str| field(t, rec, name).map(|v| v.min(255) as u8);
            let c = ControlRecord {
                form: field(t, rec, "mFormID")?,
                form_index: field(t, rec, "mFormIndex")?,
                control_type: field(t, rec, "mControlType")?,
                border: field(t, rec, "mBorderThickness")? as i32,
                font: field(t, rec, "mFontTableIndex")?,
                scale_to_control: field(t, rec, "mScaleToControl")? != 0,
                alignment: field(t, rec, "mTextAlignment")? as i32,
                fit_rect_to_text: field(t, rec, "mFitRectToText")? != 0,
                text_rgb: [color("mTextForegroundRed")?, color("mTextForegroundGreen")?, color("mTextForegroundBlue")?],
                visible: field(t, rec, "mIsVisible")? != 0,
                start_checked: field(t, rec, "mStartChecked")? != 0,
                range: [
                    field(t, rec, "mStartRange")? as i32,
                    field(t, rec, "mEndRange")? as i32,
                    field(t, rec, "mCurrentRange")? as i32,
                ],
                strings: [field(t, rec, "mStringTableBegin")? as i32, field(t, rec, "mStringTableEnd")? as i32],
            };
            rows.push(c);
        }

        let (t, bytes) = compiled("dbuicontrolevents")?;
        for rec in records(t, &bytes)? {
            db.control_events.push(ControlEvent {
                control_row: field(t, rec, "mOwnerID")?,
                event_id: field(t, rec, "mEventID")?,
                trigger: field(t, rec, "mEventType")?,
            });
        }

        let ids = |content: &mut Content, name: &str| -> Result<HashMap<String, u32>, String> {
            let index = content.ids(name).map_err(failure)?;
            Ok(index.keys.iter().map(|(k, &row)| (String::from_utf8_lossy(k).into_owned(), row as u32)).collect())
        };
        db.font_ids = ids(&mut content, "dbuifonts")?;
        for (id, row) in ids(&mut content, "dbuicontrols")? {
            let row = row as usize;
            if let Some(c) = rows.get(row) {
                db.control_ids.insert(id, db.controls.len());
                db.by_form_index.insert((c.form, c.form_index), db.controls.len());
                db.by_row.insert(row as u32, db.controls.len());
                db.controls.push(*c);
            }
        }
        Ok(db)
    }

    /// The tables of the db folder `dir` (`Data/db` in the game), each in its text form (`dbuicontrols.csv`).
    pub fn load_dir(dir: &Path) -> Result<UiDb, String> {
        let dir = dir.to_path_buf();
        UiDb::load(move |name| {
            let ext = ee_data::content::text_extension(name.as_bytes())?;
            std::fs::read(dir.join(format!("{name}{ext}"))).ok()
        })
        .map_err(|e| format!("{}: {e}", DB_DIR))
    }

    /// The game's tables (its data root is the working directory).
    pub fn load_game() -> Result<UiDb, String> {
        UiDb::load_dir(Path::new(DB_DIR))
    }

    /// The repository's committed tables (`data/db`, the game's `Data/db`), for the tests.
    #[cfg(test)]
    pub fn repo() -> UiDb {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../data/db");
        UiDb::load_dir(&dir).unwrap_or_else(|e| panic!("data/db: {e}"))
    }

    /// The form `form`'s record (its row).
    pub fn form(&self, form: u32) -> Option<&FormRecord> {
        self.forms.get(&form)
    }

    /// The font record `id` (`tahoma_12_bold`).
    pub fn font(&self, id: &str) -> Option<DbUiFontSpec> {
        self.font_ids.get(id).and_then(|row| self.fonts.get(row)).copied()
    }

    /// The font record in row `row` of `dbuifonts` (the index the game's code names a font by:
    /// `UIFontTable::CreateClosestFont(0x1c, ...)`).
    pub fn font_row(&self, row: u32) -> Option<DbUiFontSpec> {
        self.fonts.get(&row).copied()
    }

    /// The control record `id` (`chat_title`).
    pub fn control(&self, id: &str) -> Result<&ControlRecord, String> {
        self.control_ids.get(id).map(|&i| &self.controls[i]).ok_or_else(|| format!("dbuicontrols: no control {id}"))
    }

    /// The control `index` of form `form` (`mFormIndex`).
    pub fn control_at(&self, form: u32, index: u32) -> Result<&ControlRecord, String> {
        self.by_form_index
            .get(&(form, index))
            .map(|&i| &self.controls[i])
            .ok_or_else(|| format!("dbuicontrols: form {form} has no control {index}"))
    }

    /// All database controls, including rows without a live toolkit form.
    #[cfg(test)]
    pub(crate) fn controls(&self) -> &[ControlRecord] {
        &self.controls
    }

    /// Form `form`'s control records (each with its `mFormIndex`).
    pub fn controls_of(&self, form: u32) -> impl Iterator<Item = &ControlRecord> {
        self.controls.iter().filter(move |c| c.form == form)
    }

    /// The control record in row `row` of `dbuicontrols`.
    pub fn control_row(&self, row: u32) -> Option<&ControlRecord> {
        self.by_row.get(&row).map(|&i| &self.controls[i])
    }

    /// The control events of form `form`'s control `index`.
    pub fn control_events_at(&self, form: u32, index: u32) -> impl Iterator<Item = &ControlEvent> + '_ {
        self.control_events
            .iter()
            .filter(move |e| self.control_row(e.control_row).is_some_and(|c| c.form == form && c.form_index == index))
    }

    /// The font of the control record in row `row` (a template a control added past the database copies:
    /// `UIControlsTable::AddControlLike`).
    pub fn row_font(&self, row: u32) -> Result<ControlFont, String> {
        let c =
            self.by_row.get(&row).map(|&i| &self.controls[i]).ok_or_else(|| format!("dbuicontrols: no row {row}"))?;
        self.record_font(c).ok_or_else(|| format!("dbuicontrols: row {row} has no font"))
    }

    /// A control record's font, sized as `SetupFont` sizes it: the table's size; when the record scales it, the size
    /// closest to the control's height, or for the controls with lines of text (and the civilization builder's
    /// lists, which `CreateUserDefinedControl` scales to the window) the table font's line height scaled by the
    /// window. `None`: the control has no font.
    pub fn record_font(&self, c: &ControlRecord) -> Option<ControlFont> {
        let spec = self.fonts.get(&c.font).filter(|_| c.font > 0)?;
        let scale = if !c.scale_to_control {
            FontScale::Table
        } else if ee_base::plat_ui::control::font_scales_to_window(c.control_type, c.control_type == CB_LIST_BOX) {
            FontScale::Window
        } else {
            FontScale::Control
        };
        Some(ControlFont { face: spec.face, px: spec.px, bold: spec.bold, scale, shadow: spec.shadow })
    }

    /// The font of the control `id` (see [`UiDb::record_font`]); an error when there is no such control or it has no
    /// font.
    pub fn control_font(&self, id: &str) -> Result<ControlFont, String> {
        self.record_font(self.control(id)?).ok_or_else(|| format!("dbuicontrols: control {id} has no font"))
    }

    /// The font of form `form`'s control `index` (see [`UiDb::record_font`]).
    pub fn control_font_at(&self, form: u32, index: u32) -> Result<ControlFont, String> {
        self.record_font(self.control_at(form, index)?)
            .ok_or_else(|| format!("dbuicontrols: form {form} control {index} has no font"))
    }

    /// The fonts a screen draws with: each listed form's controls (`(form, [mFormIndex ...])`) with their fonts and
    /// the form's designed size; an error names the first control that has no record or no font.
    pub fn screen_fonts(&self, controls: &[(u32, &[u32])]) -> Result<ScreenFonts, String> {
        let mut out = ScreenFonts::default();
        for &(form, indexes) in controls {
            let record = self.form(form).ok_or_else(|| format!("dbuiforms: no form {form}"))?;
            out.designed.insert(form, *record);
            for &index in indexes {
                out.fonts.insert((form, index), self.control_font_at(form, index)?);
            }
        }
        Ok(out)
    }
}

/// The fonts of a screen's controls, resolved from their `dbuicontrols` records when the screen's assets load
/// ([`UiDb::screen_fonts`]).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ScreenFonts {
    fonts: HashMap<(u32, u32), ControlFont>,
    designed: HashMap<u32, FormRecord>,
}

impl ScreenFonts {
    /// Gives form `form`'s control `index` (one added past the database) the font `font`.
    pub fn insert(&mut self, form: u32, index: u32, font: ControlFont) {
        self.fonts.insert((form, index), font);
    }

    /// The font of form `form`'s control `index`. The screen listed the control when its assets loaded (a control
    /// it did not list is a bug in the screen, caught by its tests).
    pub fn of(&self, form: u32, index: u32) -> ControlFont {
        *self.fonts.get(&(form, index)).unwrap_or_else(|| panic!("form {form} control {index}: font not resolved"))
    }

    /// The height form `form` was designed at (`mDesignedHeight`; its window-scaled fonts scale by it).
    pub fn designed_height(&self, form: u32) -> f32 {
        self.designed.get(&form).unwrap_or_else(|| panic!("form {form}: not resolved")).designed_height
    }
}

/// `kDbControlCBListBox`: the civilization builder's bonus lists, whose font `CreateUserDefinedControl` scales to
/// the window.
const CB_LIST_BOX: u32 = ee_base::plat_ui::control::UIDbControlType::kDbControlCBListBox as u32;

#[cfg(test)]
#[path = "ui_db_tests.rs"]
mod tests;
