//! The lobby's chat command parser as a Rust object (round 17): `ChatCommandParser`'s command tables (the names by
//! `WStringLessNoCase`, each id's display name), its settings (the prefix, the name-match threshold, colon emotes,
//! the room flags, the reply target) and what a parse leaves (the error, the command, the target's name, the text,
//! the duration, the invitation), with `HandleInput` / `ParseCommand` applying chat.rs's parse to them. Since R6
//! WONLobby round 17 the whole class: the room's client list and the target client (model shells, one reference
//! each, released target first as the members were), the clients' names read from the model, `InitCommands` over the
//! resource strings, `AddCommands`' list read, `FindClient` and `GetHelp`; the C++ class is inline forwards
//! (WONLobbyParser.h). The behaviour is `golden_chat.txt` (its `state` lines recorded over the C++ class before the
//! first move) and `won_chatparser_test` (ChatCommandParser.cpp's statements as they were, on model shells).

use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::c_void;

use ee_won_net::chat;
use ee_won_net::chat::{CrtChat, Input, BROADCAST, EMOTE};
use ee_won_net::strcase;

/// A number of the parser.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonChatParserNumber {
    Error = 0,
    Command = 1,
    Prefix = 2,
    RoomFlags = 3,
    Duration = 4,
    Invitation = 5,
    MatchThreshold = 6,
    AllowColonEmote = 7,
}

/// A text of the parser.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonChatParserText {
    /// `mInput`: the reply target's name
    Input = 0,
    #[cfg(test)]
    TargetName = 1,
    Text = 2,
}

fn string(units: &[u32]) -> String {
    units.iter().copied().filter_map(char::from_u32).collect()
}

fn notice(resource: crate::resource::EeWonLobbyRes, value: &str) -> String {
    crate::lobbystrings::chat_line(&string(&crate::resource::text(resource as usize)), [""; 3], [value, ""])
}

fn wide(u: &[u32]) -> Vec<i64> {
    u.iter().map(|&x| i64::from(x)).collect()
}

/// `ChatCommandParser`'s state (see the module).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EeWonChatParser {
    /// `mCommands`: name -> id, in `WStringCompareNoCase` order (a name present keeps its first spelling)
    commands: Vec<(Vec<u32>, i32)>,
    /// `mCommandStrings`: id -> the first name added for it
    strings: BTreeMap<i32, Vec<u32>>,
    threshold: i32,
    allow_colon: bool,
    error: i32,
    command: i32,
    target_name: Vec<u32>,
    text: Vec<u32>,
    invitation: bool,
    duration: u32,
    prefix: i32,
    room_flags: u32,
    input: Vec<u32>,
    /// `mClients`: the room's client list (a `LobbyClientList` shell, one reference; 0 none)
    clients: Cell<isize>,
    /// `mTarget`: the target client (a `LobbyClient` shell, one reference; 0 none)
    target: Cell<isize>,
    /// the last text a call returned (`GetHelp`)
    out: Vec<u32>,
}

impl Default for EeWonChatParser {
    fn default() -> Self {
        Self::new()
    }
}

impl EeWonChatParser {
    /// The constructor: '/' prefix, a threshold of 2, no colon emotes, no room flags. The original left the error,
    /// the command and the invitation unset: 0, 0 and false here.
    pub fn new() -> EeWonChatParser {
        EeWonChatParser {
            commands: Vec::new(),
            strings: BTreeMap::new(),
            threshold: 2,
            allow_colon: false,
            error: 0,
            command: 0,
            target_name: Vec::new(),
            text: Vec::new(),
            invitation: false,
            duration: 0,
            prefix: i32::from(b'/'),
            room_flags: 0,
            input: Vec::new(),
            clients: Cell::new(0),
            target: Cell::new(0),
            out: Vec::new(),
        }
    }

    fn search(&self, name: &[u32]) -> Result<usize, usize> {
        let key = wide(name);
        self.commands.binary_search_by(|(k, _)| strcase::wide_compare_no_case(&wide(k), &key).cmp(&0))
    }

