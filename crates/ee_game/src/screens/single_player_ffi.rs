//! Single player name validation and join failure recovery.
use crate::screens::single_player;
use ee_base::plat_core::utf8;

/// The original name rule inspects the first byte of each character.
pub fn ee_screens_valid_name(name: &[u8]) -> bool {
    let name = name.split(|&b| b == 0).next().unwrap_or_default();
    let chars: Vec<u8> = utf8::chars(name).map(|(index, _, _)| name[index]).collect();
    single_player::valid_name(&chars)
}

/// Replace the communications object with a fresh client.
#[cfg(not(test))]
pub fn ee_screens_join_restart_client(_: &[u8]) {
    use crate::gamecpp::{h, O};
    h(O::CommDeleteDetached, 0, &[]);
    h(O::EntryNewClient, 0, &[]);
    h(O::EntryClientStartThreads, 0, &[]);
}

#[test]
fn valid_name_reads_the_first_byte_of_each_character() {
    assert!(!ee_screens_valid_name(&[]));
    assert!(ee_screens_valid_name("Émile".as_bytes()));
    assert!(!ee_screens_valid_name("Émile@".as_bytes()));
}
