//! Synchronize the editor's Instructions draft with scenario media and localization actions.
use super::editor_form::{SharedEditorModel, EE_SCREENS_SEFM_GROUP_ENTER, EE_SCREENS_SEFM_GROUP_LOAD};
use super::editor_instructions::{Instructions, LOCALIZATION};
pub(crate) use super::editor_selt_ffi::{export_localization, import_localization};
use super::startup_files::{directory, file_names, native};
use ee_sim::scenario::store::{with_manager, with_manager_mut};

const SOURCES: [(&[u8], &[u8]); 3] =
    [(b"data\\Scenarios\\", b".jpg"), (b"data\\Movies\\", b".mpg"), (b"data\\Sounds\\", b".mp3")];

pub(super) fn create(form: usize, index: &mut u32) -> SharedEditorModel {
    // Keep the original script indices of any controls constructed after this tab.
    let model = super::editor_form_ffi::building_model(form);
    model.lock().instructions_mut().first_index = *index;
    *index += 18;
    for (dir, _) in SOURCES {
        if let Some(path) = native(&directory(dir)) {
            let _ = std::fs::create_dir_all(path);
        }
    }
    refresh(&model);
    model
}

fn refresh(model: &SharedEditorModel) {
    let lists = SOURCES.map(|(dir, ext)| (file_names(&directory(dir)), ext));
    let mut model = model.lock();
    for (media, (names, ext)) in model.instructions_mut().files.iter_mut().zip(lists) {
        media.refresh(names, ext);
    }
}

pub(super) fn call(model: &SharedEditorModel, slot: i32) {
    if slot == EE_SCREENS_SEFM_GROUP_ENTER {
        refresh(model);
        return;
    }
    let Some(mid) =
        ee_sim::ids::ScenarioManagerId::from_raw(super::editor_trigx_ffi::scenario_manager() as usize as u64)
    else {
        return;
    };
    if slot == EE_SCREENS_SEFM_GROUP_LOAD {
        let Some((names, texts, file)) = with_manager(mid, |mgr| {
            let m = &mgr.media_strings;
            (
                [m.mMapFile.bytes_vec(), m.mMovieFile.bytes_vec(), m.mSoundFile.bytes_vec()],
                [m.mInstructions.bytes_vec(), m.mAftermath.bytes_vec(), m.mHints.bytes_vec(), m.mHistory.bytes_vec()],
                mgr.data.mExportFileName.bytes_vec(),
            )
        }) else {
            return;
        };
        let mut path = directory(SOURCES[0].0);
        path.extend_from_slice(&file);
        let readable = !file.is_empty() && native(&path).is_some_and(|path| std::fs::File::open(path).is_ok());
        let mut model = model.lock();
        let d = model.instructions_mut();
        for (media, name) in d.files.iter_mut().zip(names) {
            media.name = name;
        }
        d.texts = texts;
        d.load_localization(&file, readable);
    } else {
        // Leaving the tab also stores the current edits.
        let draft = model.lock().instructions.clone();
        with_manager_mut(mid, |mgr| {
            let m = &mut mgr.media_strings;
            for (value, media) in [&mut m.mMapFile, &mut m.mMovieFile, &mut m.mSoundFile].into_iter().zip(&draft.files)
            {
                value.assign_bytes(&media.name);
            }
            for (value, text) in
                [&mut m.mInstructions, &mut m.mAftermath, &mut m.mHints, &mut m.mHistory].into_iter().zip(&draft.texts)
            {
                value.assign_bytes(text);
            }
        });
    }
}

pub(crate) fn draft(form: usize) -> std::sync::Arc<Instructions> {
    super::editor_form_ffi::building_model(form).lock().instructions.clone()
}

pub(crate) fn submit(form: usize, id: u32) {
    use super::scenario_editor::{lookup_text, EE_SCREENS_SE_TEXT_EDIT_LINE};
    if id == LOCALIZATION {
        return;
    }
    let draft = draft(form);
    let Some(field) = draft.field(id) else { return };
    let text = lookup_text(1, |which, key| {
        if which == EE_SCREENS_SE_TEXT_EDIT_LINE {
            field.to_vec()
        } else {
            super::hud_direct::resource_string(key as i64).unwrap_or_default().to_vec()
        }
    });
    if !text.is_empty() {
        super::editor_form_ffi::update_model(form, |m| m.instructions_mut().edit(id, text));
    }
}
