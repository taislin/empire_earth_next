//! The staging screen's live host (`won_staging.rs`): the current game's slots, options and chat through
//! `ee_won_lobby::lanview`, its texts through `ee_won_lobby::lobbystrings`, the map types from the game's random map
//! generators (as the old GUI's map type combo, `EELobbyFillMapTypeCombo`), and the screen's actions run on the
//! lobby (UI thread). The lobby has no observer slots (the room shows none), and no countdown: Start Game starts.

use ee_won_lobby::lanview::{self, GameOption, SlotOption, SlotState};
use ee_won_lobby::lobbystrings;

use super::super::won_staging::{self as ws, SlotKind, TeamChoice};

struct LiveWonStagingHost;

impl ws::WonStagingHost for LiveWonStagingHost {
    fn join_requests(&mut self) -> Vec<lanview::JoinRequest> {
        lanview::join_requests()
    }

    fn internet(&mut self) -> bool {
        lanview::on_internet_screen()
    }
    fn texts(&mut self) -> ws::Texts {
        ws::Texts::read(|r, n| lobbystrings::strings().get(r, n).map(str::to_owned))
    }

    fn map_types(&mut self) -> Vec<String> {
        use ee_sim::rmap::object::{ee_rmap_generator_count, generator_display_name};
        crate::gamecpp::with_world_read_lock(|| {
            (0..ee_rmap_generator_count()).map(|i| generator_display_name(i).unwrap_or_default()).collect()
        })
    }

    fn colors(&mut self) -> Vec<[u8; 3]> {
        (0..lanview::PLAYER_COLORS).map(lanview::player_color).collect()
    }

    fn local_player_id(&mut self) -> u16 {
        lanview::clients().iter().find(|c| c.is_me).map_or(0, |c| c.id.0)
    }

    fn local_player_name(&mut self) -> String {
        if lanview::on_internet_screen() {
            lanview::internet_user_name()
        } else {
            lanview::player_name()
        }
    }

    fn is_host(&mut self) -> bool {
        lanview::is_captain()
    }

    fn slots(&mut self) -> Vec<ws::PlayerSlot> {
        let clients = lanview::clients();
        lanview::slots()
            .into_iter()
            .map(|s| {
                let mut slot = ws::PlayerSlot::open(s.index);
                let client = s.client.and_then(|id| clients.iter().find(|c| c.id == id));
                slot.kind = match (s.state, client) {
                    (SlotState::Client, Some(c)) => SlotKind::Human {
                        player_id: c.id.0,
                        name: c.name.clone(),
                        ping_ms: c.ping.unwrap_or(0),
                        is_host: c.captain,
                        is_local: c.is_me,
                    },
                    (SlotState::Computer, _) => SlotKind::Computer,
                    (SlotState::Closed, _) => SlotKind::Closed,
                    _ => SlotKind::Open,
                };
                slot.observing = slot.kind.is_human() && s.observing;
                slot.ready = client.is_some_and(|c| c.ready || c.captain);
                slot.team = if s.team == 0 { TeamChoice::None } else { TeamChoice::Numbered(s.team) };
                slot.color_idx = s.color;
                slot.citizens = if s.citizens == 0 { 5 } else { s.citizens.clamp(1, 20) };
                slot
            })
            .collect()
    }

    fn observers(&mut self) -> Vec<ws::ObserverSlot> {
        Vec::new()
    }

    fn settings(&mut self) -> ws::GameSettings {
        let mut g = ws::GameSettings { game_name: lanview::game_name(), ..Default::default() };
        let Some(o) = lanview::options() else { return g };
        let idx = |option| o.get(option) as usize;
        g.game_mode = match o.get(GameOption::GameType) {
            1 => ws::GameMode::SavedGame,
            2 => ws::GameMode::Scenario,
            _ => ws::GameMode::RandomMap,
        };
        g.selected_file = lanview::transfer().map(|t| t.file_name);
        g.map_type_idx = idx(GameOption::MapType);
        g.map_size_idx = idx(GameOption::MapSize);
        g.starting_epoch_idx = idx(GameOption::StartEpoch);
        g.ending_epoch_idx = idx(GameOption::EndEpoch);
        g.resources_idx = idx(GameOption::Resources);
        g.game_speed_idx = idx(GameOption::Speed);
        g.variant_idx = idx(GameOption::Variant);
        g.difficulty_idx = idx(GameOption::Difficulty);
        g.unit_limit = o.get(GameOption::UnitLimit);
        g.wonders_idx = idx(GameOption::Wonders);
        g.reveal_map = o.get(GameOption::RevealMap) != 0;
        g.lock_teams = o.get(GameOption::LockTeams) != 0;
        g.lock_speed = o.get(GameOption::LockSpeed) != 0;
        g.custom_civs_allowed = o.get(GameOption::CustomCivs) != 0;
        g.victory_allowed = o.get(GameOption::Victory) != 0;
        g
    }

    fn file_transfer(&mut self) -> Option<ws::FileTransferState> {
        let t = lanview::transfer()?;
        let clients = lanview::clients();
        let players = lanview::slots()
            .into_iter()
            .filter_map(|s| {
                let c = clients.iter().find(|c| Some(c.id) == s.client)?;
                Some(ws::PlayerTransfer {
                    player_id: c.id.0,
                    player_name: c.name.clone(),
                    percent: s.transfer_percent,
                    status: if s.transfer_percent >= 100 {
                        ws::TransferStatus::Complete
                    } else {
                        ws::TransferStatus::Transferring
                    },
                })
            })
            .collect();
        Some(ws::FileTransferState { file_name: t.file_name, file_size_bytes: 0, checksum: 0, players })
    }

