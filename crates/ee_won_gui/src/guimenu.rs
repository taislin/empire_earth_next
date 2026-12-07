//! WONGUI's menus' keys and choices (MenuBehavior.cpp's PopupMenu, MenuBar.cpp). The C++ keeps the menus, their
//! items and submenus, the popups' windows and events, the recursion of `TryKeyDown` into the open submenu and the
//! paint; these answer:
//!
//! - a popup menu's key after its open submenu declined it (`TryKeyDown`): Left and Escape close the submenu,
//!   Right selects the submenu's first item when it has no selection; without a submenu Right opens the selected
//!   item's submenu, Up and Down move the selection (the list's keys, `guilist`);
//! - when the selection opens, keeps or closes a submenu (`CheckSubMenu`), the submenu's selection kept on its
//!   parent item (`HandleComponentEvent`), cleared when the mouse moves to another item (`ListSelChangedHook`);
//! - the menu bar: a key's state, item and step (`KeyDown`: Escape, Left and Right wrapping round the items,
//!   Return or Down opening the menu), which item the mouse picks and whether its menu opens (`CheckItem`), its
//!   menu's place, flags and avoided rectangle, a press (`MouseDown`), the events (`HandleComponentEvent`: a
//!   menu's end, a chosen item), the moves that change nothing (`MouseMove`), a new item's place (`AddItem`) and
//!   size (`MenuBarItem::SetText`).
//!
//! The original has no mnemonics: a letter key does nothing in a menu. Ints wrap (the game builds with -fwrapv).

const VK_ESCAPE: i32 = 0x1b;
const VK_LEFT: i32 = 0x25;
const VK_UP: i32 = 0x26;
const VK_RIGHT: i32 = 0x27;
const VK_DOWN: i32 = 0x28;

/// WONLobbyGUI.h's event numbers.
const EVENT_LIST_SEL_CHANGED: i32 = 22;

/// A submenu's popup flags (`CheckSubMenu`).
const SUBMENU_POPUP_FLAGS: i32 = 0x33c7;

/// `PopupMenu::TryKeyDown` after the open submenu (if any) declined the key: 0 declined, 1 close the submenu
/// (used), 2 select the submenu's first item (used), 3 check the selection's submenu (used if one opened: then its
/// first item is selected), 4 the list's key (used).
pub fn popup_key(has_sub: bool, key: i32, sub_has_sel: bool) -> u8 {
    if has_sub {
        if key == VK_LEFT || key == VK_ESCAPE {
            1
        } else if key == VK_RIGHT && !sub_has_sel {
            2
        } else {
            0
        }
    } else if key == VK_RIGHT {
        3
    } else if key == VK_UP || key == VK_DOWN {
        4
    } else {
        0
    }
}

/// `CheckSubMenu`: 0 nothing (the selection's submenu is the open one), 1 close the open submenu (the selection is
/// no menu item), 2 close the open one and open the selection's (it has an enabled submenu), 3 close the open one
/// only.
pub fn check_sub(is_item: bool, has_cur_sub: bool, same_sub: bool, item_has_sub: bool, disabled: bool) -> u8 {
    if !is_item {
        return if has_cur_sub { 1 } else { 0 };
    }
    if same_sub {
        0
    } else if item_has_sub && !disabled {
        2
    } else {
        3
    }
}

/// `PopupMenu::HandleComponentEvent`: 0 the scroll area's, 1 the submenu's selection changed (its parent item is
/// selected again when the submenu has a selection).
pub fn popup_event(from_sub: bool, event_type: i32) -> u8 {
    u8::from(from_sub && event_type == EVENT_LIST_SEL_CHANGED)
}

/// `ListSelChangedHook`: whether the open submenu's selection is cleared (the mouse chose another item).
pub fn sel_clears_sub(keyboard: bool, has_sub: bool, sel_is_sub_item: bool) -> bool {
    !keyboard && has_sub && !sel_is_sub_item
}

// ---- the C ABI

pub fn ee_won_gui_menu_submenu_flags() -> i32 {
    SUBMENU_POPUP_FLAGS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_keys() {
        assert_eq!(popup_key(true, VK_LEFT, true), 1);
        assert_eq!(popup_key(true, VK_ESCAPE, false), 1);
        assert_eq!(popup_key(true, VK_RIGHT, false), 2);
        assert_eq!(popup_key(true, VK_RIGHT, true), 0);
        assert_eq!(popup_key(true, VK_DOWN, false), 0);
        assert_eq!(popup_key(false, VK_RIGHT, false), 3);
        assert_eq!(popup_key(false, VK_UP, false), 4);
        assert_eq!(popup_key(false, VK_DOWN, true), 4);
        assert_eq!(popup_key(false, VK_LEFT, false), 0);
        assert_eq!(popup_key(false, i32::from(b'A'), false), 0);
    }

    #[test]
    fn submenus() {
        assert_eq!(check_sub(false, true, false, false, false), 1);
        assert_eq!(check_sub(false, false, false, false, false), 0);
        assert_eq!(check_sub(true, true, true, true, false), 0);
        assert_eq!(check_sub(true, true, false, true, false), 2);
        assert_eq!(check_sub(true, true, false, true, true), 3);
        assert_eq!(check_sub(true, false, false, false, false), 3);
        assert_eq!(popup_event(true, EVENT_LIST_SEL_CHANGED), 1);
        assert_eq!(popup_event(false, EVENT_LIST_SEL_CHANGED), 0);
        assert!(sel_clears_sub(false, true, false));
        assert!(!sel_clears_sub(true, true, false) && !sel_clears_sub(false, true, true));
        assert_eq!(SUBMENU_POPUP_FLAGS, 0x33c7);
    }
}
