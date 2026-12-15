//! The WON fixture passes commands and snapshot requests to the game's lobby pump.
//! Only that thread reads the lobby model. The harness drives the visible widgets with
//! `iclick` and `itype`. The test profile also supports `woninternet` for offline login
//! scenarios, `wonhold` for the connect dialog and `wongametype` for the file picker.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use super::host::{self, EeFixtureSink};
use ee_won_lobby::lanview;

struct Pending {
    snapshot: String, // the last snapshot the lobby thread wrote
    command: String,  // a pending "<op> <a> <b>" for the lobby thread (empty: none)
    seq: u64,
}

static STATE: Mutex<Pending> = Mutex::new(Pending { snapshot: String::new(), command: String::new(), seq: 0 });
static REQUESTED: AtomicBool = AtomicBool::new(false);

/// The fixture's view of a GUI text: at most 60 characters, a space, a control character, a non-ASCII one or '|'
/// as '_', "-" when empty.
pub fn lobby_gui_text(chars: impl Iterator<Item = u16>) -> String {
    let text: String = chars
        .take(60)
        .map(|c| if !(0x21..0x7f).contains(&c) || c == b'|' as u16 { '_' } else { c as u8 as char })
        .collect();
    if text.is_empty() {
        "-".into()
    } else {
        text
    }
}

/// `sscanf("%31s %ld %ld")`: the operation and up to two numbers (0 where one is missing or not a number).
pub fn lobby_command(command: &str) -> (String, i64, i64) {
    let mut words = command.split_ascii_whitespace();
    let op: String = words.next().unwrap_or("").chars().take(31).collect();
    let number = |w: Option<&str>| -> Option<i64> {
        let w = w?;
        let digits = w.strip_prefix(['-', '+']).unwrap_or(w);
        let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
        let value: i64 = digits[..end].parse().ok()?;
        Some(if w.starts_with('-') { -value } else { value })
    };
    let a = number(words.next());
    let b = if a.is_some() { number(words.next()) } else { None };
    (op, a.unwrap_or(0), b.unwrap_or(0))
}

#[cfg(feature = "test_profile")]
fn run_command(op: &str, a: i64) -> (&'static str, Option<i64>) {
    match op {
        "woninternet" => match a {
            0 => {
                lanview::internet_show_login_page(0);
                ("lobby-clicked", None)
            }
            1 => {
                if lanview::internet_simulate_init_complete() {
                    ("lobby-clicked", None)
                } else {
                    ("lobby-rejected", None)
                }
            }
            2 => {
                lanview::internet_show_login_page(1);
                ("lobby-clicked", None)
            }
            3 | 4 | 6 => ("lobby-clicked", Some(a)),
            5 => {
                lanview::internet_show_internet_screen();
                ("lobby-clicked", None)
            }
            7 => {
                lanview::end_dialog(false);
                ("lobby-clicked", None)
            }
            8 => {
                lanview::internet_show_login_screen();
                ("lobby-clicked", None)
            }
            _ => ("lobby-rejected", None),
        },
        // the launch's connect dialog held as listed (1) or let go on (0) (eeglue hold_connect_status)
        "wonhold" if a == 0 || a == 1 => {
            ee_won_lobby::eeglue::hold_connect_status(a == 1);
            ("lobby-held", None)
        }
        // the game room's Game Type (the lobby's ChangeGameType: a saved game opens its file dialog, a modal run
        // after this pass)
        "wongametype" if (0..=2).contains(&a) => ("lobby-selected", Some(DEFERRED_GAME_TYPE + a)),
        _ => ("lobby-rejected", None),
    }
}

/// A deferred `wongametype <n>`: this plus n.
#[cfg(feature = "test_profile")]
const DEFERRED_GAME_TYPE: i64 = 100;

fn won_dialog_kind_name(kind: Option<lanview::LobbyDialogKind>) -> &'static str {
    use lanview::LobbyDialogKind as K;
    match kind {
        None => "none",
        Some(K::MessageBox) => "message_box",
        Some(K::StartupError) => "startup_error",
        Some(K::YesNo) => "yes_no",
        Some(K::StatusWait { .. }) => "status_wait",
        Some(K::TermsOfUse) => "tou",
        Some(K::Credits) => "credits",
        Some(K::AddFriend) => "add_friend",
        Some(K::Password) => "password",
        Some(K::LanName) => "lan_name",
        Some(K::LanPort) => "lan_port",
        Some(K::ChooseAdapter) => "choose_adapter",
        Some(K::ConnectWait) => "connect_wait",
        Some(K::LobbyFile) => "lobby_file",
        Some(K::CreateGame { .. }) => "create_game",
        Some(K::DirectConnect) => "direct_connect",
    }
}

fn won_subview_name(
    on_internet: bool,
    on_lan: bool,
    on_create_account: bool,
    init_failed: bool,
    on_login: bool,
) -> &'static str {
    if on_internet {
        "internet_lobby"
    } else if on_lan {
        "lan"
    } else if on_create_account {
        "create_account"
    } else if init_failed {
        "init_failed"
    } else if on_login {
        "login"
    } else {
        "none"
    }
}

