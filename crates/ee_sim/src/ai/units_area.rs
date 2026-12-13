//! Continent handles used by the Lua area bindings.

/// Entry zero is reserved. A Lua integer must fit the index type before
/// conversion so a large invalid id cannot alias a valid area.
pub(super) fn lookup(entries: &[u64], id: i64) -> u64 {
    if id <= 0 {
        return 0;
    }
    usize::try_from(id).ok().and_then(|index| entries.get(index)).copied().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reserved_and_invalid_ids_are_not_continents() {
        let areas = [111, 222, 333];
        for id in [i64::MIN, -1, 0, 3, (1i64 << 32) + 1, i64::MAX] {
            assert_eq!(lookup(&areas, id), 0);
        }
        assert_eq!(lookup(&[], 1), 0);
    }

    #[test]
    fn continent_handles_are_not_truncated() {
        let areas = [0, 12, u64::MAX];
        assert_eq!(lookup(&areas, 1), 12);
        assert_eq!(lookup(&areas, 2), u64::MAX);
    }
}
