//! Shared Friends tab for the main and room browser layouts.
use super::*;
use ee_won_lobby::lanview::{FriendStatus, InternetFriendAction as Action};
use iced_widget::column;

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Labels {
    add: String,
    remove: String,
    locate: String,
    refresh: String,
    locate_menu: String,
    refresh_menu: String,
    remove_menu: String,
    join: String,
    offline: String,
    online: String,
    playing: String,
    chatting: String,
}

impl Labels {
    pub(super) fn read(get: impl Fn(&str, &str) -> String) -> Self {
        Self {
            add: get("FriendsListCtrl", "Add"),
            remove: get("FriendsListCtrl", "Remove"),
            locate: get("FriendsListCtrl", "Locate"),
            refresh: get("FriendsListCtrl", "Refresh"),
            locate_menu: get("FriendOptionsCtrl", "Locate"),
            refresh_menu: get("FriendOptionsCtrl", "RefreshList"),
            remove_menu: get("FriendOptionsCtrl", "RemoveFromFriends"),
            join: get("RoomCtrl", "JoinRoom"),
            offline: get("ChatCtrl", "FriendIsNotOnline"),
            online: get("ChatCtrl", "FriendIsOn"),
            playing: get("ChatCtrl", "FriendIsPlaying"),
            chatting: get("ChatCtrl", "FriendIsChatting"),
        }
    }

    fn status(&self, friend: &InternetFriend) -> String {
        let template = match friend.status {
            FriendStatus::Offline => &self.offline,
            FriendStatus::Online => &self.online,
            FriendStatus::Locating => return format!("{}…", friend.name),
            FriendStatus::InChat => &self.chatting,
            FriendStatus::InGame => &self.playing,
        };
        fill_marks(template, &friend.name, &friend.location, "")
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Edit {
    Show(bool),
    Select(u32),
    Menu(u32),
    CloseMenu,
    Run(Action),
}

#[derive(Default)]
pub(super) struct Panel {
    pub(super) open: bool,
    selected: Option<u32>,
    menu: bool,
}

impl Panel {
    fn selected<'a>(&self, rows: &'a [InternetFriend]) -> Option<&'a InternetFriend> {
        rows.iter().find(|row| Some(row.user_id) == self.selected)
    }

    pub(super) fn refresh(&mut self, rows: &[InternetFriend]) {
        if self.selected(rows).is_none() {
            self.selected = None;
            self.menu = false;
        }
    }

    pub(super) fn update(&mut self, edit: Edit, rows: &[InternetFriend]) -> Option<Action> {
        match edit {
            Edit::Show(show) => {
                self.open = show;
                self.menu = false;
            }
            _ if !self.open => {}
            Edit::Select(id) | Edit::Menu(id) => {
                if id != 0 && rows.iter().any(|r| r.user_id == id) {
                    self.menu = edit == Edit::Menu(id) || self.selected == Some(id);
                    self.selected = Some(id);
                }
            }
            Edit::CloseMenu => self.menu = false,
            Edit::Run(action) => {
                self.menu = false;
                match action {
                    Action::Add | Action::Refresh => return Some(action),
                    Action::Locate(id) | Action::Remove(id) | Action::JoinRoom(id) => {
                        let row = self.selected(rows)?;
                        if id != row.user_id
                            || (matches!(action, Action::Locate(_)) && row.status == FriendStatus::Locating)
                            || (matches!(action, Action::JoinRoom(_)) && row.status != FriendStatus::InChat)
                        {
                            return None;
                        }
                    }
                }
                return Some(action);
            }
        }
        None
    }
}