    /// `AddCommand`: `mCommands[name] = id` (an empty name ignored); the first name added for an id is its string.
    pub fn add_command(&mut self, name: &[u32], id: i32) {
        if name.is_empty() {
            return;
        }
        match self.search(name) {
            Ok(i) => self.commands[i].1 = id,
            Err(i) => self.commands.insert(i, (name.to_vec(), id)),
        }
        self.strings.entry(id).or_insert_with(|| name.to_vec());
    }

    /// `GetCommandString`: the id's string, else the first name (in the table's order) with that id, else empty.
    #[cfg(test)]
    pub fn command_string(&self, id: i32) -> &[u32] {
        if let Some(s) = self.strings.get(&id) {
            return s;
        }
        self.commands.iter().find(|(_, c)| *c == id).map_or(&[], |(k, _)| k)
    }

    /// The command id of a command word (`mCommands.find`), if any.
    pub fn lookup(&self, word: &[u32]) -> Option<i32> {
        self.search(word).ok().map(|i| self.commands[i].1)
    }

    pub fn number(&self, n: EeWonChatParserNumber) -> i64 {
        use EeWonChatParserNumber as N;
        match n {
            N::Error => i64::from(self.error),
            N::Command => i64::from(self.command),
            N::Prefix => i64::from(self.prefix),
            N::RoomFlags => i64::from(self.room_flags),
            N::Duration => i64::from(self.duration),
            N::Invitation => i64::from(self.invitation),
            N::MatchThreshold => i64::from(self.threshold),
            N::AllowColonEmote => i64::from(self.allow_colon),
        }
    }
    #[cfg(test)]
    pub fn set_number(&mut self, n: EeWonChatParserNumber, v: i64) {
        use EeWonChatParserNumber as N;
        match n {
            N::Error => self.error = v as i32,
            N::Command => self.command = v as i32,
            N::Prefix => self.prefix = v as i32,
            N::RoomFlags => self.room_flags = v as u32,
            N::Duration => self.duration = v as u32,
            N::Invitation => self.invitation = v != 0,
            N::MatchThreshold => self.threshold = v as i32,
            N::AllowColonEmote => self.allow_colon = v != 0,
        }
    }
    pub fn text(&self, t: EeWonChatParserText) -> &[u32] {
        match t {
            EeWonChatParserText::Input => &self.input,
            #[cfg(test)]
            EeWonChatParserText::TargetName => &self.target_name,
            EeWonChatParserText::Text => &self.text,
        }
    }
    pub fn set_text(&mut self, t: EeWonChatParserText, v: Vec<u32>) {
        match t {
            EeWonChatParserText::Input => self.input = v,
            #[cfg(test)]
            EeWonChatParserText::TargetName => self.target_name = v,
            EeWonChatParserText::Text => self.text = v,
        }
    }

    /// `ParseCommand`: the command word, its id, chat.rs's parse applied; the target (`Some(None)`: cleared,
    /// `Some(Some(i))`: the i-th client) when the parse set it.
    fn parse_command(&mut self, text: &[u32], clients: &[Vec<u32>]) -> (bool, Option<Option<usize>>) {
        let mut pos = 1;
        let word = chat::get_token(text, &mut pos, true, false, &CrtChat);
        let id = self.lookup(&word);
        let o = chat::parse_command(text, pos, id, &self.input, clients, self.threshold, &CrtChat);
        self.command = o.command;
        if o.error != 0 {
            self.error = o.error;
        }
        if let Some(n) = o.target_name {
            self.target_name = n;
        }
        if let Some(t) = o.text {
            self.text = t;
        }
        if let Some(d) = o.duration {
            self.duration = d;
        }
        if let Some(i) = o.invitation {
            self.invitation = i;
        }
        (o.ok, o.target)
    }

    /// `HandleInput`: the error, target and target name reset, then a command, an emote or a broadcast; the result
    /// and the target to set (always set: cleared first, then whatever the parse chose).
    pub fn handle_input(&mut self, text: &[u32], clients: &[Vec<u32>], has_clients: bool) -> (bool, Option<usize>) {
        self.error = 0;
        self.target_name.clear();
        match chat::handle_input(text, self.prefix, self.allow_colon, has_clients, &CrtChat) {
            Input::NoClients => {
                self.error = 6;
                (false, None)
            }
            Input::Command => {
                let (ok, target) = self.parse_command(text, clients);
                (ok, target.flatten())
            }
            Input::Emote { text, ok } => {
                self.command = EMOTE;
                self.text = text;
                if !ok {
                    self.error = 5;
                }
                (ok, None)
            }
            Input::Broadcast { ok } => {
                self.command = BROADCAST;
                if ok {
                    self.text = text.to_vec();
                } else {
                    self.error = 5;
                }
                (ok, None)
            }
        }
    }
}

