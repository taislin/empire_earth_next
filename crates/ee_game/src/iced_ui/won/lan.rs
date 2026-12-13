//! The LAN lobby screen's live host: the lobby's LAN state through `ee_won_lobby::lanview`, its texts through
//! `ee_won_lobby::lobbystrings`, and its actions run on the lobby (UI thread).

use ee_won_lobby::lanview::{self, GameOption};
use ee_won_lobby::lobbystrings;

use super::super::lan_lobby;

struct LiveLanLobbyHost;

/// A lobby string of the EE game's options (`GameOptionsCtrl`).
fn options_string(key: &str) -> String {
    lobbystrings::strings().get("GameOptionsCtrl", key).map(str::to_owned).unwrap_or_default()
}

/// The Starting Epoch column's text (the lobby's `GetEpochText(start)`: the epoch's name below 16, else empty).
pub(super) fn starting_epoch_text(o: &lanview::GameOptions) -> String {
    match o.get(GameOption::StartEpoch) {
        v @ 0..=15 => options_string(&format!("Epoch{}", v + 1)),
        _ => String::new(),
    }
}

/// The Map Type column's text (the lobby's `EELobbyGetMapTypeText`: a random map's generator, else the second game
/// type's name).
pub(super) fn map_type_text(o: &lanview::GameOptions) -> String {
    if o.get(GameOption::GameType) == 0 {
        crate::gamecpp::with_world_read_lock(|| {
            ee_sim::rmap::object::generator_catalog().display_name(o.get(GameOption::MapType)).unwrap_or_default()
        })
    } else {
        options_string("GameType2")
    }
}

impl lan_lobby::LanLobbyHost for LiveLanLobbyHost {
    fn texts(&mut self) -> lan_lobby::Texts {
        let mut texts = lan_lobby::Texts::read(|r, n| lobbystrings::strings().get(r, n).map(str::to_owned));
        texts.server_labels.restore_presets(ee_won_lobby::server_filter::presets());
        texts
    }

    fn in_staging(&mut self) -> bool {
        lanview::in_staging()
    }
    fn active_tab(&mut self) -> lanview::LanTab {
        lanview::active_tab()
    }

    fn player_name(&mut self) -> String {
        lanview::player_name()
    }

    fn pending_pings(&mut self) -> usize {
        ee_won_lobby::lanview::server::pending_pings()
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
                details: g.details,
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
                details: g.details,
                starting_epoch: g.options.map(|o| starting_epoch_text(&o)).unwrap_or_default(),
                map_type: g.options.map(|o| map_type_text(&o)).unwrap_or_default(),
            })
            .collect()
    }

    fn lobby_options(&mut self) -> lanview::LobbyOptionsState {
        lanview::lobby_options()
    }

    fn help_state(&mut self) -> lanview::HelpBrowserState {
        lanview::help_state()
    }
}

pub(in super::super) fn read_lan_lobby_snapshot() -> lan_lobby::Snapshot {
    lan_lobby::Snapshot::read(&mut LiveLanLobbyHost)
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
        A::Preset(change) => change.apply(),
        A::Inspect(target, request) => lanview::server::request(target.server, &target.name, request),
        A::StopRefresh => ee_won_lobby::lanview::server::stop_refresh(),
        A::RefreshGames => lanview::refresh(),
        A::JoinGame { target, password } => {
            lanview::join(target.server, &target.name, &password);
        }
        A::HostGame { name, password } => lanview::host(&name, &password),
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
