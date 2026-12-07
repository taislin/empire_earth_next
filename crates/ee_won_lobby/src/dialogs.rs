//! The lobby dialogs' decisions (WONLobby: CreateGameDialog.cpp, CreateRoomDialog.cpp, LanPortDialog.cpp,
//! AddFriendDialog.cpp, ChooseNetworkAdapterDialog.cpp, StatusDialog.cpp). The C++ keeps the dialogs, their
//! controls, layouts, texts and events; these answer:
//!
//! - when the create button, the OK button or the add button may be pressed (`CheckInput`);
//! - the skill level a game takes from the combo (`CreateGameDialog::GetGame`), whether the Internet-only access
//!   radios show (`SetGameType`);
//! - the LAN port's range and its clash with the game port (`LanPortDialog::CheckInput`);
//! - the network adapters' order (the default entry first) and the address chosen
//!   (`NetworkAdapterListItem::Compare`, `GetSelectedAddress`);
//! - the status dialog's sizes: the message's width (30 'M's to half the root), the padding of a short message,
//!   the widening of a tall one and its first 50 ms that never shrink (`StatusDialog::SetText`).
//!
//! Ints wrap (the game builds with -fwrapv).

/// `CreateGameDialog::CheckInput` and `CreateRoomDialog::CheckInput`: a name, and a password when its field
/// shows.
pub(crate) fn create_enabled(name_len: u32, password_shown: bool, password_len: u32) -> bool {
    name_len != 0 && !(password_shown && password_len == 0)
}

/// `AddFriendDialog::CheckInput`: a name.
pub(crate) fn name_enabled(name_len: u32) -> bool {
    name_len != 0
}

/// `CreateGameDialog::GetGame`: the combo's selection as a skill level (0..4; anything else is 0).
pub(crate) fn skill_level(sel: i32) -> i32 {
    if (0..5).contains(&sel) {
        sel
    } else {
        0
    }
}

/// `CreateGameDialog::SetGameType`: the invite-only and ask-to-join radios show for Internet games (type 2) only.
pub(crate) fn internet_access(game_type: i32) -> bool {
    game_type == 2
}

/// `LanPortDialog::CheckInput`: a port of 5000 to 65535 that is not the game port.
pub(crate) fn lan_port_ok(port: i32, game_port: u16) -> bool {
    port != i32::from(game_port) && port > 4999 && port < 65536
}

/// `GetSelectedAddress`: the selected adapter's host, or the local host when none is selected.
pub(crate) fn selected_address(selected: Option<u32>, local_host: u32) -> u32 {
    selected.unwrap_or(local_host)
}

/// `StatusDialog::SetText`: the message's width: its text's width, at least 30 'M's, at most half the root.
pub(crate) fn status_body_width(text_width: i32, m_width: i32, root_width: i32) -> i32 {
    let mut w = text_width;
    let min = m_width.wrapping_mul(30);
    if w < min {
        w = min;
    }
    if w > root_width / 2 {
        w = root_width / 2;
    }
    w
}

/// `StatusDialog::SetText`: the padding above and below a message of fewer than 5 lines (`None` for longer).
/// A font of no height (a build without its fonts) gives `None` where the original divided by zero.
pub(crate) fn status_pad(label_height: i32, line_height: i32) -> Option<i32> {
    let lines = label_height.checked_div(line_height)?;
    (lines < 5).then(|| (5 - lines).wrapping_mul(line_height) / 2)
}

/// `StatusDialog::SetText`: the extra width a tall dialog takes (it grows to 5/4 of its width) when it is
/// taller than wide or reaches the root's height; `None` when it keeps its shape.
pub(crate) fn status_extra_width(
    new_width: i32,
    new_height: i32,
    root_height: i32,
    width_change: i32,
    old_width: i32,
) -> Option<i32> {
    if new_height > new_width || new_height >= root_height {
        Some(new_width.wrapping_mul(5) / 4 - width_change - old_width)
    } else {
        None
    }
}

/// `StatusDialog::SetText`: whether the dialog is still in its first 50 ms (it does not shrink then).
pub(crate) fn status_young(now: u32, start: u32) -> bool {
    now.wrapping_sub(start) < 50
}

/// `StatusDialog::SetText`: a size change, never negative.
pub fn growth(new: i32, old: i32) -> i32 {
    new.wrapping_sub(old).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_won_gui::itemobj::adapter_order;

    #[test]
    fn forms() {
        assert!(create_enabled(3, false, 0) && create_enabled(3, true, 2));
        assert!(!create_enabled(0, false, 0) && !create_enabled(3, true, 0));
        assert!(name_enabled(1) && !name_enabled(0));
        assert_eq!((skill_level(4), skill_level(5), skill_level(-1)), (4, 0, 0));
        assert!(internet_access(2) && !internet_access(1));
        assert!(lan_port_ok(5000, 6000) && lan_port_ok(65535, 6000) && !lan_port_ok(4999, 6000));
        assert!(!lan_port_ok(65536, 6000) && !lan_port_ok(6000, 6000));
        assert_eq!(adapter_order(5, 5), Some(0));
        assert_eq!(adapter_order(0, 5), Some(-1));
        assert_eq!(adapter_order(5, 0), Some(1));
        assert_eq!(adapter_order(5, 6), None);
        assert_eq!(selected_address(None, 7), 7);
        assert_eq!(selected_address(Some(0), 7), 0);
    }

    #[test]
    fn status() {
        assert_eq!(status_body_width(100, 10, 1024), 300);
        assert_eq!(status_body_width(900, 10, 1024), 512);
        assert_eq!(status_pad(26, 13), Some(19));
        assert_eq!(status_pad(65, 13), None);
        assert_eq!(status_extra_width(300, 400, 768, 50, 250), Some(75));
        assert_eq!(status_extra_width(400, 300, 768, 50, 250), None);
        assert_eq!(status_extra_width(400, 300, 300, 50, 250), Some(200));
        assert!(status_young(49, 0) && !status_young(50, 0) && status_young(10, u32::MAX - 5));
        assert_eq!((growth(5, 9), growth(9, 5)), (0, 4));
    }
}
