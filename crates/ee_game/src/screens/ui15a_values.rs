//! Values passed through the screen text API.

/// Zero means no manifest entry. The first entry must have a distinct value.
pub(super) fn ai_handle(index: Option<usize>) -> usize {
    index.and_then(|i| i.checked_add(1)).unwrap_or_default()
}

pub(super) fn ai_index(handle: usize) -> Option<usize> {
    handle.checked_sub(1)
}

/// Read the first two whitespace-delimited fields of the server file. Consume
/// even the discarded tail of a long host so the port remains aligned.
pub(super) fn server_fields(mut bytes: impl Iterator<Item = u8>) -> ([u8; 32], [u8; 20]) {
    let mut host = [0; 32];
    let mut port = [0; 20];
    for field in [&mut host[..31], &mut port[..19]] {
        let token = bytes.by_ref().skip_while(u8::is_ascii_whitespace).take_while(|b| !b.is_ascii_whitespace());
        for (i, byte) in token.enumerate() {
            if let Some(dst) = field.get_mut(i) {
                *dst = byte;
            }
        }
    }
    (host, port)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_ai_is_distinct_from_missing_choice() {
        assert_eq!(ai_handle(None), 0);
        assert_eq!(ai_index(0), None);
        assert_eq!(ai_handle(Some(0)), 1);
        for i in [0, 1, 53, usize::MAX - 1] {
            assert_eq!(ai_index(ai_handle(Some(i))), Some(i));
        }
        assert_eq!(ai_handle(Some(usize::MAX)), 0);
    }

    #[test]
    fn server_fields_trim_whitespace_and_clear_missing_tokens() {
        let (host, port) = server_fields(b" \taddress\r\n 443 more".iter().copied());
        assert_eq!(&host[..8], b"address\0");
        assert_eq!(&port[..4], b"443\0");
        assert_eq!(server_fields(b"host".iter().copied()).1, [0; 20]);
        assert_eq!(server_fields(std::iter::empty()), ([0; 32], [0; 20]));
    }

    #[test]
    fn oversized_host_does_not_spill_into_port() {
        let input = format!("{} {}", "h".repeat(4096), "2".repeat(80));
        let (host, port) = server_fields(input.bytes());
        assert_eq!(&host[..31], &[b'h'; 31]);
        assert_eq!(host[31], 0);
        assert_eq!(&port[..19], &[b'2'; 19]);
        assert_eq!(port[19], 0);
    }
}
