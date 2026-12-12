use super::{announcement, LoginPage};

#[test]
fn announcements_keep_game_before_system_and_skip_missing_lines() {
    assert_eq!(announcement("game", "system"), "game\nsystem");
    assert_eq!(announcement("game", ""), "game");
    assert_eq!(announcement("", "system"), "system");
    assert_eq!(announcement("", ""), "");
}

#[test]
fn login_panel_indices_are_stable_and_invalid_requests_are_ignored() {
    use LoginPage::*;
    assert_eq!(LoginPage::default(), Announcements);
    for (index, page) in [Announcements, CreateAccount, LostPassword, LostUsername].into_iter().enumerate() {
        assert_eq!(LoginPage::from_index(index as i32), Some(page));
    }
    assert_eq!(LoginPage::from_index(-1), None);
    assert_eq!(LoginPage::from_index(4), None);
}

#[test]
fn only_game_browsers_report_a_game_screen_type() {
    use super::Screen;
    use crate::lanview::LanTab;
    for tab in [LanTab::Lan, LanTab::DirectConnect, LanTab::Options, LanTab::Help, LanTab::Game] {
        assert_eq!(Screen::Login.game_type(tab), 0);
        assert_eq!(Screen::Internet.game_type(tab), 2);
        assert_eq!(
            Screen::Lan.game_type(tab),
            match tab {
                LanTab::Lan => 1,
                LanTab::DirectConnect => 3,
                _ => 0,
            }
        );
    }
}
