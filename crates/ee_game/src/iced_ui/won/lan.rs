//! The LAN lobby screen's live host: the lobby's LAN state through `ee_won_lobby::lanview`, its texts through
//! `ee_won_lobby::lobbystrings`, and its actions run on the lobby (UI thread).

use ee_won_lobby::lanview::{self, GameOption, SlotOption};
use ee_won_lobby::lobbystrings;

use super::super::lan_lobby;

struct LiveLanLobbyHost;

/// A lobby string of the EE game's options (`GameOptionsCtrl`).
fn options_string(key: &str) -> String {
    lobbystrings::strings().get("GameOptionsCtrl", key).map(str::to_owned).unwrap_or_default()
}

/// The Starting Epoch column's text (the lobby's `GetEpochText(start)`: the epoch's name below 16, else empty).
fn starting_epoch_text(o: &lanview::GameOptions) -> String {
    match o.get(GameOption::StartEpoch) {
        v @ 0..=15 => options_string(&format!("Epoch{}", v + 1)),
        _ => String::new(),
    }
}

/// The Map Type column's text (the lobby's `EELobbyGetMapTypeText`: a random map's generator, else the second game
/// type's name).
fn map_type_text(o: &lanview::GameOptions) -> String {
    if o.get(GameOption::GameType) == 0 {
        crate::gamecpp::with_world_read_lock(|| {
            ee_sim::rmap::object::generator_display_name(o.get(GameOption::MapType)).unwrap_or_default()
        })
    } else {
        options_string("GameType2")
    }
}

impl lan_lobby::LanLobbyHost for LiveLanLobbyHost {
    fn texts(&mut self) -> lan_lobby::Texts {
        lan_lobby::Texts::read(|r, n| lobbystrings::strings().get(r, n).map(str::to_owned))
    }

    fn active_tab(&mut self) -> lanview::LanTab {
        lanview::active_tab()
    }

    fn player_name(&mut self) -> String {
        lanview::player_name()
    }

    fn games(&mut self) -> Vec<lan_lobby::LanGameRow> {
        lanview::games()
            .into_iter()
            .map(|g| lan_lobby::LanGameRow {
                key: g.key,
                name: g.name,
                address: g.address,
                players: g.players,
                max_players: g.max_players,
                ping: g.ping,
                has_password: g.has_password,
                in_progress: g.in_progress,
                joinable: g.joinable,
                skill: g.skill,
                show_details: g.show_details,
                starting_epoch: g.options.map(|o| starting_epoch_text(&o)).unwrap_or_default(),
                map_type: g.options.map(|o| map_type_text(&o)).unwrap_or_default(),
            })
            .collect()
    }

    fn direct_games(&mut self) -> Vec<lan_lobby::LanGameRow> {
        lanview::direct_games()
            .into_iter()
            .map(|g| lan_lobby::LanGameRow {
                key: g.key,
                name: g.name,
                address: g.address,
                players: g.players,
                max_players: g.max_players,
                ping: g.ping,
                has_password: g.has_password,
                in_progress: g.in_progress,
                joinable: g.joinable,
                skill: g.skill,
                show_details: g.show_details,
                starting_epoch: g.options.map(|o| starting_epoch_text(&o)).unwrap_or_default(),
                map_type: g.options.map(|o| map_type_text(&o)).unwrap_or_default(),
            })
            .collect()
    }

    fn in_staging(&mut self) -> bool {
        lanview::in_staging()
    }

    fn is_host(&mut self) -> bool {
        lanview::is_captain()
    }

    fn is_ready(&mut self) -> bool {
        lanview::is_ready()
    }

    fn staging_players(&mut self) -> Vec<lan_lobby::StagingPlayer> {
        staging_players()
    }

    fn chat_log(&mut self) -> Vec<lan_lobby::ChatEntry> {
        lanview::chat()
            .into_iter()
            .map(|l| lan_lobby::ChatEntry { sender: l.sender, text: l.text, team: l.team, whisper: l.whisper })
            .collect()
    }

    fn game_settings(&mut self) -> lan_lobby::GameSettingsSummary {
        lan_lobby::GameSettingsSummary { game_name: lanview::game_name(), lines: option_lines() }
    }

    fn lobby_options(&mut self) -> lanview::LobbyOptionsState {
        lanview::lobby_options()
    }