// ---- Safe handle table for Rust-made `ChatCommandParser` shells

static PARSERS: std::sync::Mutex<Vec<Option<std::sync::Arc<std::sync::Mutex<EeWonChatParser>>>>> =
    std::sync::Mutex::new(Vec::new());

fn parser_alloc(p: EeWonChatParser) -> usize {
    let mut g = PARSERS.lock().unwrap_or_else(|e| e.into_inner());
    let arc = std::sync::Arc::new(std::sync::Mutex::new(p));
    if let Some(pos) = g.iter().position(|slot| slot.is_none()) {
        g[pos] = Some(arc);
        pos + 1
    } else {
        g.push(Some(arc));
        g.len()
    }
}

fn parser_get(handle: usize) -> std::sync::Arc<std::sync::Mutex<EeWonChatParser>> {
    let g = PARSERS.lock().unwrap_or_else(|e| e.into_inner());
    g.get(handle.wrapping_sub(1)).and_then(|s| s.as_ref()).expect("live ChatCommandParser handle").clone()
}

fn free_made_chatparser(data: *mut c_void) {
    let handle = data as usize;
    let removed = {
        let mut g = PARSERS.lock().unwrap_or_else(|e| e.into_inner());
        handle.checked_sub(1).and_then(|i| g.get_mut(i)).and_then(Option::take)
    };
    if let Some(arc) = removed {
        arc.lock().unwrap_or_else(|e| e.into_inner()).release_members();
    }
}

/// A new Rust-made `ChatCommandParser` (`EeWonRcKind::Boxed`, 0 references).
pub(crate) fn made_new() -> *mut c_void {
    ee_won_net::rckind::boxed_new(|_| parser_alloc(EeWonChatParser::new()) as *mut c_void, free_made_chatparser)
}

fn shell_handle(shell: isize) -> usize {
    // SAFETY: `shell` is a live Rust-made `ChatCommandParser` (`RcBoxed`)
    unsafe { ee_won_net::rckind::boxed_data(shell as *const c_void) as usize }
}

/// Runs `f` with a shared reference to the `EeWonChatParser` of a Rust-made `ChatCommandParser` shell.
pub(crate) fn with_parser<R>(shell: isize, f: impl FnOnce(&EeWonChatParser) -> R) -> R {
    let arc = parser_get(shell_handle(shell));
    let guard = arc.lock().unwrap_or_else(|e| e.into_inner());
    f(&guard)
}

