/// The player list's entries by flag (`kPlayerListWorld` .. `kPlayerListAnyExcludeWorld`, editor_ids.rs)
/// and their strings (`IDS_TRIGGER_PLAYER_WORLD`, `IDS_ANY_HUMAN`, `IDS_ANY_COMPUTER`, `IDS_ALL_HUMAN`,
/// `IDS_ALL_COMPUTER`, `IDS_ANY_PLAYER`, `IDS_ANY_EXCLUDE_WORLD`).
const PLAYER_LIST_ENTRIES: [(u32, i64); 7] =
    [(0x1, 29_050), (0x2, 29_051), (0x4, 29_052), (0x8, 29_053), (0x10, 29_054), (0x20, 29_055), (0x40, 29_056)];
/// `kPlayerListPlayers`, `IDS_TRIGGER_PLAYER` ("Player %d").
const PLAYER_LIST_PLAYERS: u32 = 0x80;
const IDS_TRIGGER_PLAYER: i64 = 29_057;

/// Player selection and display order shared by the object, condition and effect models.
#[derive(Clone, Copy)]
pub(crate) struct PlayerList {
    pub flags: u32,
    pub count: u32,
}

impl PlayerList {
    /// `GetSelectedPlayer`: the player of selection line `selection`.
    pub fn player_of(&self, selection: u32) -> u32 {
        let flags = self.flags;
        let mut index = 0u32;
        let mut player = 0u32;
        if selection != u32::MAX {
            let mut b = 1u32;
            while b <= 0x80 {
                if flags & b != 0 {
                    if b == 0x80 && selection < self.count.wrapping_add(index) {
                        player = player.wrapping_add(selection.wrapping_sub(index));
                        break;
                    }
                    if selection == index {
                        break;
                    }
                    index += 1;
                }
                player += 1;
                b <<= 1;
            }
        }
        player
    }
    /// `SetSelectedPlayer`: the line of player `player`.
    pub fn line_of(&self, player: u32) -> u32 {
        let flags = self.flags;
        let mut selection = 0u32;
        let mut p = 0u32;
        let mut b = 1u32;
        while b <= 0x80 {
            if p >= player {
                break;
            }
            if flags & b != 0 {
                if b == 0x80 && selection < self.count.wrapping_add(p) {
                    selection = selection.wrapping_sub(7).wrapping_add(player);
                    break;
                }
                if selection == player {
                    break;
                }
                selection += 1;
            }
            p += 1;
            b <<= 1;
        }
        selection
    }

    pub fn len(self) -> u32 {
        (self.flags & 0x7f).count_ones() + if self.flags & PLAYER_LIST_PLAYERS != 0 { self.count } else { 0 }
    }

    pub fn label(self, line: u32, mut string: impl FnMut(u32) -> Vec<u8>) -> Vec<u8> {
        use crate::screens::editor_selt::{c_format, EeScreensSeltArg};
        if line >= self.len() {
            return Vec::new();
        }
        let player = self.player_of(line);
        if let Some((_, id)) = PLAYER_LIST_ENTRIES.get(player as usize) {
            string(*id as u32)
        } else {
            let format = string(IDS_TRIGGER_PLAYER as u32);
            c_format(&format, &[EeScreensSeltArg::Number((player - 6) as i64)])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn the_player_list_maps_lines_and_players() {
        let k = PlayerList { flags: 0x83, count: 4 };
        assert_eq!(k.player_of(0), 0); // the world
        assert_eq!(k.player_of(1), 1); // any human
        assert_eq!(k.player_of(2), 7); // player 1 (players start at 7)
        assert_eq!(k.player_of(5), 10);
        assert_eq!(k.player_of(u32::MAX), 0);
        assert_eq!(k.line_of(0), 0);
        assert_eq!(k.line_of(1), 1);
        assert_eq!(k.line_of(7), 2);
        assert_eq!(k.line_of(10), 5);
        assert_eq!(k.len(), 6);
        let label = |i| k.label(i, |id| if id == 29057 { b"Player %d".to_vec() } else { id.to_string().into_bytes() });
        assert_eq!(label(0), b"29050");
        assert_eq!(label(1), b"29051");
        assert_eq!(label(2), b"Player 1");
        assert_eq!(label(5), b"Player 4");
        assert!(label(6).is_empty());
    }
}
