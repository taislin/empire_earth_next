//! User options shared by the two Internet lobby layouts.
use super::*;
use ee_won_lobby::lanview::PlayerCommand as Command;
use iced_widget::column;

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Labels {
    remove: String,
    block: String,
    unblock: String,
    away: String,
    back: String,
    invite: String,
    uninvite: String,
    anonymous: String,
    chat: String,
    game: String,
    both: String,
}

impl Labels {
    pub(super) fn read(get: impl Fn(&str, &str) -> String) -> Self {
        Self {
            remove: get("ClientOptionsCtrl", "RemoveFromFriends"),
            block: get("ClientOptionsCtrl", "Block"),
            unblock: get("ClientOptionsCtrl", "Unblock"),
            away: get("ClientOptionsCtrl", "SetAFK"),
            back: get("ClientOptionsCtrl", "ClearAFK"),
            invite: get("ClientOptionsCtrl", "Invite"),
            uninvite: get("ClientOptionsCtrl", "Uninvite"),
            anonymous: get("ChatCtrl", "ClientIsAnonymous"),
            chat: get("ChatCtrl", "ClientInChat"),
            game: get("ChatCtrl", "ClientInGame"),
            both: get("ChatCtrl", "ClientInGameAndChat"),
        }
    }

    fn location(&self, player: &WonPlayerRow) -> String {
        let p = &player.options;
        let template = match (p.anonymous, p.chat.is_empty(), p.game.is_empty()) {
            (true, _, _) => &self.anonymous,
            (_, true, true) => return player.name.clone(),
            (_, true, false) => &self.game,
            (_, false, true) => &self.chat,
            (_, false, false) => &self.both,
        };
        fill_marks_with_room(template, &player.name, &p.game, &p.chat, "")
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Target {
    pub id: u16,
    pub user_id: u32,
    pub name: String,
}

impl From<&WonPlayerRow> for Target {
    fn from(p: &WonPlayerRow) -> Self {
        Self { id: p.id, user_id: p.options.user_id, name: p.name.clone() }
    }
}

impl Target {
    pub(super) fn matches(&self, p: &WonPlayerRow) -> bool {
        self.id == p.id && self.user_id == p.options.user_id && self.name == p.name
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Edit {
    Open(Target),
    Close,
    Whisper,
    Run(Command),
    Moderate(AdminActionKind),
}

impl WonRootScreen {
    pub(super) fn edit_users(&mut self, edit: Edit) -> Vec<Action> {
        if self.snapshot.sub_view != WonSubView::InternetLobby
            || !self.snapshot.is_logged_in
            || self.friends.open
            || self.lobby_modal != LobbyModal::None
        {
            return Vec::new();
        }
        if let Edit::Open(target) = edit {
            if let Some(idx) = self.snapshot.players.iter().position(|p| target.matches(p)) {
                self.snapshot.selected_player = Some(idx);
                self.user_menu = Some(target);
            }
            return Vec::new();
        }
        let Some(target) = self.user_menu.take() else { return Vec::new() };
        let Some(p) = self.selected_player().filter(|p| target.matches(p)) else { return Vec::new() };
        match edit {
            Edit::Whisper if !p.is_local => self.update(Message::PrepareWhisperSelected),
            Edit::Moderate(kind) if !p.is_local && self.snapshot.is_moderator => {
                self.update(Message::OpenAdminActionModal);
                self.admin_form.kind = kind;
                Vec::new()
            }
            Edit::Run(command) => {
                let enabled = match command {
                    Command::Away(value) => p.is_local && p.options.away != value,
                    Command::Ignore(value) => !p.is_local && p.is_ignored != value,
                    Command::Block(value) => !p.is_local && p.options.blocked == Some(!value),
                    Command::Invite(value) => !p.is_local && p.options.invited == Some(!value),
                    Command::Friend(value) => !p.is_local && target.user_id != 0 && p.is_friend != value,
                };
                if enabled {
                    return vec![Action::PlayerMenu { target, command }];
                }
                Vec::new()
            }
            _ => Vec::new(),
        }
    }
}

impl<'a> WonInternetLobbyView<'a> {
    pub(super) fn player_target<R: UiRenderer + 'static>(
        &self,
        p: &WonPlayerRow,
        row: Element<'a, Message, R>,
    ) -> Element<'a, Message, R> {
        let target = Target::from(p);
        iced_widget::mouse_area(row).on_right_press(Message::Users(Edit::Open(target))).into()
    }

    pub(super) fn side_panel<R: UiRenderer + 'static>(&self, sx: f32, sy: f32) -> Option<Element<'a, Message, R>> {
        let s = self.screen;
        if s.friends.open {
            return Some(self.friend_panel(sx, sy));
        }
        let target = s.user_menu.as_ref()?;
        let p = s.selected_player().filter(|p| target.matches(p))?;
        let t = &s.snapshot.texts;
        let labels = &t.user_labels;
        let control = |key: &'static str, label: &str, edit: Edit| -> Element<'a, Message, R> {
            ProbeWrap::new(
                key,
                label,
                container(s.option_button(label, sx, sy).translucent(true).on_press(Message::Users(edit)))
                    .width(Length::Fill)
                    .height(22.0 * sy),
            )
            .into()
        };
        let location = labels.location(p);
        let mut actions = column![s.paragraph(&location, LobbyFontId::Default, sy, Color::WHITE, 215.0 * sx, false)]
            .width(Length::Fill)
            .spacing(2.0 * sy);
        if p.is_local {
            let away = p.options.away;
            actions = actions.push(control(
                "won_user_away",
                if away { &labels.back } else { &labels.away },
                Edit::Run(Command::Away(!away)),
            ));
        } else {
            actions = actions.push(control("won_user_whisper", &t.whisper, Edit::Whisper));
            if let Some(invited) = p.options.invited {
                actions = actions.push(control(
                    "won_user_invite",
                    if invited { &labels.uninvite } else { &labels.invite },
                    Edit::Run(Command::Invite(!invited)),
                ));
            }
            if p.options.user_id != 0 {
                actions = actions.push(control(
                    "won_user_friend",
                    if p.is_friend { &labels.remove } else { &t.add_friend },
                    Edit::Run(Command::Friend(!p.is_friend)),
                ));
            }
            actions = actions.push(control(
                "won_user_ignore",
                if p.is_ignored { &t.unignore } else { &t.ignore },
                Edit::Run(Command::Ignore(!p.is_ignored)),
            ));
            if let Some(blocked) = p.options.blocked {
                actions = actions.push(control(
                    "won_user_block",
                    if blocked { &labels.unblock } else { &labels.block },
                    Edit::Run(Command::Block(!blocked)),
                ));
            }
            if s.snapshot.is_moderator {
                use AdminActionKind::*;
                let mute = if p.is_muted { Unmute } else { Mute };
                let admin = |key, kind| control(key, t.admin_kind(kind), Edit::Moderate(kind));
                actions = actions
                    .push(row![admin("won_user_warn", Warn), admin("won_user_mute", mute)].spacing(2.0 * sx))
                    .push(row![admin("won_user_kick", Kick), admin("won_user_ban", Ban)].spacing(2.0 * sx));
            }
        }
        Some(
            column![
                scrollable(actions).width(Length::Fill).height(Length::Fill),
                control("won_user_cancel", &t.cancel, Edit::Close)
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .spacing(3.0 * sy)
            .into(),
        )
    }
}
