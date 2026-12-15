//! The AI manifest (`Data/ai/ais.json`; `EECPEngine.cpp` `EECPAIReadManifest`, docs/AI_LUA_PLAN.md "AI manifest"):
//! the document's entries checked one by one, a bad entry skipped with a log line. The C++ reads the file, answers
//! whether a script's file exists and writes the log lines; the checks, their order and the lines' text are here.

use crate::ai::json::Value;

/// The engine log uses a 900-byte C string buffer, including the terminator.
/// Write the debugger and game line before mirroring it to the simulator.
pub fn write_engine_log(log: &crate::world::game_log::GameLog, text: &[u8], debug: impl FnOnce(&[u8])) {
    let text = &text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())];
    let text = &text[..text.len().min(899)];
    let line = [b"EE-AI engine ".as_slice(), text, b"\n"].concat();
    debug(&line);
    log.line(&line);
    if let Some(stream) = log.diagnostics() {
        stream.write(&[b"SIM ", &line]);
    }
}

/// The manifest's entries past this many are skipped (`kEECPMaxAIs`).
pub(crate) const MAX_AIS: usize = 64;

/// An AI of the manifest.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Entry {
    pub id: Vec<u8>,
    /// the lobby's text: UTF-8, a malformed byte as U+FFFD (the id when the entry has no name)
    pub name: Vec<u8>,
    pub script: Vec<u8>,
    pub description: Vec<u8>,
    pub random: bool,
    pub sees_all: bool,
    pub fills_garrison: bool,
    /// "classic": the lobby's Classic plays the first AI so marked (main 2b23546eb; docs/AI_LUA_UNITS.md section 11)
    pub classic: bool,
}

/// Saved seat identifiers match complete manifest ids, including their case.
pub fn find_id(entries: &[Entry], id: &[u8]) -> Option<usize> {
    entries.iter().position(|a| a.id == id)
}

/// What a read gives: the entries kept and the log lines, in order. `listed`: the document had its "ais" array (the
/// C++ then writes its summary line after these).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Manifest {
    pub entries: Vec<Entry>,
    pub log: Vec<Vec<u8>>,
    pub listed: bool,
}

/// `EECPAIIdOK`: 1 to 64 of a-z, 0-9 and _.
pub fn id_ok(id: &[u8]) -> bool {
    !id.is_empty() && id.len() <= 64 && id.iter().all(|&c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'_')
}

/// `EECPAIModuleOK`: a Lua module name as require takes it (letters, digits and _, in segments separated by dots).
pub fn module_ok(name: &[u8]) -> bool {
    if name.is_empty() || name.len() > 96 {
        return false;
    }
    let mut start = true;
    for &c in name {
        if c == b'.' {
            if start {
                return false;
            }
            start = true;
        } else if c.is_ascii_alphanumeric() || c == b'_' {
            start = false;
        } else {
            return false;
        }
    }
    !start
}

/// `EECPAIToGameText`: the text up to an embedded NUL, a byte that is not part of a well-formed sequence as U+FFFD.
pub fn to_game_text(text: &[u8]) -> Vec<u8> {
    use ee_base::plat_core::utf8;
    let end = text.iter().position(|&c| c == 0).unwrap_or(text.len());
    let text = &text[..end];
    let mut out = Vec::with_capacity(text.len());
    let mut i = 0;
    while i < text.len() {
        let (mut c, n) = utf8::decode(&text[i..]);
        if (utf8::STRAY_BASE + 0x80..=utf8::STRAY_BASE + 0xFF).contains(&c) {
            c = utf8::REPLACEMENT;
        }
        utf8::push(&mut out, c);
        i += n;
    }
    out
}

fn cat(parts: &[&[u8]]) -> Vec<u8> {
    parts.concat()
}

/// A text as a C string argument prints (`%s` of `c_str()`): up to its first NUL.
fn cs(text: &[u8]) -> &[u8] {
    &text[..text.iter().position(|&c| c == 0).unwrap_or(text.len())]
}

