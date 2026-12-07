//! The checksum sets (`ESChecksum`, `ESChecksumEntry` before; LLE lane round 2): named 32-bit checksums of the world,
//! saved with a game (`EEPChecksum`) and compared between network peers and against a loaded game. A verbose set
//! keeps one entry per described checksum; a summed set adds every value into one anonymous entry. The total is the
//! 32-bit wrapping sum of the entries (simulation-visible: saved and compared).
//!
//! `golden_checksum.txt` is the original classes' trace (`tests/error/es_checksum_golden.cpp`), replayed by
//! `golden_checksum.rs`.

/// One entry: its description (the original's `UString`, bytes up to a NUL) and its checksum.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub description: Vec<u8>,
    pub checksum: u32,
}

/// A checksum set (`ESChecksum`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EeErrorChecksum {
    pub verbose: bool,
    pub entries: Vec<Entry>,
}

impl EeErrorChecksum {
    pub fn new(verbose: bool) -> Self {
        EeErrorChecksum { verbose, entries: Vec::new() }
    }

    /// `AddChecksum(description, value)`: a new entry in a verbose set, else the value added to the sum. The value
    /// is the original's `unsigned long` stored in 32 bits.
    pub fn add(&mut self, description: &[u8], value: u32) {
        if self.verbose {
            self.entries.push(Entry { description: description.to_vec(), checksum: value });
        } else {
            self.add_value(value);
        }
    }

    /// The protected `AddChecksum(value)`: added to the last entry (an anonymous one created first if none).
    pub fn add_value(&mut self, value: u32) {
        if self.entries.is_empty() {
            self.entries.push(Entry::default());
        }
        let last = self.entries.last_mut().expect("an entry");
        last.checksum = last.checksum.wrapping_add(value);
    }

    /// `GetTotalChecksum`: the entries' 32-bit sum.
    pub fn total(&self) -> u32 {
        self.entries.iter().fold(0u32, |t, e| t.wrapping_add(e.checksum))
    }

    /// `Compare`: whether `other` matches this set entry by entry, and one error text per mismatch (the original's
    /// texts, with their final '\n').
    pub fn compare(&self, other: &EeErrorChecksum) -> (bool, Vec<Vec<u8>>) {
        let mut errors = Vec::new();
        if self.verbose != other.verbose {
            errors.push(
                b"ESChecksum::Compare(): One checksum is in verbose mode, the other isn't.  Compare failed.\n".to_vec(),
            );
        } else if self.entries.len() != other.entries.len() {
            errors.push(
                format!(
                    "ESChecksum::Compare(): Checksum sizes don't match!  Source size is {} and incoming size is {}.\n",
                    self.entries.len(),
                    other.entries.len()
                )
                .into_bytes(),
            );
        } else {
            for (mine, theirs) in self.entries.iter().zip(&other.entries) {
                if theirs.description != mine.description {
                    let mut t = b"ESChecksumEntry::Compare failed, tags don't match: ".to_vec();
                    t.extend_from_slice(&theirs.description);
                    t.extend_from_slice(b" != ");
                    t.extend_from_slice(&mine.description);
                    t.push(b'\n');
                    errors.push(t);
                } else if theirs.checksum != mine.checksum {
                    let mut t = format!(
                        "ESChecksumEntry::Compare failed, checksums don't match: {} != {} (",
                        theirs.checksum, mine.checksum
                    )
                    .into_bytes();
                    t.extend_from_slice(&theirs.description);
                    t.extend_from_slice(b")\n");
                    errors.push(t);
                }
            }
        }
        (errors.is_empty(), errors)
    }

    /// Empties the set (`EEPChecksum::Load` before reading).
    pub fn clear(&mut self) {
        self.entries.clear();
    }

    /// Appends a described entry whatever the mode (`EEPChecksum::Load`'s entries).
    pub fn push(&mut self, description: &[u8], value: u32) {
        self.entries.push(Entry { description: description.to_vec(), checksum: value });
    }

    /// `UWideString::GetChecksum`: adds the string's checksum to the set as `"UWideString (<text>)"`.
    pub fn add_wide(&mut self, text: Option<&[u8]>, checksum: u32) {
        let text = text.unwrap_or(b"(null)");
        let mut description = Vec::with_capacity(14 + text.len());
        description.extend_from_slice(b"UWideString (");
        description.extend_from_slice(text);
        description.push(b')');
        self.add(&description, checksum);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verbose_and_summed_sets() {
        let mut v = EeErrorChecksum::new(true);
        v.add(b"EEMap", 0xffff_fff0);
        v.add(b"EEPlayer", 0x20);
        assert_eq!(v.entries.len(), 2);
        assert_eq!(v.total(), 0x10);
        let mut s = EeErrorChecksum::new(false);
        s.add(b"EEMap", 5);
        s.add(b"EEPlayer", 7);
        assert_eq!(s.entries, vec![Entry { description: vec![], checksum: 12 }]);
        let (same, errors) = v.compare(&s);
        assert!(!same && errors.len() == 1);
        let mut w = v.clone();
        assert_eq!(v.compare(&w), (true, vec![]));
        w.entries[1].checksum = 1;
        w.entries[0].description = b"X".to_vec();
        let (_, errors) = v.compare(&w);
        assert_eq!(errors[0], b"ESChecksumEntry::Compare failed, tags don't match: X != EEMap\n");
        assert_eq!(errors[1], b"ESChecksumEntry::Compare failed, checksums don't match: 1 != 32 (EEPlayer)\n");
    }

    #[test]
    fn wide_push_and_clear() {
        let mut c = EeErrorChecksum::new(true);
        c.add(b"EEMap", 3);
        c.add_wide(Some(b"ab"), 42);
        c.add_wide(None, 7);
        assert_eq!(c.entries.len(), 3);
        assert_eq!(c.entries[1], Entry { description: b"UWideString (ab)".to_vec(), checksum: 42 });
        assert_eq!(c.entries[2], Entry { description: b"UWideString ((null))".to_vec(), checksum: 7 });
        assert_eq!(c.total(), 52);

        let mut d = EeErrorChecksum::new(false);
        d.push(b"loaded", 9);
        assert_eq!(d.entries, vec![Entry { description: b"loaded".to_vec(), checksum: 9 }]);
        c.clone_from(&d);
        assert_eq!(c.total(), 9);
        assert!(!c.verbose);
        c.clear();
        assert!(c.entries.is_empty());
    }
}
