//! The lobby's list items' orders.

/// `NetworkAdapterListItem::Compare`'s first step: the default entry (host 0) first; `None` when the columns decide.
pub fn adapter_order(host: i32, other: i32) -> Option<i32> {
    if host == other {
        Some(0)
    } else if host == 0 {
        Some(-1)
    } else if other == 0 {
        Some(1)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_adapter_order_puts_the_default_first() {
        assert_eq!(adapter_order(5, 5), Some(0));
        assert_eq!(adapter_order(0, 5), Some(-1));
        assert_eq!(adapter_order(5, 0), Some(1));
        assert_eq!(adapter_order(5, 6), None);
    }
}
