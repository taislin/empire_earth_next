//! Scenario player AI engines. The saved index includes Classic and Random ahead of manifest entries.

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct EngineChoice {
    pub shown: bool,
    pub count: u32,
    pub highlight: Option<u32>,
    choice: u32,
}

impl EngineChoice {
    pub(crate) fn row(id: u32) -> Option<usize> {
        let offset = id.checked_sub(431)?;
        (offset < 16 * 24 && offset.is_multiple_of(24)).then_some(1 + (offset / 24) as usize)
    }

    pub(super) fn load(&mut self, choice: u32, count: u32) {
        self.count = count;
        self.choice = choice;
        // The old combo had no list highlight on its initial Classic selection.
        self.highlight = (choice > 0 && choice < count).then_some(choice);
    }

    pub(crate) fn select(&mut self, index: u32) {
        if index < self.count && self.choice != index {
            self.choice = index;
            self.highlight = Some(index);
        }
    }

    pub(super) fn to_save(self) -> Option<u32> {
        (self.choice < self.count).then_some(self.choice)
    }

    pub(crate) fn index(self) -> usize {
        self.choice.min(self.count) as usize
    }

    pub(crate) fn labels(
        self,
        mut string: impl FnMut(u32) -> String,
        mut ai_name: impl FnMut(u64) -> Option<Vec<u8>>,
    ) -> Vec<String> {
        if self.count == 0 {
            return Vec::new();
        }
        let mut labels: Vec<_> = (0..self.count)
            .map(|index| match index {
                0 | 1 => {
                    let text = string(33170 + index);
                    if !text.is_empty() {
                        text
                    } else if index == 0 {
                        "Classic".into()
                    } else {
                        "Random".into()
                    }
                }
                _ => ai_name(index as u64)
                    .filter(|n| !n.is_empty())
                    .map(|name| String::from_utf8_lossy(&name).into_owned())
                    .unwrap_or_else(|| format!("AI #{index}")),
            })
            .collect();
        if self.choice >= self.count {
            // Opening a scenario with a different manifest must not silently change an AI.
            labels.push(format!("AI #{} (unavailable)", self.choice));
        }
        labels
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn localized_and_manifest_choices_retain_their_saved_indices() {
        let mut engine = EngineChoice::default();
        engine.load(3, 4);
        let labels = engine.labels(
            |id| if id == 33170 { "Klassisch".into() } else { "Zufall".into() },
            |index| Some(if index == 2 { b"Boom".to_vec() } else { b"Classic Lua".to_vec() }),
        );
        assert_eq!(labels, ["Klassisch", "Zufall", "Boom", "Classic Lua"]);
        assert_eq!(labels[engine.index()], "Classic Lua");
        engine.select(1);
        assert_eq!(engine.to_save(), Some(1));
        engine.select(4);
        assert_eq!(engine.to_save(), Some(1));
        assert_eq!(EngineChoice::row(431), Some(1));
        assert_eq!(EngineChoice::row(431 + 15 * 24), Some(16));
        assert_eq!(EngineChoice::row(431 + 16 * 24), None);
        assert_eq!(EngineChoice::row(432), None);
    }

    #[test]
    fn missing_manifest_entry_is_preserved_until_a_valid_replacement_is_picked() {
        let mut engine = EngineChoice::default();
        engine.load(5, 2);
        let labels = engine.labels(|_| String::new(), |_| None);
        assert_eq!(labels[engine.index()], "AI #5 (unavailable)");
        engine.select(2);
        assert_eq!(engine.to_save(), None);
        engine.select(0);
        assert_eq!(engine.to_save(), Some(0));
    }
}