/// Runs `f` with a mutable reference to the `EeWonChatParser` of a Rust-made `ChatCommandParser` shell.
pub(crate) fn with_parser_mut<R>(shell: isize, f: impl FnOnce(&mut EeWonChatParser) -> R) -> R {
    let arc = parser_get(shell_handle(shell));
    let mut guard = arc.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

// ---- the client list, the target, the commands' names and the help (R6 WONLobby round 17: ChatCommandParser.cpp's
// statements)

use crate::modelobj;
use crate::modelobj::{EeWonModelCall as MC, ModelText};

impl EeWonChatParser {
    /// The room's clients and their names, in the list's order (`ChatClients`: `ClientAt(i)->GetName()`).
    fn clients(&self) -> (Vec<isize>, Vec<Vec<u32>>) {
        let list = self.clients.get();
        if list == 0 {
            return (Vec::new(), Vec::new());
        }
        let n = modelobj::call(list, MC::ListCount, 0, 0, 0).max(0) as usize;
        let mut shells = Vec::with_capacity(n);
        let mut names = Vec::with_capacity(n);
        for i in 0..n {
            let c = modelobj::call(list, MC::ListAt, i as isize, 0, 0);
            shells.push(c);
            names.push(modelobj::text(c, ModelText::ClientName).units().to_vec());
        }
        (shells, names)
    }

    /// The held client list (`which` 0) or target client, no reference added.
    pub fn object(&self, which: i32) -> isize {
        if which == 0 {
            self.clients.get()
        } else {
            self.target.get()
        }
    }

    /// `FindClient`: by full name, else a unique prefix; the client (0 none) and the match kind.
    #[cfg(test)]
    pub fn find_client(&self, name: &[u32]) -> (isize, i32) {
        let (shells, names) = self.clients();
        let (matched, found) = chat::find_client(name, &names, &CrtChat);
        (found.map_or(0, |i| shells[i]), matched)
    }

    /// `HandleInput` over the held list: the target cleared, the parse, the target the parse chose held.
    pub fn handle_input_list(&mut self, text: &[u32]) -> bool {
        modelobj::assign(&self.target, 0);
        let (shells, names) = self.clients();
        let has = self.clients.get() != 0;
        let (ok, at) = self.handle_input(text, &names, has);
        if let Some(i) = at {
            modelobj::assign(&self.target, shells[i]);
        }
        ok
    }

    /// `AddCommands`: the names (read as `StringParser::ReadValue(std::list<std::wstring>&)` from the text to its
    /// first NUL), each added; no names, the command's built-in short name.
    pub fn add_commands(&mut self, names: &[u32], id: i32) {
        if names.is_empty() {
            let short: Vec<u32> = chat::command_name(id).to_bytes().iter().map(|&b| u32::from(b)).collect();
            self.add_command(&short, id);
            return;
        }
        struct SliceText<'a>(&'a [u32]);
        impl ee_won_net::parser::Text for SliceText<'_> {
            fn char_at(&self, index: i32) -> u8 {
                let u = self.wchar_at(index);
                if u < 256 {
                    u as u8
                } else {
                    0xff
                }
            }
            fn wchar_at(&self, index: i32) -> u32 {
                usize::try_from(index).ok().and_then(|i| self.0.get(i).copied()).unwrap_or(0)
            }
        }
        let mut text: Vec<u32> = names.iter().copied().take_while(|&u| u != 0).collect();
        text.push(0);
        let slice = SliceText(&text);
        let mut parser = ee_won_net::parser::Parser::new(&slice, &ee_won_net::parser::CLocale, 0);
        let mut tokens: Vec<Vec<u32>> = Vec::new();
        loop {
            tokens.push(parser.read_wstring(false));
            if !parser.check_next_char(i32::from(b',')) {
                break;
            }
        }
        for t in &tokens {
            self.add_command(t, id);
        }
    }

    /// `InitCommands`: every command's localized names (its resource string; none for the two shutdown commands).
    pub fn init_commands(&mut self) {
        for &(row, command) in INIT_COMMANDS.iter() {
            let names = if row >= 0 { crate::resource::text(row as usize) } else { Vec::new() };
            self.add_commands(&names, command);
        }
    }

    /// `GetHelp(client_id)`: the header, then each help line the client is shown, each with a line break.
    pub fn help(&mut self, client_id: u16) -> &[u32] {
        let (mut admin, mut moderator, mut room_captain, mut game_captain) = (false, false, false, false);
        let list = self.clients.get();
        if list != 0 {
            let c = modelobj::call(list, MC::ListFind, client_id as isize, 0, 0);
            if c != 0 {
                moderator = modelobj::call(c, MC::ClientModerator, 0, 0, 0) != 0;
                let room = ((self.room_flags >> 1) & 1) as isize;
                room_captain = modelobj::call(c, MC::ClientIsCaptain, room, 0, 0) != 0;
                game_captain = modelobj::call(c, MC::ClientIsCaptain, 1, 0, 0) != 0;
                admin = modelobj::call(c, MC::ClientAdmin, 0, 0, 0) != 0;
            }
        }
        let line_break: Vec<u32> = "<n>".bytes().map(u32::from).collect();
        let mut out = crate::resource::text(R::ChatCommandLogic_HelpHeader_String as usize);
        out.extend_from_slice(&line_break);
        for c in chat::help_commands(self.room_flags, moderator, room_captain, game_captain, admin) {
            out.extend(crate::resource::text(ee_won_chat_help_row(c) as usize));
            out.extend_from_slice(&line_break);
        }
        self.out = out;
        &self.out
    }

    /// Set up the parser for a single input and authorize the command against
    /// the same local role and room state as GetHelp. Only secondary commands
    /// pass here. The typed controls own broadcasts, whispers and replies.
    pub(crate) fn prepare_command(
        &mut self,
        line: &str,
        scope: crate::lanview::ChatField,
        list: isize,
        me: isize,
    ) -> Option<Vec<String>> {
        self.room_flags = scope.room_flags();
        self.duration = 0;
        self.text.clear();
        modelobj::assign(&self.clients, list);
        let units: Vec<u32> = line.chars().map(u32::from).collect();
        let invalid = || Some(vec![notice(R::RoutingLogic_InvalidCommand_String, "")]);
        if !self.handle_input_list(&units) {
            let message = match self.error {
                2 => R::RoutingLogic_RequireName_String,
                3 => R::RoutingLogic_ClientNotFound_String,
                4 => R::RoutingLogic_ClientAmbiguous_String,
                7 => R::RoutingLogic_BadTimeSpec_String,
                _ => R::RoutingLogic_InvalidCommand_String,
            };
            return Some(vec![notice(message, &string(&self.target_name))]);
        }
        let allowed = chat::help_commands(
            self.room_flags,
            modelobj::call(me, MC::ClientModerator, 0, 0, 0) != 0,
            modelobj::call(me, MC::ClientIsCaptain, ((self.room_flags >> 1) & 1) as isize, 0, 0) != 0,
            modelobj::call(me, MC::ClientIsCaptain, 1, 0, 0) != 0,
            modelobj::call(me, MC::ClientAdmin, 0, 0, 0) != 0,
        );
        if !allowed.contains(&self.command) || matches!(self.command, chat::WHISPER | chat::REPLY | chat::CLEAR) {
            return invalid();
        }
        match self.command {
            chat::HELP => {
                let id = modelobj::get(me, crate::modelobj::EeWonModelField::ClientId) as u16;
                Some(
                    string(self.help(id))
                        .split("<n>")
                        .filter(|line| !line.is_empty())
                        .map(|line| crate::lobbystrings::chat_line(line, [""; 3], [""; 2]))
                        .collect(),
                )
            }
            chat::SHOW_TEAM => Some(vec![self.list_notice(R::ChatCtrl_TeamMembers_String, |client| {
                modelobj::call(me, MC::ClientIsTeammate, client, 0, 0) != 0
            })]),
            chat::IGNORE if self.target.get() == 0 => Some(vec![self
                .list_notice(R::ChatCtrl_IgnoreList_String, |client| {
                    modelobj::get(client, crate::modelobj::EeWonModelField::ClientIgnored) != 0
                })]),
            _ if self.target.get() == me => invalid(),
            _ => None,
        }
    }

    fn list_notice(&self, template: R, include: impl Fn(isize) -> bool) -> String {
        let (clients, names) = self.clients();
        let entries = clients
            .into_iter()
            .zip(names)
            .filter(|(client, _)| include(*client))
            .map(|(_, name)| string(&name))
            .collect::<Vec<_>>();
        notice(template, &entries.join(", "))
    }

    pub(crate) fn finish_command(&mut self) {
        self.release_members();
        self.room_flags = 0;
        self.command = chat::NONE;
    }

    /// The destructor's member releases: the target, then the client list (reverse member order).
    fn release_members(&self) {
        modelobj::assign(&self.target, 0);
        modelobj::assign(&self.clients, 0);
    }
}

