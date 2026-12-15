//! Format the EE-GAME events parsed by tools/game_log.py. The first physics tick
//! and a clock rewind open a game file if settings permit it. Each tick holds
//! the session writer across its header, epoch changes and 30-second samples.
//! Simulation counters accumulate independently. AI, order and chat lines use
//! the same writer to preserve their position relative to the samples.

use crate::gamecpp::pobj;
pub use ee_sim::world::game_log::Kind;
use ee_sim::world::game_log::EE_GAME_LOG_CATEGORY_NAVAL_CITIZEN;
use ee_sim::world::game_log::{GameLog, Writer, MAX_PLAYERS as EE_GAME_LOG_MAX_PLAYERS};
#[cfg(test)]
use ee_sim::world::game_log::{EE_GAME_LOG_CATEGORY_LAND_CITIZEN, EE_GAME_LOG_CATEGORY_RESOURCE};
use ee_sim::world::{PlayerView, WorldView};

use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::P;
use std::io::{self, Write};

/// The headless driver writes its own diagnostics even when game logs are
/// disabled. Keep the prefix and payload under the same stderr lock.
#[cfg(not(test))]
pub(crate) struct SimulatorDiagnostics(pub(crate) io::Stderr);

#[cfg(not(test))]
impl ee_sim::world::game_log::Diagnostics for SimulatorDiagnostics {
    fn write(&self, parts: &[&[u8]]) {
        let mut stream = self.0.lock();
        for part in parts {
            let _ = stream.write_all(part);
        }
        let _ = stream.flush();
    }
}

/// Match C text mode for the game file only. On Windows every LF is
/// expanded, including an LF preceded by an explicit CR.
struct GameText<W> {
    output: W,
    crlf: bool,
}

impl<W: Write> Write for GameText<W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        if !self.crlf || !bytes.contains(&b'\n') {
            return self.output.write(bytes);
        }
        let mut encoded = Vec::with_capacity(bytes.len() + 1);
        for &byte in bytes {
            if byte == b'\n' {
                encoded.push(b'\r');
            }
            encoded.push(byte);
        }
        self.output.write_all(&encoded)?;
        Ok(bytes.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        self.output.flush()
    }
}

/// A `UWideString` member's text (its UTF-8 bytes).
fn wide_text(member: P) -> String {
    String::from_utf8_lossy(&crate::gamecpp::preferences::get_text(member, true)).into_owned()
}

/// The physics' game time and game over (0, false without the physics).
fn physics() -> (u64, bool) {
    let ph = crate::gamecpp::globals::get!(gPhysics) as P;
    if ph == 0 {
        return (0, false);
    }
    (
        (crate::gamecpp::records::physics_saved(ph).mGameTime as u32 as i64) as u32 as u64,
        (crate::gamecpp::records::physics_saved(ph).mGameOver as i64) != 0,
    )
}

/// The log's file name in local time: "/game-%Y%m%d-%H%M%S.log".
pub fn file_name(t: &ee_base::plat_core::time::PlatDateTime) -> String {
    format!("/game-{:04}{:02}{:02}-{:02}{:02}{:02}.log", t.year, t.month, t.day, t.hour, t.minute, t.second)
}

/// The log wanted (the settings' game log on, not EE-SIM) -> the data root.
fn wanted() -> Option<String> {
    let on = gobj::with_pref(|s| s.mGameLog != 0);
    if !on || ee_base::plat_core::sim::gPlatSimMode.get() != 0 {
        return None;
    }
    let mut root = [0u8; 1024];
    if ee_base::plat_core::path::data_root_into(&mut root) == 0 {
        return None;
    }
    let text = std::ffi::CStr::from_bytes_until_nul(&root).ok()?;
    Some(text.to_string_lossy().into_owned())
}

/// A path in the game's form (the data root's drive form on POSIX too) as the system's.
fn native(path: &str) -> Option<std::path::PathBuf> {
    let resolved = ee_base::plat_core::path::resolve_path(path.as_bytes())?;
    Some(String::from_utf8_lossy(&resolved).into_owned().into())
}

const EE_GAME_LOG_SAMPLE_MS: u64 = 30000;

const EE_GAME_LOG_GOAL_BUILD_REPAIR: u8 = 4;
const EE_GAME_LOG_GOAL_GATHER: u8 = 6;

