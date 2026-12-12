//! Browser details live on the game's model. Resolve each action against the same
//! list that supplied the displayed row, including for a shared LAN/direct address.
use super::{internet_route, modelobj, text, GameKey, GameOptions, ModelText, G, MC, MF};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Server {
    Lan(GameKey),
    Direct(GameKey),
    Internet(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Request {
    Ping,
    Query,
    Show,
    Hide,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Details {
    pub show: bool,
    pub querying: bool,
    pub pinging: bool,
    pub can_query: bool,
    pub options: Option<GameOptions>,
    pub players: Vec<String>,
}

fn can_query(game: isize) -> bool {
    modelobj::get(game, MF::GameInProgress) == 0 || !crate::lobbyconf::current().is_some_and(|c| c.no_ping_in_progress)
}

pub(super) fn details(game: isize, options: Option<GameOptions>) -> Details {
    let show = modelobj::get(game, MF::GameShowDetails) != 0;
    let have = show && modelobj::get(game, MF::GameHaveDetails) != 0;
    let ping = modelobj::get(game, MF::GamePing) as u16;
    let mut players = vec![];
    if have {
        if let Some(ee) = modelobj::shell_ee_ref(game) {
            // The EE details reply stores player names in GetFile(i).
            for i in 0..ee.call(G::GetNumFiles, 0, 0, 0, 0) {
                players.push(text(ee.call(G::GetFile, i, 0, 0, 0)));
            }
        }
    }
    Details {
        show,
        querying: crate::model::game_querying(ping),
        pinging: crate::model::game_pinging(ping),
        can_query: can_query(game),
        options: if have { options } else { None },
        players,
    }
}

pub(super) fn find(server: Server) -> Option<isize> {
    match server {
        Server::Lan(key) | Server::Direct(key) => {
            let lan = crate::gameprv::lan_logic()?;
            let owned = lan.owned()?;
            let list = if matches!(server, Server::Direct(_)) { owned.direct_games() } else { owned.lan_games() };
            modelobj::game_list_games(list)
                .into_iter()
                .find(|&g| modelobj::game_address(g).is_some_and(|a| a.six() == key.0))
        }
        Server::Internet(id) => {
            let id = u16::try_from(id).ok().filter(|id| *id != u16::MAX)?;
            let (_, games) = internet_route()?.current_games()?;
            let game = modelobj::call(games, MC::GameListGetId, id as isize, 0, 0);
            (game != 0).then_some(game)
        }
    }
}

/// The lobby's ping queue is shared across the browsers. A filter can hide games
/// with outstanding pings, so counting visible rows would underreport the work.
pub fn pending_pings() -> usize {
    use crate::lobbyprv::{logic_call, Logic};
    logic_call(Logic::Ping, crate::logics::EeWonLogicCall::PingNumToDo, 0, 0, 0).unwrap_or_default().max(0) as usize
}

/// Stop is separate from refresh so that completion between paint and click never
/// starts a new refresh or clears the discovered LAN games.
pub fn stop_refresh() {
    use crate::lobbyprv::{logic_call, Logic};
    if pending_pings() > 0 {
        logic_call(Logic::Ping, crate::logics::EeWonLogicCall::PingKill, 0, 0, 0);
    }
}

pub fn request(server: Server, name: &str, action: Request) {
    if let Some(game) = find(server) {
        apply(game, name, action);
    }
}

fn apply(game: isize, name: &str, action: Request) {
    use crate::lobbyprv::{logic_call, Logic};
    use crate::logics::EeWonLogicCall;
    if modelobj::text(game, ModelText::GameName).to_string() != name {
        return;
    }
    match action {
        Request::Hide => {
            modelobj::set(game, MF::GameShowDetails, 0);
            return;
        }
        // Both popup commands map to the same staging action (flow::game_action 3 and 4).
        Request::Show | Request::Query => modelobj::set(game, MF::GameShowDetails, 1),
        Request::Ping if modelobj::get(game, MF::GameType) == crate::staging::GAME_LAN as isize => return,
        Request::Ping => {}
    }
    if can_query(game) {
        modelobj::hold(game);
        let _ = logic_call(Logic::Ping, EeWonLogicCall::PingGame, game, (action != Request::Ping) as isize, 1);
        modelobj::release(game);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn expanded_rows_distinguish_outstanding_queries_replies_and_reused_games() {
        let game = modelobj::made_new_game_held(crate::staging::GAME_INTERNET as isize);
        modelobj::set_text(game, ModelText::GameName, ee_won_core::text::WonText::from("New"));
        modelobj::set(game, MF::GamePing, 0xfffc);
        apply(game, "Old", Request::Show);
        assert!(!details(game, None).show);
        apply(game, "New", Request::Show);
        let options = Some(GameOptions::default());
        let row = details(game, options);
        assert!(row.show && row.querying && row.pinging);
        assert_eq!(row.options, None);
        modelobj::set(game, MF::GamePing, 41);
        modelobj::set(game, MF::GameHaveDetails, 1);
        assert_eq!(details(game, options).options, options);
        apply(game, "New", Request::Hide);
        assert!(!details(game, options).show);
        apply(game, "New", Request::Query);
        assert!(details(game, options).show);
        modelobj::release(game);
    }
}