// ---- InitCommands' and GetHelp's tables (R6 WONLobby round 15: ChatCommandParser.cpp's 24 AddCommands calls and its
// help switch)

use crate::resource::EeWonLobbyRes as R;

/// InitCommands' calls in the original's order: (the resource row of the command's names, the command); a row of
/// -1 is the empty list (the command's built-in short name).
const INIT_COMMANDS: [(i32, i32); 24] = [
    (R::ChatCommandLogic_Whisper_String as i32, chat::WHISPER),
    (R::ChatCommandLogic_Block_String as i32, chat::BLOCK),
    (R::ChatCommandLogic_Emote_String as i32, chat::EMOTE),
    (R::ChatCommandLogic_Ignore_String as i32, chat::IGNORE),
    (R::ChatCommandLogic_Away_String as i32, chat::AWAY),
    (R::ChatCommandLogic_Invite_String as i32, chat::INVITE),
    (R::ChatCommandLogic_Uninvite_String as i32, chat::UNINVITE),
    (R::ChatCommandLogic_Reply_String as i32, chat::REPLY),
    (R::ChatCommandLogic_Clear_String as i32, chat::CLEAR),
    (R::ChatCommandLogic_Help_String as i32, chat::HELP),
    (R::ChatCommandLogic_ShowTeam_String as i32, chat::SHOW_TEAM),
    (R::ChatCommandLogic_Moderator_String as i32, chat::MODERATOR),
    (R::ChatCommandLogic_ServerMute_String as i32, chat::SERVER_MUTE),
    (R::ChatCommandLogic_ServerBan_String as i32, chat::SERVER_BAN),
    (R::ChatCommandLogic_Mute_String as i32, chat::MUTE),
    (R::ChatCommandLogic_Ban_String as i32, chat::BAN),
    (R::ChatCommandLogic_Unmute_String as i32, chat::UNMUTE),
    (R::ChatCommandLogic_ServerUnmute_String as i32, chat::SERVER_UNMUTE),
    (R::ChatCommandLogic_Unban_String as i32, chat::UNBAN),
    (R::ChatCommandLogic_ServerUnban_String as i32, chat::SERVER_UNBAN),
    (R::ChatCommandLogic_Alert_String as i32, chat::ALERT),
    (-1, chat::START_SHUTDOWN),
    (-1, chat::ABORT_SHUTDOWN),
    (R::ChatCommandLogic_Warn_String as i32, chat::WARN),
];

