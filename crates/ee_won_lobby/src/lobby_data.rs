//! Load the installed lobby data without parsing or allocating a widget tree.
//! The network and audio hosts borrow the published slots until lobby shutdown.

use crate::{
    eeresource, lanview,
    lobbystrings::{decode, quoted_rest, LobbyStrings},
    resource::{self, EeWonResKind, RESOURCES},
};
use ee_won_core::text::WonText;

use std::{collections::HashMap, ffi::CStr};

static RESOURCE_FOLDER: std::sync::Mutex<Vec<u8>> = std::sync::Mutex::new(Vec::new());

/// `SetResourceFolder`: a '/' added unless it ends in a slash or a backslash (an empty folder reads its last byte
/// as the original's `[length-1]`, past the start: here it gets the '/').
pub(crate) fn set_resource_folder(folder: &[u8]) {
    let mut f = folder.to_vec();
    match f.last() {
        Some(b'/') | Some(b'\\') => {}
        _ => f.push(b'/'),
    }
    *RESOURCE_FOLDER.lock().unwrap_or_else(|e| e.into_inner()) = f;
}

/// `GetResourceFile`: a drive path kept, "./" stripped, else the resource folder first (the UNC and "html" tests
/// only ran for names under two bytes, where they never match).
pub(crate) fn resource_file(file: &[u8]) -> Vec<u8> {
    if file.len() >= 2 {
        if file[1] == b':' {
            return file.to_vec();
        }
        if file[0] == b'.' && (file[1] == b'/' || file[1] == b'\\') {
            return file[2..].to_vec();
        }
    }
    let mut out = RESOURCE_FOLDER.lock().unwrap_or_else(|e| e.into_inner()).clone();
    out.extend_from_slice(file);
    out
}

fn read(name: &str) -> Option<String> {
    lanview::read_local(resource_file(name.as_bytes())).map(|bytes| decode(&bytes))
}

#[derive(Debug, PartialEq)]
struct Audio<'a> {
    path: &'a str,
    flags: i32,
}

fn sounds(source: &str) -> Result<HashMap<&str, Audio<'_>>, String> {
    let mut rows = HashMap::new();
    for line in source.lines() {
        let Some((tag, entry)) = line.trim().split_once(':') else { continue };
        if !tag.eq_ignore_ascii_case("Sound") {
            continue;
        }
        let Some((name, value)) = entry.trim().split_once(char::is_whitespace) else {
            return Err(format!("Invalid sound: {entry}"));
        };
        // Backslashes in these paths are directory separators, not text escapes.
        let mut fields = value.split('"');
        let grouped = fields.next().is_some_and(|v| v.trim() == "(");
        let path = fields.next().filter(|s| !s.is_empty()).ok_or_else(|| format!("Missing sound path: {name}"))?;
        let suffix = fields.next().ok_or_else(|| format!("Unterminated sound path: {name}"))?;
        let mut flags = 0;
        if grouped {
            let (opts, _) = suffix.split_once(')').ok_or_else(|| format!("Invalid sound flags: {name}"))?;
            for flag in opts.split([',', ' ', '\t']).filter(|s| !s.is_empty()) {
                flags |= match flag.to_ascii_lowercase().as_str() {
                    "preload" => 1,
                    "music" => 2,
                    "muted" => 4,
                    _ => return Err(format!("Unknown sound flag: {flag}")),
                };
            }
        }
        rows.insert(name, Audio { path, flags });
    }
    Ok(rows)
}

fn credits(
    source: &str,
    game: Option<&str>,
    colors: &mut HashMap<String, u32>,
    lines: &mut Vec<(String, u32)>,
) -> Result<(), String> {
    for line in source.lines() {
        let Some((tag, value)) = line.trim().split_once(':') else { continue };
        let value = value.trim();
        if tag.eq_ignore_ascii_case("Define") {
            if let Some((key, rgb)) = value.split_once(char::is_whitespace) {
                if let Ok(c) = u32::from_str_radix(rgb.trim(), 16) {
                    colors.insert(key.to_owned(), c);
                }
            }
        } else if tag.eq_ignore_ascii_case("IncludeFile")
            && value.split(',').next().is_some_and(|f| f.trim().eq_ignore_ascii_case("GameCredits.cfg"))
        {
            if let Some(game) = game {
                credits(game, None, colors, lines)?;
            }
        } else if tag.eq_ignore_ascii_case("AddLine") {
            let (text, tail) = quoted_rest(value).ok_or_else(|| format!("Invalid credits line: {value}"))?;
            let color = if let Some(arg) = tail.trim().strip_prefix(',') {
                let key = arg.trim().trim_end_matches(';').trim_matches('$');
                colors
                    .get(key)
                    .copied()
                    .or_else(|| u32::from_str_radix(key, 16).ok())
                    .ok_or_else(|| format!("Unknown credits color: {key}"))?
            } else {
                u32::MAX
            };
            lines.push((text, color));
        }
    }
    Ok(())
}

fn text(strings: &LobbyStrings, section: &CStr, key: &CStr) -> Result<WonText, String> {
    let (section, key) = (section.to_string_lossy(), key.to_string_lossy());
    let value = strings.get(&section, &key).ok_or_else(|| format!("Missing lobby string: {section}.{key}"))?;
    Ok(WonText::from_utf16(&value.encode_utf16().collect::<Vec<_>>()))
}