    fn help_state(&mut self) -> lanview::HelpBrowserState {
        lanview::help_state()
    }
}

/// The current game's players: its clients with their slots (slot order; clients without a slot last).
pub(super) fn staging_players() -> Vec<lan_lobby::StagingPlayer> {
    let slots = lanview::slots();
    let mut players: Vec<lan_lobby::StagingPlayer> = lanview::clients()
        .into_iter()
        .map(|c| {
            let slot = slots.iter().find(|s| s.client == Some(c.id));
            let color = slot.map_or(0, |s| s.color);
            lan_lobby::StagingPlayer {
                id: c.id,
                slot: slot.map(|s| s.index),
                name: c.name,
                team: slot.map_or(0, |s| s.team),
                color,
                color_rgb: lanview::player_color(color),
                ready: c.ready,
                is_host: c.captain,
                is_local: c.is_me,
            }
        })
        .collect();
    players.sort_by_key(|p| p.slot.unwrap_or(u8::MAX));
    players
}

/// The game's options in the lobby's words (`GameOptionsCtrl`'s labels and values).
fn option_lines() -> Vec<(String, String)> {
    let Some(o) = lanview::options() else { return Vec::new() };
    let t = |name: &str| lobbystrings::text("GameOptionsCtrl", name);
    let indexed = |prefix: &str, v: u32| lobbystrings::text("GameOptionsCtrl", &format!("{prefix}{}", v + 1));
    let mut lines = vec![
        (t("MapSize"), indexed("MapSize", o.get(GameOption::MapSize))),
        (t("StartingEpoch"), indexed("Epoch", o.get(GameOption::StartEpoch))),
        (t("EndingEpoch"), indexed("Epoch", o.get(GameOption::EndEpoch))),
        (t("GameUnitLimit"), o.get(GameOption::UnitLimit).to_string()),
    ];
    if let Some(file) = lanview::transfer() {
        lines.push((t("GameType"), file.file_name));
    }
    lines
}

pub(in super::super) fn read_lan_lobby_snapshot() -> lan_lobby::Snapshot {
    let mut snap = lan_lobby::Snapshot::read(&mut LiveLanLobbyHost);
    // Match `ee_won_gui`'s `ServerListCtrl` (`sel: -1`): no game row is highlighted until the user clicks one.
    snap.selected_game = None;
    snap
}

pub(in super::super) fn dispatch_lan_lobby_action(action: lan_lobby::Action) {
    use lan_lobby::Action as A;
    match action {
        A::SelectTab(tab) => lanview::set_active_tab(tab),
        A::AddDirectConnect => lanview::add_direct_connect(),
        A::RemoveDirectConnect(key) => {
            lanview::remove_direct_connect(key);
        }
        A::SetPlayerName(name) => lanview::set_player_name(&name),
        A::RefreshGames => lanview::refresh(),
        A::JoinGame { key, password } => {
            lanview::join(key, &password);
        }
        A::HostGame { name, password } => lanview::host(&name, &password),
        A::SendChat { text, team } => {
            lanview::send_chat(&text, team);
        }
        A::ToggleReady | A::LaunchGame => lanview::toggle_ready_or_start(),
        A::LeaveGame => lanview::leave(),
        A::KickPlayer(id) => lanview::kick(id, false),
        A::SetSlotTeam { slot, team } => lanview::set_slot_option(slot, SlotOption::Team, team),
        A::SetSlotColor { slot, color } => lanview::set_slot_option(slot, SlotOption::Color, color),
        A::SetOptionFlag { flag, value } => lanview::set_lobby_option_flag(flag, value),
        A::SetDefaultTab(tab_name) => lanview::set_default_tab(&tab_name),
        A::SetConnectionSpeed(idx) => lanview::set_connection_speed_index(idx),
        A::AddLanUsername => lanview::add_lan_name_dialog(),
        A::RemoveLanUsername => lanview::remove_lan_name(),
        A::ChangeLanBroadcastPort => lanview::change_lan_broadcast_port_dialog(),
        A::ChooseNetworkAdapter => lanview::choose_network_adapter_dialog(),
        A::ResetFilters => lanview::reset_filters(),
        A::RestoreDefaults => lanview::restore_defaults(),
        A::HelpAction(act) => lanview::help_action(act),
        A::ExitLobby => lanview::exit_lobby(),
    }
}