/// A text as one word: blanks, tabs, '=' and new lines as '_'; "-" for none.
pub fn narrow(text: &str) -> String {
    let s: String = text.chars().map(|c| if matches!(c, ' ' | '\t' | '=' | '\n' | '\r') { '_' } else { c }).collect();
    if s.is_empty() {
        "-".into()
    } else {
        s
    }
}

fn close(l: &mut Writer<'_>) {
    if l.is_open() {
        if !l.state.ended {
            let last_time = l.state.last_time;
            l.write(&format!("EE-GAME {last_time} p0 end\n"));
        }
        l.close();
    }
}

fn epoch_of(p: &PlayerView) -> i64 {
    p.tech_tree().map_or(-1, |t| t.current_epoch())
}

/// The player's civilization's name (`mCivilization.GetName()`).
fn civ_name(pl: P) -> String {
    String::from_utf8_lossy(&ee_sim::units::player_objects::civilization_name(pl as u64)).into_owned()
}

fn civilization(p: &PlayerView) -> String {
    narrow(&civ_name(p.handle() as P))
}

fn open(l: &mut Writer<'_>) {
    close(l);
    let Some(root) = wanted() else {
        return; // off, or the headless simulation (its own report and trace)
    };
    let dir = format!("{root}/Logs");
    if let Some(d) = native(&dir) {
        let _ = std::fs::create_dir(d);
    }
    let now = ee_base::plat_core::time::local_time();
    let path = format!("{dir}{}", file_name(&now));
    let opened = native(&path)
        .ok_or_else(|| "not a path".to_string())
        .and_then(|n| std::fs::File::create(n).map_err(|e| e.to_string()));
    let file = match opened {
        Ok(f) => f,
        Err(e) => {
            crate::fixture::host::stderr(&format!("EE-GAME: cannot write the game log {path}: {e}\n"));
            return;
        }
    };
    crate::fixture::host::stderr(&format!("EE-GAME: the game log is {path}\n"));
    l.open(GameText { output: file, crlf: cfg!(windows) });
}

fn write_header(l: &mut Writer<'_>, world: &WorldView) {
    let lobby = crate::gamecpp::records::lobby_options_ptr();
    let o = *crate::gamecpp::records::lobby_options();
    l.write(&format!(
        "EE-GAME 0 p0 start map={} size={} difficulty={} players={}\n",
        narrow(&wide_text(lobby + gobj::OPT_MAP_TYPE)),
        o.mMapSize,
        o.mDifficulty,
        world.num_players() as u32
    ));
    l.state.civ = vec![String::new(); EE_GAME_LOG_MAX_PLAYERS];
    for i in 1..world.num_players() as usize {
        let Some(p) = world.player(i) else { continue };
        let pl = p.handle() as P;
        let ai = pobj(pl).mComputerPlayer.raw();
        let kind = if crate::gamecpp::records::player_is_human(pl) {
            "human"
        } else if ai != 0 {
            "computer"
        } else {
            "other"
        };
        // what it plays (EECPEngineName: its AI's id, "none" for a seat without one)
        let engine = if ai != 0 {
            String::from_utf8_lossy(&ee_sim::ai::next_game::engine_name(core::ptr::with_exposed_provenance_mut::<
                std::ffi::c_void,
            >(ai)))
            .into_owned()
        } else {
            "-".to_string()
        };
        // the computer player's personality and cheats (ee_sim ai personality.rs)
        let (personality, cheats) = if ai != 0 {
            let id = u64::from(p.id());
            let settings = p.player().ai_switches();
            let rule = settings.rule(id);
            let name = rule.id.split(|&b| b == 0).next().unwrap_or(&[]);
            (String::from_utf8_lossy(name).into_owned(), settings.cheat_names(id, o.mDifficulty))
        } else {
            ("-".to_string(), "-".to_string())
        };
        let civ = civ_name(pl);
        // color: the dbcolortable row (tools/game_log.py names it from the data); rgb its colour
        l.write(&format!(
            "EE-GAME 0 p{i} player kind={kind} name={} color={} rgb={:.2}/{:.2}/{:.2} civ={} personality={} cheats={} engine={}\n",
            narrow(&String::from_utf8_lossy(&crate::gamecpp::player_name(pl))),
            ee_data::tables::ee_data_player_color_find(
                crate::gamecpp::pcolor(pl)[0],
                crate::gamecpp::pcolor(pl)[1],
                crate::gamecpp::pcolor(pl)[2]
            ) as u32,
            crate::gamecpp::pcolor(pl)[0],
            crate::gamecpp::pcolor(pl)[1],
            crate::gamecpp::pcolor(pl)[2],
            narrow(&civ),
            personality,
            cheats,
            engine
        ));
        if i < EE_GAME_LOG_MAX_PLAYERS {
            l.state.civ[i] = narrow(&civ);
        }
    }
}