/// Run on the UI thread before the next lobby pass. Consume the request before
/// invoking any dialog action so nested pumps can service subsequent polls.
pub fn pump() {
    if !REQUESTED.swap(false, Ordering::AcqRel) {
        return;
    }
    let (command, seq) = {
        let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
        (std::mem::take(&mut s.command), s.seq)
    };
    #[cfg(feature = "test_profile")]
    let mut deferred_modal = None;
    if !command.is_empty() {
        let (op, a, b) = lobby_command(&command);
        #[cfg(feature = "test_profile")]
        let verdict = {
            let (verdict, deferred) = run_command(&op, a);
            deferred_modal = deferred;
            verdict
        };
        #[cfg(not(feature = "test_profile"))]
        let verdict = "lobby-rejected";
        host::stderr(&format!("TEST UI {verdict} {op} control {a} value {b} on form 0 (seq {seq}, top form 0)\n"));
    }
    let text = model_snapshot();
    STATE.lock().unwrap_or_else(|e| e.into_inner()).snapshot = text;
    #[cfg(feature = "test_profile")]
    match deferred_modal {
        Some(3) => lanview::internet_show_tou(),
        Some(4) => lanview::internet_show_credits(),
        Some(6) => lanview::internet_show_add_friend(),
        Some(n) if (DEFERRED_GAME_TYPE..=DEFERRED_GAME_TYPE + 2).contains(&n) => {
            use lanview::StagingGameType as T;
            let choice = [T::RandomMap, T::SavedGame, T::Scenario][(n - DEFERRED_GAME_TYPE) as usize];
            lanview::choose_game_type(choice)
        }
        _ => {}
    }
}

fn append_dialog_text(text: &mut String, dialog: &ee_won_lobby::lanview::LobbyDialog) {
    for message in [&dialog.title, &dialog.details].into_iter().filter(|s| !s.is_empty()) {
        text.push_str(&format!("wontext {}\n", lobby_gui_text(message.encode_utf16())));
    }
}

/// Staging fields retain the original fixture definitions. The lobby model decides which players count towards allready.
fn model_snapshot() -> String {
    use ee_won_lobby::lobbyprv::ee_won_lobbyprv_staging_slot as slot;
    use ee_won_lobby::modelobj::{shell_call, shell_get, EeWonModelCall as Action, EeWonModelField as Field};
    let game = slot(0) as isize;
    let client = slot(1) as isize;
    let clients = if game != 0 { shell_get(game, Field::GameClients) } else { 0 };
    let call = |h, op| shell_call(h, op, 0, 0, 0);
    let mut text = format!(
        "lobby shown {} screen {} lan {} login {} modal {} game {} host {} clients {} ready {} allready {} name {}\n",
        u8::from(crate::won_glue::ee_app_won_lobby_state(1)),
        ee_won_lobby::gameprv::ee_won_lobby_game_screen_type(),
        u8::from(lanview::on_lan_screen()),
        u8::from(lanview::on_login_screen()),
        u8::from(lanview::model_dialog_active()),
        u8::from(game != 0),
        u8::from(game != 0 && shell_get(game, Field::GameIsHost) != 0),
        if clients != 0 { call(clients, Action::ListCount) } else { 0 },
        u8::from(client != 0 && call(client, Action::ClientIsReady) != 0),
        u8::from(clients != 0 && call(game, Action::GameAllReady) != 0),
        lobby_gui_text(lanview::game_name().encode_utf16()),
    );
    // The offline command smoke can verify delivery without exposing any message body.
    if game != 0 {
        let lines = lanview::chat();
        let mut incoming = 0;
        let mut outgoing = 0;
        let mut notices = 0;
        let mut emotes = 0;
        for line in &lines {
            match &line.whisper {
                Some(lanview::GameWhisper::Incoming(_)) => incoming += 1,
                Some(lanview::GameWhisper::Outgoing(_)) => outgoing += 1,
                None if line.system => notices += 1,
                None if line.emote => emotes += 1,
                None => {}
            }
        }
        text.push_str(&format!(
            "wonchat total {} incoming {incoming} outgoing {outgoing} notices {notices} emotes {emotes}\n",
            lines.len()
        ));
    }
    let subview = won_subview_name(
        lanview::on_internet_screen(),
        lanview::on_lan_screen(),
        lanview::internet_on_create_account(),
        lanview::internet_init_failed(),
        lanview::on_login_screen(),
    );
    let dialog = won_dialog_kind_name(lanview::active_dialog_kind());
    text.push_str(&format!("wonstate subview {subview} dialog {dialog}\n"));
    // the Direct Connect list's games (the same in both runs): "wondirect <n> <name>|..."
    let direct: Vec<String> = lanview::direct_games().iter().map(|g| lobby_gui_text(g.name.encode_utf16())).collect();
    text.push_str(&format!(
        "wondirect {} {}\n",
        direct.len(),
        if direct.is_empty() { "-".to_owned() } else { direct.join("|") }
    ));
    if let Some(dialog) = lanview::active_dialog() {
        append_dialog_text(&mut text, &dialog);
    }
    text
}

