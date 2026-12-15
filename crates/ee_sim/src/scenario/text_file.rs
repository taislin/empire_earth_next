//! Live scenario text transport. Each import owns its line and error buffers.

#[cfg(test)]
use super::store;
use super::text::*;
use super::{lists::Element, world_views};
use crate::ids::{ScenarioElementId, ScenarioManagerId};
use crate::wide_text::WideText;
use ee_base::fs::spec::EeFsSpec;

#[derive(Debug, PartialEq, Eq)]
pub enum ErrorArgs<'a> {
    Id(i32, &'a [u8]),
    Name(&'a [u8], &'a [u8]),
}

pub trait FormatError {
    fn format(resource: u16, args: ErrorArgs<'_>) -> Vec<u8>;
}

pub struct Document<'a, F> {
    pub(super) scene: world_views::ScenarioContext<'a>,
    pub manager: ScenarioManagerId,
    pub file: &'a mut EeFsSpec,
    pub eof: bool,
    pub format: std::marker::PhantomData<F>,
}

fn before_nul(bytes: &[u8]) -> &[u8] {
    bytes.split(|&b| b == 0).next().unwrap_or_default()
}

fn error_message<F: FormatError>(kind: u32, id: i32, line: &[u8], name: &[u8]) -> Vec<u8> {
    let line = before_nul(line);
    let args = if matches!(
        kind,
        EE_SCENARIO_TEXT_ERROR_EFFECT_ID | EE_SCENARIO_TEXT_ERROR_CONDITION_ID | EE_SCENARIO_TEXT_ERROR_PLAYER
    ) {
        ErrorArgs::Id(id, line)
    } else {
        ErrorArgs::Name(line, before_nul(name))
    };
    let mut message = F::format(ERROR_FORMATS[kind as usize] as u16, args);
    message.truncate(2047);
    message
}

fn element_text<R: Default>(
    scene: world_views::ScenarioContext<'_>,
    slot: u32,
    element: Element,
    access: impl FnOnce(&mut WideText) -> R,
) -> R {
    let id = ScenarioElementId::from_raw(element as usize as u64).expect("live text element");
    scene
        .update_or_global(|w| {
            let elem = w.scenario_mut().element_mut(id)?;
            if slot == EE_SCENARIO_TEXT_CHAT {
                elem.as_condition_mut().map(|c| access(&mut c.mChatText))
            } else {
                elem.as_effect_mut().map(|e| {
                    access(match slot {
                        EE_SCENARIO_TEXT_MESSAGE => &mut e.mMessage,
                        EE_SCENARIO_TEXT_NEW_NAME => &mut e.mNewName,
                        _ => &mut e.mDescription,
                    })
                })
            }
        })
        .unwrap_or_default()
}

