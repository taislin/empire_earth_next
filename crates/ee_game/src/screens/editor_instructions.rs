//! Scenario Instructions draft. Preserve the original scenario bytes until a field is edited, including the
//! hidden Aftermath field and references to media missing from this installation.

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Instructions {
    pub first_index: u32,
    pub files: [Media; 3],
    pub texts: [Vec<u8>; 4],
    pub localization: Vec<u8>,
}

pub(crate) const MEDIA_IDS: [u32; 3] = [0x44d, 0x44f, 0x451];
pub(crate) const HISTORY: u32 = 0x1_0457;
pub(crate) const LOCALIZATION: u32 = 0x45b;
const TEXT_IDS: [u32; 4] = [0x453, 0x455, 0x457, HISTORY];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Media {
    pub name: Vec<u8>,
    names: Vec<Vec<u8>>,
}

impl Media {
    pub fn refresh(&mut self, mut names: Vec<Vec<u8>>, extension: &[u8]) {
        names.retain(|n| {
            n.get(n.len().saturating_sub(extension.len())..).is_some_and(|s| s.eq_ignore_ascii_case(extension))
        });
        self.names = names;
    }

    fn listed(&self) -> Option<usize> {
        self.names.iter().position(|n| n.eq_ignore_ascii_case(&self.name))
    }

    pub fn lines(&self, none: String) -> Vec<String> {
        let mut lines = vec![none];
        lines.extend(self.names.iter().map(|n| String::from_utf8_lossy(n).into_owned()));
        if !self.name.is_empty() && self.listed().is_none() {
            lines.push(String::from_utf8_lossy(&self.name).into_owned());
        }
        lines
    }

    pub fn selection(&self) -> usize {
        if self.name.is_empty() {
            0
        } else {
            1 + self.listed().unwrap_or(self.names.len())
        }
    }

    pub fn pick(&mut self, index: usize) {
        if index == 0 {
            self.name.clear();
        } else if let Some(name) = self.names.get(index - 1) {
            self.name.clone_from(name);
        }
    }
}

pub(crate) fn media_index(control: u32) -> Option<usize> {
    MEDIA_IDS.iter().position(|&id| id == control)
}

impl Instructions {
    pub fn field(&self, id: u32) -> Option<&[u8]> {
        if id == LOCALIZATION {
            return Some(&self.localization);
        }
        TEXT_IDS.iter().position(|&key| key == id).map(|i| self.texts[i].as_slice())
    }

    pub fn edit(&mut self, id: u32, value: Vec<u8>) {
        if id == LOCALIZATION {
            self.localization = value;
        } else if let Some(i) = TEXT_IDS.iter().position(|&key| key == id) {
            self.texts[i] = value;
        }
    }

    pub fn load_localization(&mut self, file: &[u8], readable: bool) {
        self.localization.clear();
        if readable && file.len() >= 4 {
            self.localization.extend_from_slice(&file[..file.len() - 4]);
        }
    }
}

pub(crate) fn help_at(x: i32, y: i32) -> Option<i64> {
    match (x, y) {
        (20..170, 494..514) => Some(11001),
        (20..170, 516..536) => Some(11002),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_action_help_respects_the_gap_between_buttons() {
        assert_eq!(help_at(40, 510), Some(11001));
        assert_eq!(help_at(40, 515), None);
        assert_eq!(help_at(40, 520), Some(11002));
    }

    #[test]
    fn media_refresh_preserves_missing_and_mixed_case_references() {
        assert_eq!(media_index(0x451), Some(2));
        assert_eq!(media_index(0x452), None);
        let mut media = Media { name: b"custom.JPG".to_vec(), ..Media::default() };
        media.refresh(vec![b"other.jpg".to_vec(), b"other.jpg.bak".to_vec()], b".jpg");
        assert_eq!(media.lines("None".into()), ["None", "other.jpg", "custom.JPG"]);
        assert_eq!(media.selection(), 2);
        media.refresh(vec![b"custom.jpg".to_vec(), b"other.JPG".to_vec()], b".jpg");
        assert_eq!(media.selection(), 1);
        assert_eq!(media.name, b"custom.JPG");
        media.pick(2);
        assert_eq!(media.name, b"other.JPG");
        media.pick(0);
        assert!(media.name.is_empty());
    }

    #[test]
    fn independent_texts_keep_hidden_aftermath_and_only_load_readable_exports() {
        let mut draft = Instructions::default();
        for (index, id) in TEXT_IDS.iter().enumerate() {
            draft.edit(*id, vec![index as u8 + 65, b'\n', 0xe9]);
        }
        draft.edit(HISTORY, b"first\nsecond".to_vec());
        assert_eq!(draft.field(0x455), Some(&b"B\n\xe9"[..]));
        assert_eq!(draft.field(0x457), Some(&b"C\n\xe9"[..]));
        assert_eq!(draft.field(HISTORY), Some(&b"first\nsecond"[..]));
        draft.load_localization(b"scenario.en.lcl", true);
        assert_eq!(draft.localization, b"scenario.en");
        draft.load_localization(b"missing.lcl", false);
        assert!(draft.localization.is_empty());
    }
}