/// LobbyPost: the command `s` with sequence number i0 for the lobby thread -> 1, 0 the lobby is not open.
pub(super) fn post(command: &str, seq: u64) -> i64 {
    if !crate::won_glue::ee_app_won_lobby_state(0) {
        return 0;
    }
    {
        let mut s = STATE.lock().unwrap_or_else(|e| e.into_inner());
        s.command = command.to_string();
        s.seq = seq;
    }
    REQUESTED.store(true, Ordering::Release);
    1
}

/// LobbySnapshot: the last snapshot the lobby's own thread took into the sink, and a new one asked for -> 1,
/// 0 the lobby is not open.
pub(super) fn snapshot(sink: &mut EeFixtureSink) -> i64 {
    if !crate::won_glue::ee_app_won_lobby_state(0) {
        return 0;
    }
    let text = STATE.lock().unwrap_or_else(|e| e.into_inner()).snapshot.clone();
    sink.texts.push(text.into_bytes());
    REQUESTED.store(true, Ordering::Release);
    1
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn model_prompts_emit_the_title_and_message_without_a_toolkit_window() {
        use ee_won_lobby::lanview::{LobbyDialog, LobbyDialogKind};
        let mut text = String::new();
        let mut prompt = LobbyDialog {
            kind: LobbyDialogKind::StartupError,
            title: "Lobby Error".into(),
            details: "Bad | resource\nname".into(),
        };
        append_dialog_text(&mut text, &prompt);
        assert_eq!(text, "wontext Lobby_Error\nwontext Bad___resource_name\n");
        text.clear();
        prompt.title.clear();
        prompt.details.clear();
        append_dialog_text(&mut text, &prompt);
        assert!(text.is_empty());
    }

    #[test]
    fn gui_texts_are_ascii_without_spaces_or_bars_and_at_most_sixty() {
        let text = |s: &str| lobby_gui_text(s.encode_utf16());
        assert_eq!(text(""), "-");
        assert_eq!(text("Join Game"), "Join_Game");
        assert_eq!(text("a|b\u{e9}"), "a_b_");
        assert_eq!(text(&"x".repeat(70)).len(), 60);
    }

    #[test]
    fn commands_parse_as_sscanf_does() {
        assert_eq!(lobby_command("woninternet 1 0"), ("woninternet".into(), 1, 0));
        assert_eq!(lobby_command("wongametype -5 7x"), ("wongametype".into(), -5, 7));
        assert_eq!(lobby_command("wonhold"), ("wonhold".into(), 0, 0));
        assert_eq!(lobby_command("wongametype x 3"), ("wongametype".into(), 0, 0));
        assert_eq!(lobby_command(&format!("{} 1 2", "o".repeat(40))).0.len(), 31);
    }

    #[test]
    fn empty_lobby_still_reports_the_model_without_window_controls() {
        assert_eq!(
            model_snapshot(),
            concat!(
                "lobby shown 0 screen 0 lan 0 login 0 modal 0 game 0 host 0 clients 0 ready 0 allready 0 name -\n",
                "wonstate subview none dialog none\n",
                "wondirect 0 -\n"
            )
        );
    }

    #[cfg(feature = "test_profile")]
    #[test]
    fn fixture_commands_validate_dialog_requests_before_the_next_pump() {
        assert_eq!(run_command("wongametype", 1), ("lobby-selected", Some(DEFERRED_GAME_TYPE + 1)));
        assert_eq!(run_command("woninternet", 3), ("lobby-clicked", Some(3)));
        for (op, a) in [("wonhold", 2), ("wongametype", 3), ("woninternet", 9), ("unknown", 1)] {
            assert_eq!(run_command(op, a), ("lobby-rejected", None));
        }
    }

    #[test]
    fn won_state_names_cover_subviews_and_dialogs() {
        use lanview::LobbyDialogKind as K;
        assert_eq!(won_subview_name(true, false, false, false, false), "internet_lobby");
        assert_eq!(won_subview_name(false, true, false, false, false), "lan");
        assert_eq!(won_subview_name(false, false, true, false, true), "create_account");
        assert_eq!(won_subview_name(false, false, false, true, true), "init_failed");
        assert_eq!(won_subview_name(false, false, false, false, true), "login");
        assert_eq!(won_subview_name(false, false, false, false, false), "none");
        assert_eq!(won_dialog_kind_name(None), "none");
        assert_eq!(won_dialog_kind_name(Some(K::TermsOfUse)), "tou");
        assert_eq!(won_dialog_kind_name(Some(K::StartupError)), "startup_error");
        assert_eq!(won_dialog_kind_name(Some(K::Credits)), "credits");
        assert_eq!(won_dialog_kind_name(Some(K::AddFriend)), "add_friend");
        assert_eq!(won_dialog_kind_name(Some(K::Password)), "password");
        assert_eq!(won_dialog_kind_name(Some(K::ChooseAdapter)), "choose_adapter");
        assert_eq!(won_dialog_kind_name(Some(K::ConnectWait)), "connect_wait");
        assert_eq!(won_dialog_kind_name(Some(K::LobbyFile)), "lobby_file");
    }
}