impl<F: FormatError> Text for Document<'_, F> {
    fn text(&mut self, slot: u32, element: Element) -> Vec<u8> {
        element_text(self.scene, slot, element, |s| s.bytes_vec())
    }
    fn set_text(&mut self, slot: u32, element: Element, text: &[u8]) {
        element_text(self.scene, slot, element, |s| s.assign_bytes(before_nul(text)));
    }
    fn players(&mut self) -> u32 {
        self.scene.players() as u32
    }
    fn player_name(&mut self, player: u32) -> Option<Vec<u8>> {
        self.scene.player(player as usize).map(crate::units::player_objects::player_name)
    }
    fn set_player_name(&mut self, player: u32, name: &[u8]) {
        if let Some(handle) = self.scene.player(player as usize) {
            crate::units::player_objects::set_player_name(handle, before_nul(name));
        }
    }
    fn write(&mut self, text: &[u8]) -> bool {
        let bytes = before_nul(text);
        self.file.write_stream(bytes) == bytes.len()
    }
    fn eof(&mut self) -> bool {
        self.eof
    }
    fn read_line(&mut self) -> Option<Vec<u8>> {
        // Match fgets(512), including the final unterminated line setting EOF
        // during the successful read. Embedded NULs truncate only the returned text.
        let mut line = Vec::new();
        let mut byte = [0u8; 1];
        while line.len() < 511 {
            if self.file.read_stream_chunk(&mut byte) == 0 {
                self.eof = true;
                break;
            }
            line.push(byte[0]);
            if byte[0] == b'\n' {
                break;
            }
        }
        if line.is_empty() {
            return None;
        }
        line.truncate(before_nul(&line).len());
        Some(line)
    }
    fn clear_errors(&mut self) {
        let manager = self.manager;
        self.scene.update_or_global(|w| {
            if let Some(mgr) = w.scenario_mut().manager_mut(manager) {
                mgr.data.mImportErrors.clear();
            }
        });
    }
    fn error(&mut self, kind: u32, id: i32, line: &[u8], name: &[u8]) {
        let message = error_message::<F>(kind, id, line, name);
        let manager = self.manager;
        self.scene.update_or_global(|w| {
            if let Some(mgr) = w.scenario_mut().manager_mut(manager) {
                mgr.data.mImportErrors.push(&message);
            }
        });
    }
    fn media(&mut self, slot: u32) -> Vec<u8> {
        let manager = self.manager;
        self.scene
            .update_or_global(|w| {
                w.scenario_mut().manager_mut(manager).map(|mgr| mgr.media_strings.section(slot as usize).bytes_vec())
            })
            .unwrap_or_default()
    }
    fn set_media(&mut self, slot: u32, text: &[u8]) {
        let manager = self.manager;
        self.scene.update_or_global(|w| {
            if let Some(mgr) = w.scenario_mut().manager_mut(manager) {
                mgr.media_strings.section(slot as usize).assign_bytes(before_nul(text));
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    struct Format;
    impl FormatError for Format {
        fn format(resource: u16, args: ErrorArgs<'_>) -> Vec<u8> {
            match resource {
                10056 => {
                    assert_eq!(args, ErrorArgs::Id(9, b"line"));
                    b"invalid player".to_vec()
                }
                10030 => {
                    assert_eq!(args, ErrorArgs::Name(b"line", b"name"));
                    vec![b'!'; 2048]
                }
                _ => panic!("unexpected resource {resource}"),
            }
        }
    }
    #[test]
    fn the_text_stream_keeps_fgets_boundaries_and_embedded_nul_rules() {
        use ee_base::fs::{spec::TempSpec, status};
        let dir = std::env::temp_dir();
        let filename = format!("scenario-text-{}.txt", std::process::id());
        let native = format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR);
        let game = if cfg!(windows) { native } else { format!("C:{}", native.replace('/', "\\")) };
        let mut file = TempSpec::new();
        file.0.volume.assign_bytes(&game.as_bytes()[..2]);
        file.0.directory.assign_bytes(&game.as_bytes()[2..]);
        file.0.file.assign_bytes(filename.as_bytes());
        let manager = store::new_manager();
        assert_eq!(file.0.fopen(c"wb"), status::OK);
        let mut doc = Document::<Format> {
            scene: Default::default(),
            file: &mut file.0,
            manager,
            eof: false,
            format: std::marker::PhantomData,
        };
        assert!(doc.write(&[b'x'; 511]));
        assert!(doc.write(b"end\n\0ignored"));
        let extra = b"part\0tail\nlast";
        assert_eq!(doc.file.write_stream(extra), extra.len());
        assert_eq!(doc.file.close(), status::OK);
        assert_eq!(doc.file.fopen(c"rb"), status::OK);
        assert_eq!(doc.read_line().unwrap(), vec![b'x'; 511]);
        assert_eq!(doc.read_line().unwrap(), b"end\n");
        assert_eq!(doc.read_line().unwrap(), b"part");
        assert!(!doc.eof());
        assert_eq!(doc.read_line().unwrap(), b"last");
        assert!(doc.eof());
        assert_eq!(doc.file.close(), status::OK);
        store::remove_manager(manager);
        std::fs::remove_file(dir.join(filename)).unwrap();
    }

    #[test]
    fn text_transfer_uses_its_own_published_player_slots() {
        let mut file = ee_base::fs::spec::TempSpec::new();
        let manager = store::new_manager();
        let mut world = crate::world::view_tests::FakeWorld::default();
        world.rts.mNumPlayers = 4;
        let mut doc = Document::<Format> {
            scene: crate::world::WorldView::fixture(&world).into(),
            file: &mut file.0,
            manager,
            eof: false,
            format: std::marker::PhantomData,
        };
        assert_eq!(doc.players(), 4);
        doc.set_player_name(1, b"missing");
        assert_eq!(doc.player_name(1), None);
        doc.scene = Default::default();
        assert_eq!(doc.players(), 0);
        store::remove_manager(manager);
    }

    #[test]
    fn import_errors_keep_the_localized_arguments_and_buffer_limit() {
        assert_eq!(error_message::<Format>(EE_SCENARIO_TEXT_ERROR_PLAYER, 9, b"line\0tail", b""), b"invalid player");
        assert_eq!(
            error_message::<Format>(EE_SCENARIO_TEXT_ERROR_EFFECT_NAME, 0, b"line", b"name\0suffix"),
            vec![b'!'; 2047]
        );
    }
}