impl<'a> WonInternetLobbyView<'a> {
    pub(super) fn friend_tab<R: UiRenderer + 'static>(
        &self,
        friends: bool,
        sx: f32,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let t = &self.screen.snapshot.texts;
        let (key, label) = if friends { ("won_friends_tab", &t.friends) } else { ("won_users_tab", &t.users) };
        ProbeWrap::new(
            key,
            label.clone(),
            self.screen
                .option_button(label, sx, sy)
                .translucent(true)
                .single_line(true)
                .on_press(Message::Friends(Edit::Show(friends))),
        )
        .into()
    }

    pub(super) fn friend_panel<R: UiRenderer + 'static>(&self, sx: f32, sy: f32) -> Element<'a, Message, R> {
        let s = self.screen;
        let t = &s.snapshot.texts.friend_labels;
        let rows = &s.snapshot.friends;
        let selected = s.friends.selected(rows);
        let control = |key: &'static str, label: &str, edit: Option<Edit>| -> Element<'a, Message, R> {
            ProbeWrap::new(
                key,
                label,
                s.option_button(label, sx, sy)
                    .translucent(true)
                    .disabled(edit.is_none())
                    .on_press_maybe(edit.map(Message::Friends)),
            )
            .into()
        };
        let locate =
            selected.filter(|r| r.status != FriendStatus::Locating).map(|r| Edit::Run(Action::Locate(r.user_id)));
        let remove = selected.map(|r| Edit::Run(Action::Remove(r.user_id)));
        let refresh = Some(Edit::Run(Action::Refresh));
        let status = |friend: &InternetFriend| {
            let info = s.paragraph(&t.status(friend), LobbyFontId::Default, sy, Color::WHITE, 220.0 * sx, false);
            scrollable(info).width(Length::Fill).height(48.0 * sy)
        };
        if let Some(friend) = selected.filter(|_| s.friends.menu) {
            let join = (friend.status == FriendStatus::InChat).then_some(Edit::Run(Action::JoinRoom(friend.user_id)));
            let mut menu = column![status(friend)].spacing(3.0 * sy);
            for item in [
                control("won_friend_join", &t.join, join),
                control("won_friend_locate", &t.locate_menu, locate),
                control("won_friend_refresh", &t.refresh_menu, refresh),
                control("won_friend_remove", &t.remove_menu, remove),
                control("won_friend_cancel", &s.snapshot.texts.cancel, Some(Edit::CloseMenu)),
            ] {
                menu = menu.push(container(item).width(Length::Fill).height(26.0 * sy));
            }
            return menu.width(Length::Fill).into();
        }
        let mut list = column![].spacing(2.0 * sy).width(Length::Fill);
        for (idx, friend) in rows.iter().enumerate() {
            let id = friend.user_id;
            let selected = s.friends.selected == Some(id);
            let color = match friend.status {
                FriendStatus::Offline => MUTED_TEXT,
                FriendStatus::Locating => LOGIN_TITLE_COLOR,
                FriendStatus::InChat => BADGE_FRIEND_COLOR,
                FriendStatus::InGame => BADGE_MOD_COLOR,
                FriendStatus::Online => Color::WHITE,
            };
            let font = if selected { LobbyFontId::Bold } else { LobbyFontId::Default };
            let entry = button(s.label(&friend.name, font, sy, color))
                .on_press(Message::Friends(Edit::Select(id)))
                .width(Length::Fill)
                .padding([3.0 * sy, 5.0 * sx])
                .style(row_button_style(selected, idx % 2 == 1));
            list = list.push(iced_widget::mouse_area(entry).on_right_press(Message::Friends(Edit::Menu(id))));
        }
        let controls = row![
            control("won_friend_add", &t.add, Some(Edit::Run(Action::Add))),
            control("won_friend_remove", &t.remove, remove),
            control("won_friend_locate", &t.locate, locate),
            control("won_friend_refresh", &t.refresh, refresh),
        ]
        .spacing(3.0 * sx)
        .width(Length::Fill)
        .height(26.0 * sy);
        let mut panel = column![scrollable(list).width(Length::Fill).height(Length::Fill)];
        if let Some(friend) = selected {
            panel = panel.push(status(friend));
        }
        panel.push(controls).spacing(4.0 * sy).width(Length::Fill).height(Length::Fill).into()
    }
}
