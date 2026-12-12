//! The room chooser shares the routing snapshot with the lobby sidebar.
//! Clicking a row only changes the pending choice. Routing owns membership.
use super::*;
use iced_widget::column;

impl WonInternetSnapshot {
    pub(super) fn current_room_index(&self) -> Option<usize> {
        self.current_room.and_then(|id| self.rooms.iter().position(|r| r.id == id))
    }
}

impl WonRootScreen {
    pub(super) fn current_room_label(&self) -> &str {
        let snapshot = &self.snapshot;
        snapshot
            .current_room
            .and_then(|id| snapshot.rooms.iter().find(|room| room.id == id))
            .map_or(&snapshot.texts.disconnected, |room| &room.name)
    }

    pub(super) fn open_room_picker(&mut self) {
        self.user_menu = None;
        self.lobby_modal = LobbyModal::ChooseRoom;
        self.snapshot.selected_room = self.snapshot.current_room_index();
    }

    fn room_to_join(&self) -> Option<usize> {
        let index = self.snapshot.selected_room?;
        let room = self.snapshot.rooms.get(index)?;
        (Some(room.id) != self.snapshot.current_room && (room.max_users == 0 || room.user_count < room.max_users))
            .then_some(index)
    }

    pub(super) fn join_selected_room(&mut self) -> Vec<Action> {
        let Some(index) = self.room_to_join() else { return Vec::new() };
        let room = &self.snapshot.rooms[index];
        self.lobby_modal = LobbyModal::None;
        vec![Action::JoinRoom { room_id: room.id, room_name: room.name.clone() }]
    }

    pub(super) fn edit_rooms(&mut self, msg: Message) -> Vec<Action> {
        if self.snapshot.sub_view != WonSubView::InternetLobby || !self.snapshot.is_logged_in {
            return Vec::new();
        }
        match msg {
            Message::ChangeRoom if self.lobby_modal == LobbyModal::None => {
                self.open_room_picker();
                vec![Action::RefreshRooms]
            }
            _ if self.lobby_modal != LobbyModal::ChooseRoom => Vec::new(),
            Message::RefreshRooms => vec![Action::RefreshRooms],
            Message::PickRoom(id, name) => {
                self.snapshot.selected_room = self.snapshot.rooms.iter().position(|r| r.id == id && r.name == name);
                if id.group.is_none() && self.snapshot.selected_room.is_some() {
                    return vec![Action::PreviewServer { id, name }];
                }
                Vec::new()
            }
            Message::JoinPickedRoom => self.join_selected_room(),
            _ => Vec::new(),
        }
    }
}

impl<'a> WonInternetLobbyView<'a> {
    pub(super) fn push_room_picker<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let t = &s.snapshot.texts;
        let skin = &s.assets.won;
        let rect = skin.layout.internet.lobby_modal;
        layers.push(place_design(rect, size, NineSlicePanel::new(skin.dialog_back.clone(), sx, sy)));
        let mut list = column![].spacing(2.0 * sy).width(Length::Fill);
        for (i, room) in s.snapshot.rooms.iter().enumerate() {
            let selected = s.snapshot.selected_room == Some(i);
            let count = if room.max_users > 0 {
                format!("{}/{}", room.user_count, room.max_users)
            } else {
                room.user_count.to_string()
            };
            let name = if room.has_password { format!("* {}", room.name) } else { room.name.clone() };
            let font = if selected { LobbyFontId::Bold } else { LobbyFontId::Default };
            let color = if Some(room.id) == s.snapshot.current_room { LOGIN_TITLE_COLOR } else { Color::WHITE };
            let row = row![
                container(s.label(&name, font, sy, color)).width(Length::Fill).clip(true),
                s.label(&count, LobbyFontId::Default, sy, SUBHEADER_COLOR)
            ]
            .spacing(6.0 * sx)
            .align_y(alignment::Vertical::Center);
            list = list.push(
                button(row)
                    .on_press(Message::PickRoom(room.id, room.name.clone()))
                    .style(row_button_style(selected, i % 2 == 1))
                    .padding([4.0 * sy, 6.0 * sx])
                    .width(Length::Fill),
            );
        }
        if s.snapshot.rooms.is_empty() {
            list = list.push(s.label(&t.disconnected, LobbyFontId::Default, sy, MUTED_TEXT));
        }
        let list_box = Stack::with_children(vec![
            Element::from(SunkenFrame3D { thickness: 1.0, fill: Some(INPUT_BG) }),
            container(scrollable(list).width(Length::Fill).height(Length::Fill))
                .padding([6.0 * sy, 8.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        ])
        .width(Length::Fill)
        .height(Length::Fill);
        let control = |key: &'static str, label: &str, msg: Option<Message>| -> Element<'a, Message, R> {
            ProbeWrap::new(
                key,
                label,
                s.option_button(label, sx, sy).translucent(true).disabled(msg.is_none()).on_press_maybe(msg),
            )
            .into()
        };
        let body = column![
            row![
                container(s.label(&t.rooms_title, LobbyFontId::Bold, sy, LOGIN_TITLE_COLOR)).width(Length::Fill),
                container(Element::from(WonSpriteButton::new(
                    skin.close_button.clone(),
                    Some(Message::CancelLobbyModal)
                )))
                .width(20.0 * sx)
                .height(20.0 * sy),
            ]
            .align_y(alignment::Vertical::Center),
            container(Element::from(EtchedSeparator)).width(Length::Fill).height(2.0),
            list_box,
            row![
                control("won_picker_refresh", &t.refresh, Some(Message::RefreshRooms)),
                control("won_picker_create", &t.create_room, Some(Message::OpenCreateRoomModal)),
                control("won_picker_join", &t.join_room, s.room_to_join().map(|_| Message::JoinPickedRoom)),
                control("won_picker_cancel", &t.cancel, Some(Message::CancelLobbyModal)),
            ]
            .spacing(4.0 * sx)
            .width(Length::Fill)
            .height(29.0 * sy),
        ]
        .padding([14.0 * sy, 16.0 * sx])
        .spacing(8.0 * sy)
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_design(rect, size, body));
    }
}