/// The manifest of the document read from `path` (`json::parse`'s result); `script_exists(module)` answers whether
/// the module's file is there (EE_AI_SCRIPTS's folder or Data\ai).
pub fn read(document: Result<Value, String>, path: &[u8], script_exists: &mut dyn FnMut(&[u8]) -> bool) -> Manifest {
    let mut m = Manifest::default();
    let root = match document {
        Ok(v) => v,
        Err(e) => {
            m.log.push(cat(&[path, b": ", e.as_bytes(), b": no AIs read (only classic and random)"]));
            return m;
        }
    };
    let list = match root.field(b"ais") {
        Some(Value::Array(items)) => items,
        _ => {
            m.log.push(cat(&[
                path,
                b": the document must be an object with an array \"ais\": no AIs read (only classic and random)",
            ]));
            return m;
        }
    };
    m.listed = true;
    for (k, e) in list.iter().enumerate() {
        let k_text = k.to_string();
        let where_ = cat(&[path, b": ais[", k_text.as_bytes(), b"]"]);
        let fields = match e {
            Value::Object(f) => f,
            _ => {
                m.log.push(cat(&[&where_, b": not an object: skipped"]));
                continue;
            }
        };
        let mut ai = Entry::default();
        let mut problem: Vec<u8> = Vec::new();
        for (key, v) in fields {
            let key = key.as_slice();
            match key {
                b"id" | b"name" | b"script" | b"description" => {
                    let Value::String(s) = v else {
                        problem = cat(&[key, b" must be a string"]);
                        break;
                    };
                    let slot = match key {
                        b"id" => &mut ai.id,
                        b"name" => &mut ai.name,
                        b"script" => &mut ai.script,
                        _ => &mut ai.description,
                    };
                    *slot = s.clone();
                }
                b"random" | b"sees_all" | b"fills_garrison" | b"classic" => {
                    let Value::Bool(b) = v else {
                        problem = cat(&[key, b" must be true or false"]);
                        break;
                    };
                    match key {
                        b"random" => ai.random = *b,
                        b"sees_all" => ai.sees_all = *b,
                        b"fills_garrison" => ai.fills_garrison = *b,
                        _ => ai.classic = *b,
                    }
                }
                _ => m.log.push(cat(&[&where_, b": unknown key \"", cs(key), b"\" ignored"])),
            }
        }
        if problem.is_empty() && !id_ok(&ai.id) {
            problem = cat(&[b"id '", &ai.id, b"' must be 1 to 64 of a-z, 0-9 and _"]);
        }
        if problem.is_empty() && (ai.id == b"classic" || ai.id == b"random" || ai.id == b"next" || ai.id == b"none") {
            problem = cat(&[b"id '", &ai.id, b"' is reserved (classic, random, next, none)"]);
        }
        if problem.is_empty() && m.entries.iter().any(|o| o.id == ai.id) {
            problem = cat(&[b"id '", &ai.id, b"' is listed twice"]);
        }
        if problem.is_empty() && !module_ok(&ai.script) {
            problem = cat(&[
                b"script '",
                &ai.script,
                b"' is not a module name (letters, digits and _, in segments separated by dots)",
            ]);
        }
        if problem.is_empty() && !script_exists(&ai.script) {
            problem = cat(&[b"script '", &ai.script, b"': no such file under Data/ai"]);
        }
        if problem.is_empty() && m.entries.len() >= MAX_AIS {
            problem = format!("more than {MAX_AIS} AIs").into_bytes();
        }
        if !problem.is_empty() {
            m.log.push(cat(&[&where_, b": ", cs(&problem), b": skipped"]));
            continue;
        }
        ai.name = to_game_text(if ai.name.is_empty() { &ai.id } else { &ai.name });
        m.entries.push(ai);
    }
    m
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn engine_diagnostics_keep_the_original_buffer_and_nul_boundaries() {
        let log = crate::world::game_log::GameLog::default();
        write_engine_log(&log, b"one\0two", |line| assert_eq!(line, b"EE-AI engine one\n"));
        write_engine_log(&log, &[b'a'; 900], |line| {
            assert_eq!(line, [b"EE-AI engine ".as_slice(), &[b'a'; 899], b"\n"].concat());
        });
    }

    #[test]
    fn game_text() {
        assert_eq!(to_game_text(b"a\xffb\xe2\x82"), "a\u{fffd}b\u{fffd}\u{fffd}".as_bytes());
        assert_eq!(to_game_text("é".as_bytes()), "é".as_bytes());
        assert_eq!(to_game_text(b"\xed\xa0\x80"), "\u{fffd}\u{fffd}\u{fffd}".as_bytes());
    }
}