/// A player's sample's counts (the units in its list).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Counts {
    pub citizens: i32,
    pub boats: i32,
    pub idle: i32,
    pub builders: i32,
    pub army: i32,
    pub buildings: i32,
    pub unfinished: i32,
    pub towers: i32,
    pub gather: [i32; 7],
}

/// One living unit of the player's counted: its kind, whether it is built and a tower, its active goal's kind
/// (None: idle) and a gather goal's resource type.
pub fn count(
    c: &mut Counts,
    kind: Kind,
    built: bool,
    tower: bool,
    goal: Option<u8>,
    gather_type: impl FnOnce() -> u64,
) {
    if !kind.counted() {
        return;
    }
    if kind.citizen() {
        c.citizens += 1;
        if kind.category == EE_GAME_LOG_CATEGORY_NAVAL_CITIZEN {
            c.boats += 1;
        }
        match goal {
            None => c.idle += 1,
            Some(EE_GAME_LOG_GOAL_GATHER) => {
                let t = gather_type();
                c.gather[if t < 7 { t as usize } else { 0 }] += 1;
            }
            Some(EE_GAME_LOG_GOAL_BUILD_REPAIR) => c.builders += 1,
            _ => {}
        }
    } else if kind.building() {
        c.buildings += 1;
        if !built {
            c.unfinished += 1;
        } else if tower {
            c.towers += 1;
        }
    } else {
        c.army += 1;
    }
}

fn sample(l: &mut Writer<'_>, world: &WorldView, time: u64) {
    for i in 1..(world.num_players() as usize).min(EE_GAME_LOG_MAX_PLAYERS) {
        let Some(p) = world.player(i) else { continue };
        let civ = civilization(&p);
        if civ != l.state.civ[i] {
            // chosen after the start (the civilization screen opens in the game)
            l.write(&format!("EE-GAME {time} p{i} civ name={civ}\n"));
            l.state.civ[i] = civ;
        }
        let mut c = Counts::default();
        crate::gamecpp::records::visit_player_units(&p, |world, u| {
            let Some(x) = u.complex_unit() else { return };
            if u.hit_points() <= 0 {
                return;
            }
            let Some(kind) = Kind::of(&u) else { return };
            let tower = u.class().is_some_and(|k| k.unit_class().fields.mIsTower);
            let goal = x.active_goal_handle();
            let goal_kind = x.active_goal().map(|g| g.0);
            let goal_kind = if goal == 0 { None } else { goal_kind.or(Some(0xff)) };
            count(&mut c, kind, x.is_built(), tower, goal_kind, || {
                ee_sim::units::gather::resource_type_in(world, goal)
            });
        });
        let s: [i32; 7] = p.player().saved.mResourceCaps;
        let population: i32 = p.player().saved.mPopulationCount;
        let ee_sim::world::game_log::Sample { income: got, lost, lost_by: by } = l.take(i);
        let g = c.gather;
        l.write(&format!(
            "EE-GAME {time} p{i} sample epoch={} pop={population} citizens={} boats={} idle={} gather={}/{}/{}/{}/{} build={} army={} \
             buildings={} unfinished={} towers={} stock={}/{}/{}/{}/{} got={}/{}/{}/{}/{} lost={}/{}/{} lost_by={}/{}/{}\n",
            epoch_of(&p),
            c.citizens,
            c.boats,
            c.idle,
            g[2],
            g[3],
            g[4],
            g[5],
            g[6],
            c.builders,
            c.army,
            c.buildings,
            c.unfinished,
            c.towers,
            s[2],
            s[3],
            s[4],
            s[5],
            s[6],
            got[2],
            got[3],
            got[4],
            got[5],
            got[6],
            lost[0],
            lost[1],
            lost[2],
            by[0],
            by[1],
            by[2]
        ));
    }
}

