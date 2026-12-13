//! Research filters for classic Lua unit queries.

/// A gathering improvement for land or naval citizens. The original host
/// narrowed kind and attribute to 16 bits, but compared the full class id.
pub(super) fn gathering_improvement(kind: i32, class: i32, attribute: i32) -> bool {
    kind as u16 == 2 && matches!(class, 0x20 | 0x1e0) && matches!(attribute as u16, 0x1a..=0x1d | 0x1f..=0x21)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gathering_attributes_exclude_the_gap_and_other_units() {
        for class in [0x20, 0x1e0] {
            for attr in 0x19..=0x22 {
                assert_eq!(gathering_improvement(2, class, attr), !matches!(attr, 0x19 | 0x1e | 0x22));
            }
        }
        assert!(!gathering_improvement(1, 0x20, 0x1d));
        assert!(!gathering_improvement(2, 0x21, 0x1d));
    }

    #[test]
    fn matches_the_host_field_widths() {
        assert!(gathering_improvement(0x1_0002, 0x1e0, 0x2_001f));
        assert!(!gathering_improvement(2, 0x1_01e0, 0x1f));
    }
}