/// InitCommands' `i`th call: `Some((row, command))` or `None` past the end.
#[cfg(test)]
pub(crate) fn init_command(i: usize) -> Option<(i32, i32)> {
    INIT_COMMANDS.get(i).copied()
}

/// A command's help line's resource row (`ChatHelpString`: the warning's for any other command).
pub(crate) fn ee_won_chat_help_row(command: i32) -> i32 {
    (match command {
        chat::HELP => R::ChatCommandLogic_HelpHelp_String,
        chat::WHISPER => R::ChatCommandLogic_WhisperHelp_String,
        chat::REPLY => R::ChatCommandLogic_ReplyHelp_String,
        chat::EMOTE => R::ChatCommandLogic_EmoteHelp_String,
        chat::IGNORE => R::ChatCommandLogic_IgnoreHelp_String,
        chat::CLEAR => R::ChatCommandLogic_ClearHelp_String,
        chat::SHOW_TEAM => R::ChatCommandLogic_ShowTeamHelp_String,
        chat::BLOCK => R::ChatCommandLogic_BlockHelp_String,
        chat::AWAY => R::ChatCommandLogic_AwayHelp_String,
        chat::INVITE => R::ChatCommandLogic_InviteHelp_String,
        chat::UNINVITE => R::ChatCommandLogic_UninviteHelp_String,
        chat::MUTE => R::ChatCommandLogic_MuteHelp_String,
        chat::UNMUTE => R::ChatCommandLogic_UnmuteHelp_String,
        chat::BAN => R::ChatCommandLogic_BanHelp_String,
        chat::UNBAN => R::ChatCommandLogic_UnbanHelp_String,
        chat::MODERATOR => R::ChatCommandLogic_ModeratorHelp_String,
        chat::SERVER_MUTE => R::ChatCommandLogic_ServerMuteHelp_String,
        chat::SERVER_UNMUTE => R::ChatCommandLogic_ServerUnmuteHelp_String,
        chat::SERVER_BAN => R::ChatCommandLogic_ServerBanHelp_String,
        chat::SERVER_UNBAN => R::ChatCommandLogic_ServerUnbanHelp_String,
        chat::ALERT => R::ChatCommandLogic_AlertHelp_String,
        _ => R::ChatCommandLogic_WarnHelp_String,
    }) as i32
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(s: &str) -> Vec<u32> {
        s.encode_utf16().map(u32::from).collect()
    }

    /// The tables: a name present keeps its spelling and takes the new id; an id's string is its first name.
    #[test]
    fn tables() {
        let mut p = EeWonChatParser::new();
        p.add_command(&w("w"), 2);
        p.add_command(&w("whisper"), 2);
        p.add_command(&w("W"), 99);
        p.add_command(&w(""), 5);
        assert_eq!(p.lookup(&w("W")), Some(99));
        assert_eq!(p.lookup(&w("WHISPER")), Some(2));
        assert_eq!(p.command_string(2), &w("w")[..]);
        assert_eq!(p.command_string(99), &w("W")[..]);
        assert_eq!(p.command_string(5), &[] as &[u32]);
    }

    /// A broadcast keeps the line, an empty one only the error; no list, error 6; an emote with colons on.
    #[test]
    fn inputs() {
        let mut p = EeWonChatParser::new();
        p.set_text(EeWonChatParserText::Text, w("~"));
        assert_eq!(p.handle_input(&w("hi"), &[], true), (true, None));
        assert_eq!((p.number(EeWonChatParserNumber::Command), p.text(EeWonChatParserText::Text)), (1, &w("hi")[..]));
        assert_eq!(p.handle_input(&w("  "), &[], true), (false, None));
        assert_eq!((p.number(EeWonChatParserNumber::Error), p.text(EeWonChatParserText::Text)), (5, &w("hi")[..]));
        assert_eq!(p.handle_input(&w("hi"), &[], false), (false, None));
        assert_eq!(p.number(EeWonChatParserNumber::Error), 6);
        p.set_number(EeWonChatParserNumber::AllowColonEmote, 1);
        assert_eq!(p.handle_input(&w(":wave"), &[], true), (true, None));
        assert_eq!((p.number(EeWonChatParserNumber::Command), p.text(EeWonChatParserText::Text)), (3, &w("wave")[..]));
    }

    /// `AddCommands` (round 17): the list read as StringParser reads it (quotes, trailing spaces cut, the text to its
    /// first NUL); no names, the built-in short name; with no list held no client is found, no target set, and the
    /// help (the resources unbound) is the line breaks alone.
    #[test]
    fn add_commands_and_no_list() {
        let mut p = EeWonChatParser::new();
        p.add_commands(&w("a, \"b c\" ,d\u{0}e"), 40);
        assert_eq!(p.lookup(&w("A")), Some(40));
        assert_eq!(p.lookup(&w("b c")), Some(40));
        assert_eq!(p.lookup(&w("d")), Some(40));
        assert_eq!(p.lookup(&w("e")), None);
        assert_eq!(p.command_string(40), &w("a")[..]);
        p.add_commands(&[], chat::EMOTE);
        assert_eq!(p.lookup(&w("em")), Some(chat::EMOTE));
        assert_eq!(p.find_client(&w("x")), (0, 0));
        assert!(!p.handle_input_list(&w("hi")));
        assert_eq!(p.number(EeWonChatParserNumber::Error), 6);
        assert_eq!(p.object(1), 0);
        let n = chat::help_commands(0, false, false, false, false).len();
        assert_eq!(p.help(1), &w(&"<n>".repeat(n + 1))[..]);
    }

    /// The tables as ChatCommandParser.cpp had them: every command but none and broadcast named once, in its order.
    #[test]
    fn init_and_help_tables() {
        assert_eq!(init_command(0), Some((R::ChatCommandLogic_Whisper_String as i32, chat::WHISPER)));
        assert_eq!(init_command(21), Some((-1, chat::START_SHUTDOWN)));
        assert_eq!(init_command(23), Some((R::ChatCommandLogic_Warn_String as i32, chat::WARN)));
        assert_eq!(init_command(24), None);
        let mut seen: Vec<i32> = INIT_COMMANDS.iter().map(|&(_, c)| c).collect();
        seen.sort();
        assert_eq!(seen, (2..=25).collect::<Vec<_>>());
        assert_eq!(ee_won_chat_help_row(chat::REPLY), R::ChatCommandLogic_ReplyHelp_String as i32);
        assert_eq!(ee_won_chat_help_row(chat::WARN), R::ChatCommandLogic_WarnHelp_String as i32);
        assert_eq!(ee_won_chat_help_row(chat::START_SHUTDOWN), R::ChatCommandLogic_WarnHelp_String as i32);
    }
}