    fn chat_peers(&mut self) -> Vec<lanview::WhisperTarget> {
        lanview::game_peers()
    }

    fn chat_log(&mut self) -> Vec<ws::ChatEntry> {
        lanview::chat()
            .into_iter()
            .map(|l| ws::ChatEntry {
                sender: l.sender,
                text: l.text,
                is_system: l.system,
                emote: l.emote,
                is_team: l.team,
                whisper: l.whisper,
            })
            .collect()
    }

    fn status_banner(&mut self) -> String {
        // the header names the game already (`settings().game_name`)
        String::new()
    }

    fn active_tab(&mut self) -> ws::StagingTab {
        match lanview::staging_bottom_tab() {
            lanview::StagingBottomTab::GameOptions => ws::StagingTab::GameOptions,
            lanview::StagingBottomTab::TeamChat => ws::StagingTab::TeamChat,
        }
    }
}

pub(in super::super) fn read_won_staging_snapshot() -> ws::Snapshot {
    ws::Snapshot::read(&mut LiveWonStagingHost)
}

/// The lobby's Game Type of `mode`.
fn game_type(mode: ws::GameMode) -> lanview::StagingGameType {
    match mode {
        ws::GameMode::RandomMap => lanview::StagingGameType::RandomMap,
        ws::GameMode::SavedGame => lanview::StagingGameType::SavedGame,
        ws::GameMode::Scenario => lanview::StagingGameType::Scenario,
    }
}

pub(in super::super) fn dispatch_won_staging_action(action: ws::Action) {
    use ws::Action as A;
    let option = |o: GameOption, v: usize| lanview::set_option(o, v as u32);
    match action {
        A::AnswerJoin { key, accept } => lanview::answer_join_request(key, accept),
        A::Browse(page) => lanview::show_staging_browser(Some(page)),
        A::SetSlotKind { slot, kind } => {
            let state = match kind {
                SlotKind::Open => SlotState::Open,
                SlotKind::Closed => SlotState::Closed,
                SlotKind::Computer => SlotState::Computer,
                SlotKind::Human { .. } => return,
            };
            lanview::set_slot_option(slot as u8, SlotOption::State, state.raw());
        }
        A::SetSlotTeam { slot, team } => {
            let team = match team {
                TeamChoice::Numbered(n) => n,
                TeamChoice::None | TeamChoice::Random => 0,
            };
            lanview::set_slot_option(slot as u8, SlotOption::Team, team);
        }
        A::SetSlotColor { slot, color_idx } => lanview::set_slot_option(slot as u8, SlotOption::Color, color_idx),
        A::SetSlotCitizens { slot, citizens } => {
            lanview::set_slot_option(slot as u8, SlotOption::Citizens, citizens.clamp(1, 20))
        }
        A::SetObserving { slot, observing } => {
            if let Some(local) = lanview::my_slot().filter(|&i| usize::from(i) == slot) {
                lanview::set_slot_option(local, SlotOption::Observe, u8::from(observing));
            }
        }
        A::KickPlayer { player_id, ban } => lanview::kick(lanview::ClientId(player_id), ban),
        // the lobby's own Game Type change: a saved game through its file dialog (the room reverts on a cancel)
        A::SetGameMode(mode) => lanview::choose_game_type(game_type(mode)),
        A::SetMapType(v) => option(GameOption::MapType, v),
        A::SetMapSize(v) => option(GameOption::MapSize, v),
        A::SetEpochRange { start, end } => {
            option(GameOption::StartEpoch, start);
            option(GameOption::EndEpoch, end);
        }
        A::SetResources(v) => option(GameOption::Resources, v),
        A::SetGameSpeed(v) => option(GameOption::Speed, v),
        A::SetVariant(v) => option(GameOption::Variant, v),
        A::SetDifficulty(v) => option(GameOption::Difficulty, v),
        A::SetUnitLimit(v) => lanview::set_option(GameOption::UnitLimit, v),
        A::SetWonders(v) => option(GameOption::Wonders, v),
        A::SetFlag { name, value } => {
            let flag = match name {
                "reveal_map" => GameOption::RevealMap,
                "lock_teams" => GameOption::LockTeams,
                "lock_speed" => GameOption::LockSpeed,
                "custom_civs_allowed" => GameOption::CustomCivs,
                "victory_allowed" => GameOption::Victory,
                _ => return,
            };
            option(flag, value as usize);
        }
        A::SendWhisper { target, text } => lanview::send_game_whisper(&target, &text),
        A::ChatCommand { line, team } => {
            lanview::chat_command(if team { lanview::ChatField::Team } else { lanview::ChatField::Game }, &line)
        }
        A::ClearChat { team } => lanview::clear_game_chat(team),
        A::SendChat(text) => {
            lanview::send_chat(&text, false);
        }
        A::SendTeamChat(text) => {
            lanview::send_chat(&text, true);
        }
        A::SelectTab(tab) => lanview::set_staging_bottom_tab(match tab {
            ws::StagingTab::GameOptions => lanview::StagingBottomTab::GameOptions,
            ws::StagingTab::TeamChat => lanview::StagingBottomTab::TeamChat,
        }),
        A::SetReady(_) | A::LaunchGame => lanview::toggle_ready_or_start(),
        A::LeaveGame => lanview::leave(),
        A::SetObserverKind { .. } => {}
    }
}