/// Uncommitted values each own one reference. Failure releases the complete partial load.
struct Pending(Vec<(usize, isize)>);
impl Drop for Pending {
    fn drop(&mut self) {
        for &(_, value) in &self.0 {
            crate::hostops::rc(false, value);
        }
    }
}

pub(super) fn load() -> Result<(), String> {
    let required = |f: &str| read(f).ok_or_else(|| format!("Missing lobby resource: {f}"));
    let source = required("_LobbyResource.cfg")?;
    let mut strings = LobbyStrings::default();
    strings.parse(&source);
    strings.parse(&required("_GameResource.cfg")?);
    strings.parse(&required("_WONStatus.cfg")?);
    let audio = sounds(&source)?;
    let mut lines = Vec::new();
    credits(&required("CreditsDialog.cfg")?, read("GameCredits.cfg").as_deref(), &mut HashMap::new(), &mut lines)?;
    let game =
        eeresource::EE_RESOURCES.iter().map(|r| text(&strings, r.section, r.key)).collect::<Result<Vec<_>, _>>()?;
    let mut pending_sounds = Vec::new();
    let mut pending = Pending(Vec::with_capacity(RESOURCES.len()));
    for (index, row) in RESOURCES.iter().enumerate() {
        let held = match row.kind {
            EeWonResKind::Image => continue, // iced loads images through its own skin and asset cache
            EeWonResKind::String => crate::lobbytext::held_units(text(&strings, row.section, row.key)?.units()),
            EeWonResKind::Sound => {
                let name = row.key.to_string_lossy();
                let desc = audio.get(name.as_ref()).ok_or_else(|| format!("Missing sound: {name}"))?;
                let sound = if name == "LobbyMusic" {
                    crate::eesound::ee_won_eesound_music()
                } else {
                    ee_won_core::sound::decode(desc.flags, &resource_file(desc.path.as_bytes()))
                        .ok_or_else(|| format!("Could not decode sound: {}", desc.path))?
                };
                pending_sounds.push((index, sound));
                continue;
            }
        };
        pending.0.push((index, held));
    }
    for (index, held) in pending.0.drain(..) {
        resource::install_text(index, held);
    }
    for (index, sound) in pending_sounds {
        resource::install_sound(index, sound);
    }
    for (index, value) in game.iter().enumerate() {
        eeresource::set_text(index, value.units());
    }
    for (line, color) in lines {
        lanview::add_credit(line, color);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn installed_english_has_all_game_and_lobby_rows() {
        let source = include_str!("../../../src/Empire Earth/Language/WONLobby/en/_LobbyResource.cfg");
        let mut strings = LobbyStrings::default();
        strings.parse(source);
        strings.parse(include_str!("../../../src/Empire Earth/Language/WONLobby/en/_GameResource.cfg"));
        strings.parse(include_str!("../../../src/Empire Earth/Language/WONLobby/en/_WONStatus.cfg"));
        let audio = sounds(source).unwrap();
        for row in RESOURCES {
            match row.kind {
                EeWonResKind::Image => (),
                EeWonResKind::Sound => assert!(audio.contains_key(row.key.to_str().unwrap())),
                EeWonResKind::String => {
                    text(&strings, row.section, row.key).unwrap();
                }
            }
        }
        for row in eeresource::EE_RESOURCES {
            text(&strings, row.section, row.key).unwrap();
        }
    }

    #[test]
    fn paths_flags_and_credit_includes_do_not_need_dialog_widgets() {
        let rows = sounds(r#"Sound: Button (".\sounds\new.wav",Preload,Muted)"#).unwrap();
        assert_eq!(rows["Button"], Audio { path: r".\sounds\new.wav", flags: 5 });
        assert!(sounds(r#"Sound: Button ("x",Invalid)"#).is_err());
        let mut lines = Vec::new();
        credits(
            "Define: title 000080\nAddLine: \"Heading\",$title$\nIncludeFile: GameCredits.cfg,Optional\nAddLine: \"\"",
            Some("AddLine: \"Name\""),
            &mut HashMap::new(),
            &mut lines,
        )
        .unwrap();
        assert_eq!(lines, vec![("Heading".into(), 128), ("Name".into(), u32::MAX), (String::new(), u32::MAX)]);
    }

    #[test]
    fn loaded_credits_keep_the_last_selected_color() {
        let mut lines = Vec::new();
        credits(
            "AddLine: \"Title\",000080\nAddLine: \"Name\",800000\nAddLine: \"Other\"",
            None,
            &mut HashMap::new(),
            &mut lines,
        )
        .unwrap();
        lanview::reset_credits();
        for (line, color) in lines {
            lanview::add_credit(line, color);
        }
        lanview::ask_input(lanview::LobbyDialogKind::Credits, |_| {});
        let rows = lanview::active_credits();
        lanview::end_dialog(false);
        lanview::reset_credits();
        let lines: Vec<_> = rows.iter().map(|r| (r.text.as_str(), r.color)).collect();
        assert_eq!(lines, [("Title", 0x80), ("Name", 0x800000), ("Other", 0x800000)]);
    }
}