/// `EEGameLogTick`: every physics tick (EEArtificialIntelligence::Update).
pub fn ee_game_log_tick(log: &GameLog, time: u32, world: &WorldView<'_>) {
    let time = u64::from(time);
    let mut l = log.writer();
    let starting = !l.state.started || time + 1000 < l.state.last_time;
    if starting {
        // the first game, or a new one (the clock went back)
        open(&mut l);
        l.state.started = true;
    }
    l.state.last_time = time;
    if !l.is_open() {
        return;
    }
    if starting {
        write_header(&mut l, world);
    }
    for i in 1..(world.num_players() as usize).min(EE_GAME_LOG_MAX_PLAYERS) {
        let e = world.player(i).map_or(-1, |p| epoch_of(&p));
        if e > l.state.epoch[i] {
            if l.state.epoch[i] >= 0 {
                l.write(&format!("EE-GAME {time} p{i} epoch to={e}\n"));
            }
            l.state.epoch[i] = e;
        }
    }
    if physics().1 && !l.state.ended {
        // the game's result: a last sample and the end line
        sample(&mut l, world, time);
        l.write(&format!("EE-GAME {time} p0 end result=over\n"));
        l.state.ended = true;
        return;
    }
    if l.state.ended {
        return;
    }
    if time >= l.state.next_sample {
        sample(&mut l, world, time);
        l.state.next_sample = time - time % EE_GAME_LOG_SAMPLE_MS + EE_GAME_LOG_SAMPLE_MS;
    }
}

fn chat_text(bytes: &[u8]) -> String {
    // CString::new used to reject the whole message on an interior NUL.
    if bytes.contains(&0) {
        return String::new();
    }
    String::from_utf8_lossy(bytes).replace(['\n', '\r'], " ")
}

/// Record an in-game chat message as a single line.
pub fn ee_game_log_chat(log: &GameLog, player: u32, bytes: &[u8]) {
    let mut l = log.writer();
    if !l.is_open() {
        return;
    }
    let text = chat_text(bytes);
    l.write(&format!("EE-GAME {} p{player} chat text={text}\n", physics().0));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chat_stays_on_one_line_and_preserves_the_legacy_text_rules() {
        assert_eq!(chat_text(b"hi\r\nthere\xff"), "hi  there�");
        assert_eq!(chat_text(b"bad\0input"), "");
    }

    #[test]
    fn the_file_name_uses_local_time() {
        let t = ee_base::plat_core::time::PlatDateTime {
            year: 2026,
            month: 3,
            day: 9,
            hour: 7,
            minute: 5,
            second: 4,
            ..Default::default()
        };
        assert_eq!(file_name(&t), "/game-20260309-070504.log");
    }

    #[test]
    fn game_files_expand_each_lf_only_in_windows_text_mode() {
        let raw = b"a\nb\r\nc\0d\n";
        for crlf in [false, true] {
            let mut writer = GameText { output: Vec::new(), crlf };
            writer.write_all(raw).unwrap();
            writer.flush().unwrap();
            if crlf {
                assert_eq!(writer.output.as_slice(), b"a\r\nb\r\r\nc\0d\r\n");
            } else {
                assert_eq!(writer.output.as_slice(), raw);
            }
        }
    }

    #[test]
    fn narrow_words() {
        assert_eq!(narrow("Hard AI = x\n"), "Hard_AI___x_");
        assert_eq!(narrow(""), "-");
    }

    #[test]
    fn counts_by_kind_and_work() {
        let mut c = Counts::default();
        let citizen = Kind { category: EE_GAME_LOG_CATEGORY_LAND_CITIZEN, land_building: false };
        let boat = Kind { category: EE_GAME_LOG_CATEGORY_NAVAL_CITIZEN, land_building: false };
        let house = Kind { category: 2, land_building: true };
        let tower = Kind { category: 0x1d, land_building: false };
        count(&mut c, citizen, true, false, None, || 0);
        count(&mut c, citizen, true, false, Some(EE_GAME_LOG_GOAL_GATHER), || 3);
        count(&mut c, boat, true, false, Some(EE_GAME_LOG_GOAL_GATHER), || 99);
        count(&mut c, citizen, true, false, Some(EE_GAME_LOG_GOAL_BUILD_REPAIR), || 0);
        count(&mut c, house, false, false, None, || 0);
        count(&mut c, tower, true, true, None, || 0);
        count(&mut c, Kind { category: 4, land_building: false }, true, false, None, || 0);
        count(&mut c, Kind { category: EE_GAME_LOG_CATEGORY_RESOURCE, land_building: false }, true, false, None, || 0);
        assert_eq!(
            c,
            Counts {
                citizens: 4,
                boats: 1,
                idle: 1,
                builders: 1,
                army: 1,
                buildings: 2,
                unfinished: 1,
                towers: 1,
                gather: [1, 0, 0, 1, 0, 0, 0]
            }
        );
    }
}
