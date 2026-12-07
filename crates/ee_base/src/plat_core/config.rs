//! `platform/PlatConfig.h`: the configuration file config.yaml, YAML read and written through `crate::yaml`
//! (serde-saphyr; docs/MODERNIZATION_PLAN.md A5). One implementation on every system: the C runtime's stdio for the
//! file (its bytes are the path, as the game's other code opens files), the data root (`path`) for its place. The
//! whole file is kept in memory as a tree of blocks (keys that differ only in ASCII case are one key), loaded on
//! first use and rewritten after every change through "<file>.new", which then replaces it. Values are texts; one
//! that is not UTF-8 is written with U+FFFD in place of its bad bytes.
//!
//! A file that is not YAML (or not a mapping) is not used: the game says so on stderr, starts from no settings and,
//! before it first rewrites the file, keeps it as "<file>.bad".
//!
//! `parse` and `render` are pure and carry the format; `Store` is the tree and its file, and takes the file's path,
//! so tests use their own files; the exported functions at the end use one shared `Store` under a lock.

use std::ffi::{c_char, c_int};
use std::path::PathBuf;
use std::sync::{Mutex, PoisonError};

use serde::ser::{Serialize, SerializeMap, Serializer};

use crate::plat_core::c_text::bytes;
use crate::yaml::{self, Tree};

// ---- the tree

/// A key: a value, or a block of keys.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Node {
    name: Vec<u8>,
    /// A value: as the game set it (unquoted).
    text: Vec<u8>,
    block: bool,
    /// A value set as a number or boolean: never quoted.
    plain: bool,
    /// A block's keys in their first-written order.
    children: Vec<Node>,
}

impl Node {
    const fn root() -> Self {
        Self { name: Vec::new(), text: Vec::new(), block: true, plain: false, children: Vec::new() }
    }

    fn named(name: &[u8]) -> Self {
        Self { name: name.to_vec(), ..Self::default() }
    }

    fn find_child(&self, name: &[u8]) -> Option<usize> {
        self.children.iter().position(|child| child.name.eq_ignore_ascii_case(name))
    }

    /// The child called `name`, a new one at the end when there is none.
    fn child_or_new(&mut self, name: &[u8]) -> &mut Node {
        let index = match self.find_child(name) {
            Some(index) => index,
            None => {
                self.children.push(Node::named(name));
                self.children.len() - 1
            }
        };
        &mut self.children[index]
    }

    fn set_value(&mut self, text: Vec<u8>, plain: bool) {
        self.block = false;
        self.children.clear();
        self.text = text;
        self.plain = plain;
    }

    /// The block at `path` ("a.b"; empty for this one); `create` makes the missing blocks (a value in the way is
    /// replaced by a block). None when it is missing or a part of the path is empty.
    fn find_block(&mut self, path: &[u8], create: bool) -> Option<&mut Node> {
        if path.is_empty() {
            return Some(self);
        }
        let end = path.iter().position(|&c| c == b'.').unwrap_or(path.len());
        if end == 0 {
            return None;
        }
        let name = &path[..end];
        if !create && self.find_child(name).is_none() {
            return None;
        }
        let child = self.child_or_new(name);
        if !child.block {
            if !create {
                return None;
            }
            child.block = true;
            child.text.clear();
        }
        let rest = if end < path.len() { &path[end + 1..] } else { &path[end..] };
        child.find_block(rest, create)
    }

    fn find_value(&mut self, path: &[u8], key: &[u8]) -> Option<&Node> {
        let block = self.find_block(path, false)?;
        block.find_child(key).map(|index| &block.children[index]).filter(|node| !node.block)
    }
}

// ---- the text format: YAML through crate::yaml

/// A null's spellings (YAML 1.2 core): its value is an empty text.
fn is_null(text: &[u8]) -> bool {
    matches!(text, b"" | b"~" | b"null" | b"Null" | b"NULL")
}

/// A document's mapping merged into `block`: keys that differ only in ASCII case are one key (the first spelling
/// kept, the last value); a list is no setting and is left out.
fn merge(block: &mut Node, document: &[u8], entries: Vec<(yaml::Scalar, yaml::Item)>) {
    for (key, item) in entries {
        let key = key.bytes(document);
        if key.is_empty() {
            continue;
        }
        match item.value {
            Tree::Map(inner) => {
                let node = block.child_or_new(key);
                if !node.block {
                    node.block = true;
                    node.text.clear();
                    node.plain = false;
                }
                merge(node, document, inner);
            }
            Tree::Scalar(s) => {
                let text = s.bytes(document);
                if !s.quoted && s.text.is_none() && is_null(text) {
                    block.child_or_new(key).set_value(Vec::new(), false);
                } else {
                    block.child_or_new(key).set_value(text.to_vec(), !s.quoted);
                }
            }
            Tree::List(_) => {}
        }
    }
}

/// The tree of a file's bytes (nothing in it: an empty tree); a document that is not YAML, or not a mapping, is an
/// error with its line.
pub(crate) fn parse(data: &[u8]) -> Result<Node, yaml::Error> {
    let mut root = Node::root();
    match yaml::tree(data)? {
        None => {}
        Some(yaml::Item { value: Tree::Map(entries), .. }) => merge(&mut root, data, entries),
        Some(item) => {
            return Err(yaml::Error { line: item.line, column: 1, message: "the settings must be a mapping".into() });
        }
    }
    Ok(root)
}

const HEADER: &str =
    "# Empire Earth AoC settings. The game rewrites this file whenever a setting changes (comments are not kept).\n";

/// A block as the writer takes it: its keys in their first-written order, an empty block left out.
struct Block<'a>(&'a Node);

/// A value: a number or a boolean the game set (or a file had) unquoted is written as one; any other text is a
/// string, quoted when YAML needs it. The text ends at a NUL, as the game reads it.
struct Value<'a>(&'a Node);

impl Serialize for Block<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let children: Vec<&Node> = self.0.children.iter().filter(|c| !c.block || !c.children.is_empty()).collect();
        let mut map = s.serialize_map(Some(children.len()))?;
        for child in children {
            let key = String::from_utf8_lossy(&child.name);
            if child.block {
                map.serialize_entry(&key, &Block(child))?;
            } else {
                map.serialize_entry(&key, &Value(child))?;
            }
        }
        map.end()
    }
}

impl Serialize for Value<'_> {
    fn serialize<S: Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        let text = String::from_utf8_lossy(as_c_text(&self.0.text));
        if self.0.plain {
            if let Ok(n) = text.parse::<i64>() {
                if n.to_string() == text {
                    return s.serialize_i64(n);
                }
            }
            if text == "true" || text == "false" {
                return s.serialize_bool(text == "true");
            }
        }
        s.serialize_str(&text)
    }
}

/// The file's bytes for a tree: the header line, then the YAML 1.2 document.
pub(crate) fn render(root: &Node) -> Vec<u8> {
    let body = yaml::to_string(&Block(root)).expect("a tree of texts always serializes");
    [HEADER.as_bytes(), body.as_bytes()].concat()
}

/// A key the game may set: no separator or path dot, no blanks around it, no control characters, not "...:".
fn valid_key(key: &[u8]) -> bool {
    let (Some(&first), Some(&last)) = (key.first(), key.last()) else {
        return false;
    };
    if first == b' ' || last == b' ' || key.contains(&b'.') {
        return false;
    }
    let colon_end = |i: usize| key[i] == b':' && (i + 1 == key.len() || key[i + 1] == b' ');
    key.iter().all(|&c| c >= 0x20) && !(0..key.len()).any(colon_end)
}

// ---- integers: PlatConfigGetInt reads with strtoll base 0

fn hex_digit(c: u8) -> Option<u8> {
    match c {
        b'0'..=b'9' => Some(c - b'0'),
        b'a'..=b'f' => Some(c - b'a' + 10),
        b'A'..=b'F' => Some(c - b'A' + 10),
        _ => None,
    }
}

/// strtoll(text, &end, 0): the value and how many bytes it used; None when there are no digits; `value` saturates and
/// `overflowed` is set past the range, as strtoll does and as errno would say.
fn strtoll_base0(text: &[u8]) -> Option<(i64, usize, bool)> {
    let mut i = 0;
    while text.get(i).is_some_and(|&c| matches!(c, b' ' | b'\t' | b'\n' | 0x0b | 0x0c | b'\r')) {
        i += 1;
    }
    let negative = text.get(i) == Some(&b'-');
    if matches!(text.get(i), Some(b'-' | b'+')) {
        i += 1;
    }
    let mut radix = 10u64;
    if text.get(i) == Some(&b'0') {
        radix = 8;
        // 0x introduces hex only when a hex digit follows; otherwise the "0" stands alone
        if matches!(text.get(i + 1), Some(b'x' | b'X')) && text.get(i + 2).copied().and_then(hex_digit).is_some() {
            radix = 16;
            i += 2;
        }
    }
    let digits_start = i;
    let mut magnitude: u64 = 0;
    let mut overflowed = false;
    while let Some(digit) = text.get(i).copied().and_then(|c| match c {
        b'0'..=b'9' if ((c - b'0') as u64) < radix => Some((c - b'0') as u64),
        b'a'..=b'f' if radix == 16 => Some((c - b'a' + 10) as u64),
        b'A'..=b'F' if radix == 16 => Some((c - b'A' + 10) as u64),
        _ => None,
    }) {
        magnitude = match magnitude.checked_mul(radix).and_then(|m| m.checked_add(digit)) {
            Some(next) => next,
            None => {
                overflowed = true;
                u64::MAX
            }
        };
        i += 1;
    }
    if i == digits_start {
        return None;
    }
    let (value, range_overflow) = if negative {
        match i64::try_from(magnitude) {
            Ok(m) => (-m, false),
            Err(_) if magnitude == 1 << 63 => (i64::MIN, false),
            Err(_) => (i64::MIN, true),
        }
    } else {
        i64::try_from(magnitude).map_or((i64::MAX, true), |m| (m, false))
    };
    Some((value, i, overflowed || range_overflow))
}

/// A value's text as an integer (`PlatConfigGetInt`: true/false as 1/0, decimal, 0x hex, 0 octal; 0x80000000..0xffffffff
/// are the bit pattern).
fn parse_int(text: &[u8]) -> Option<i32> {
    if text.eq_ignore_ascii_case(b"true") {
        return Some(1);
    }
    if text.eq_ignore_ascii_case(b"false") {
        return Some(0);
    }
    let (value, used, overflowed) = strtoll_base0(text)?;
    if used != text.len() || overflowed || !(-2_147_483_648..=4_294_967_295).contains(&value) {
        return None;
    }
    Some(value as u32 as i32) // 0x80000000..0xffffffff: the bit pattern
}

// ---- the file

const SEPARATOR: u8 = if cfg!(windows) { b'\\' } else { b'/' };

fn os_path(path: &[u8]) -> Option<PathBuf> {
    let end = path.iter().position(|&b| b == 0).unwrap_or(path.len());
    let slice = &path[..end];
    #[cfg(unix)]
    {
        use std::os::unix::ffi::OsStrExt;
        Some(PathBuf::from(std::ffi::OsStr::from_bytes(slice)))
    }
    #[cfg(windows)]
    {
        std::str::from_utf8(slice).ok().map(PathBuf::from)
    }
}

fn read_file(path: &[u8]) -> Option<Vec<u8>> {
    std::fs::read(os_path(path)?).ok()
}

fn file_exists(path: &[u8]) -> bool {
    os_path(path).is_some_and(|p| p.is_file())
}

/// How long a replace waits for another process to let go of the file (Windows), in 10 ms steps.
#[cfg(windows)]
const REPLACE_TRIES: u32 = 50;

/// Replaces `path` with `temporary`. Another process that has the file open without delete sharing (a virus
/// scanner, the search indexer, a reader such as an editor or a test's dump) makes rename fail with access
/// denied or a sharing violation for as long as it holds it: the replace is retried for up to half a second then
/// (`write_file` then rewrites the file in place).
#[cfg(windows)]
fn replace_file(temporary: &[u8], path: &[u8]) -> bool {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, ERROR_LOCK_VIOLATION, ERROR_SHARING_VIOLATION};
    let (Some(from), Some(to)) = (os_path(temporary), os_path(path)) else {
        return false;
    };
    for _ in 0..REPLACE_TRIES {
        match std::fs::rename(&from, &to) {
            Ok(()) => return true,
            Err(e) => {
                let error = e.raw_os_error().unwrap_or(0) as u32;
                if error != ERROR_ACCESS_DENIED && error != ERROR_SHARING_VIOLATION && error != ERROR_LOCK_VIOLATION {
                    return false;
                }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
        }
    }
    false
}

/// Runs `replace` up to `tries` times, sleeping 50 ms before each retry, until it succeeds (main's retry, kept for
/// its test; `replace_file` above retries only the sharing errors and `write_file` then rewrites in place).
#[allow(dead_code)]
fn retry_replace(tries: u32, mut replace: impl FnMut() -> bool) -> bool {
    for attempt in 0..tries {
        if attempt != 0 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        if replace() {
            return true;
        }
    }
    false
}

#[cfg(unix)]
fn replace_file(temporary: &[u8], path: &[u8]) -> bool {
    let (Some(from), Some(to)) = (os_path(temporary), os_path(path)) else {
        return false;
    };
    std::fs::rename(from, to).is_ok()
}

/// Writes the file through "<file>.new", which then replaces it.
fn write_file(path: &[u8], data: &[u8]) -> bool {
    let mut temporary = path.to_vec();
    temporary.extend_from_slice(b".new");
    let Some(temp_path) = os_path(&temporary) else {
        return false;
    };
    if std::fs::write(&temp_path, data).is_err() {
        return false;
    }
    if replace_file(&temporary, path) {
        return true;
    }
    let _ = std::fs::remove_file(&temp_path);
    // a file another process keeps open without delete sharing cannot be replaced, but one that shares writing
    // (as scanners and the C runtime's readers do) can still be rewritten in place
    write_in_place(path, data)
}

/// Rewrites the file itself (no replace): the last resort when another process holds it.
fn write_in_place(path: &[u8], data: &[u8]) -> bool {
    os_path(path).is_some_and(|p| std::fs::write(p, data).is_ok())
}

fn getenv(name: &str) -> Option<Vec<u8>> {
    let val = std::env::var_os(name)?;
    #[cfg(unix)]
    let bytes = {
        use std::os::unix::ffi::OsStrExt;
        val.as_bytes().to_vec()
    };
    #[cfg(windows)]
    let bytes = val.into_string().ok()?.into_bytes();
    (!bytes.is_empty()).then_some(bytes)
}

/// The data root's config.yaml, as a native path.
fn primary_path() -> Vec<u8> {
    let Some(mut path) = crate::plat_core::path::data_root_native() else {
        return b"config.yaml".to_vec();
    };
    if !path.is_empty() && path.last() != Some(&b'/') && path.last() != Some(&b'\\') {
        path.push(SEPARATOR);
    }
    path.extend_from_slice(b"config.yaml");
    path
}

/// The user's configuration directory (native path, no trailing separator; None when unknown).
fn user_directory() -> Option<Vec<u8>> {
    #[cfg(windows)]
    {
        let mut path = getenv("APPDATA")?;
        path.extend_from_slice(b"\\Empire Earth AoC");
        Some(path)
    }
    #[cfg(target_os = "macos")]
    {
        let mut path = getenv("HOME")?;
        path.extend_from_slice(b"/Library/Application Support/Empire Earth AoC");
        Some(path)
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        if let Some(config) = getenv("XDG_CONFIG_HOME").filter(|c| c.first() == Some(&b'/')) {
            let mut path = config;
            path.extend_from_slice(b"/empire-earth-aoc");
            return Some(path);
        }
        let mut path = getenv("HOME")?;
        path.extend_from_slice(b"/.config/empire-earth-aoc");
        Some(path)
    }
}

/// Every directory of `path`.
fn make_directories(path: &[u8]) -> bool {
    os_path(path).is_some_and(|p| std::fs::create_dir_all(p).is_ok())
}

fn choose_path() -> Vec<u8> {
    if let Some(path) = getenv("EE_CONFIG") {
        return path;
    }
    let primary = primary_path();
    if file_exists(&primary) {
        return primary;
    }
    if let Some(mut user) = user_directory() {
        user.push(SEPARATOR);
        user.extend_from_slice(b"config.yaml");
        if file_exists(&user) {
            return user;
        }
    }
    primary
}

// ---- the store

/// The configuration in memory and the file behind it.
#[derive(Debug)]
pub(crate) struct Store {
    root: Node,
    path: Vec<u8>,
    /// The file was not YAML: it is kept as "<file>.bad" before the first rewrite.
    unreadable: bool,
}

impl Store {
    pub(crate) fn load(path: Vec<u8>) -> Self {
        let parsed = read_file(&path).map(|data| parse(&data));
        let unreadable = matches!(parsed, Some(Err(_)));
        if let Some(Err(e)) = &parsed {
            eprintln!("{}: {e}: the settings in it are not used", String::from_utf8_lossy(&path));
        }
        let root = parsed.and_then(Result::ok).unwrap_or_else(Node::root);
        Self { root, path, unreadable }
    }

    /// Rewrites the file; when its directory cannot be written (and EE_CONFIG does not name it), moves to the user's
    /// configuration directory.
    fn save(&mut self) -> bool {
        if self.unreadable {
            self.unreadable = false;
            if let Some(old) = read_file(&self.path) {
                write_file(&[self.path.as_slice(), b".bad"].concat(), &old);
            }
        }
        let data = render(&self.root);
        if write_file(&self.path, &data) {
            return true;
        }
        let Some(mut user) = user_directory() else {
            return false;
        };
        if getenv("EE_CONFIG").is_some() || !make_directories(&user) {
            return false;
        }
        user.push(SEPARATOR);
        user.extend_from_slice(b"config.yaml");
        if user == self.path || !write_file(&user, &data) {
            return false;
        }
        self.path = user;
        true
    }

    fn get(&mut self, block: &[u8], key: &[u8]) -> Option<Vec<u8>> {
        self.root.find_value(block, key).map(|node| node.text.clone())
    }

    fn set(&mut self, block: &[u8], key: &[u8], text: Vec<u8>, plain: bool) -> bool {
        if !valid_key(key) {
            return false;
        }
        let Some(parent) = self.root.find_block(block, true) else {
            return false;
        };
        if let Some(node) = parent.find_child(key).map(|index| &parent.children[index]) {
            if !node.block && node.text == text && node.plain == plain {
                return true; // unchanged: no rewrite
            }
        }
        parent.child_or_new(key).set_value(text, plain);
        self.save()
    }

    /// Removes a value, or with no key the whole block.
    fn delete(&mut self, block: &[u8], key: Option<&[u8]>) -> bool {
        let Some(key) = key else {
            if block.is_empty() {
                return false;
            }
            let (parent_path, name) = match block.iter().rposition(|&c| c == b'.') {
                Some(dot) => (&block[..dot], &block[dot + 1..]),
                None => (&block[..0], block),
            };
            let Some(parent) = self.root.find_block(parent_path, false) else {
                return false;
            };
            let Some(index) = parent.find_child(name).filter(|&i| parent.children[i].block) else {
                return false;
            };
            parent.children.remove(index);
            return self.save();
        };
        let Some(parent) = self.root.find_block(block, false) else {
            return false;
        };
        let Some(index) = parent.find_child(key).filter(|&i| !parent.children[i].block) else {
            return false;
        };
        parent.children.remove(index);
        self.save()
    }
}

// ---- the C interface: one store, loaded on first use

static STORE: Mutex<Option<Store>> = Mutex::new(None);

fn with_store<T>(work: impl FnOnce(&mut Store) -> T) -> T {
    let mut guard = STORE.lock().unwrap_or_else(PoisonError::into_inner);
    let store = guard.get_or_insert_with(|| Store::load(choose_path()));
    work(store)
}

/// Copies a value into the caller's buffer: 0 when it does not fit, 1 otherwise.
fn copy_value(value: &[u8], out: &mut [u8]) -> c_int {
    if value.len() + 1 > out.len() {
        return 0;
    }
    out[..value.len()].copy_from_slice(value);
    out[value.len()] = 0;
    1
}

/// A value as the game reads it: the text up to a NUL inside it, the way a C string stops.
fn as_c_text(value: &[u8]) -> &[u8] {
    value.split(|&c| c == 0).next().unwrap_or(&[])
}

pub unsafe fn PlatConfigGetString(block: *const c_char, key: *const c_char, out: *mut c_char, size: u32) -> c_int {
    if key.is_null() || out.is_null() || size == 0 {
        return 0;
    }
    match with_store(|store| store.get(bytes(block), bytes(key))) {
        Some(value) => {
            let buf = std::slice::from_raw_parts_mut(out.cast::<u8>(), size as usize);
            copy_value(&value, buf)
        }
        None => 0,
    }
}

pub unsafe fn PlatConfigGetInt(block: *const c_char, key: *const c_char, out: *mut i32) -> c_int {
    if out.is_null() || key.is_null() {
        return 0;
    }
    let Some(value) = with_store(|store| store.get(bytes(block), bytes(key))) else {
        return 0;
    };
    // the C++ read it through a 64-byte buffer: a longer value is no integer
    if value.len() + 1 > 64 {
        return 0;
    }
    match parse_int(as_c_text(&value)) {
        Some(number) => {
            *out = number;
            1
        }
        None => 0,
    }
}

pub unsafe fn PlatConfigSetString(block: *const c_char, key: *const c_char, value: *const c_char) -> c_int {
    with_store(|store| store.set(bytes(block), bytes(key), bytes(value).to_vec(), false)) as c_int
}

pub unsafe fn PlatConfigSetInt(block: *const c_char, key: *const c_char, value: i32) -> c_int {
    with_store(|store| store.set(bytes(block), bytes(key), value.to_string().into_bytes(), true)) as c_int
}

pub unsafe fn PlatConfigSetBool(block: *const c_char, key: *const c_char, value: c_int) -> c_int {
    let text = if value != 0 { &b"true"[..] } else { &b"false"[..] };
    with_store(|store| store.set(bytes(block), bytes(key), text.to_vec(), true)) as c_int
}

pub unsafe fn PlatConfigDelete(block: *const c_char, key: *const c_char) -> c_int {
    let key = (!key.is_null()).then(|| bytes(key));
    with_store(|store| store.delete(bytes(block), key)) as c_int
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plat_core::c_text::terminated;
    use crate::plat_core::{test_dir, test_globals, test_set_env};

    fn parsed(text: &[u8]) -> Node {
        parse(text).unwrap()
    }

    fn value(root: &mut Node, block: &[u8], key: &[u8]) -> Option<Vec<u8>> {
        root.find_value(block, key).map(|n| n.text.clone())
    }

    /// A hand-written file: a byte order mark, comments, quotes, CR LF, a document marker, other indents.
    const HAND_WRITTEN: &[u8] = b"\xef\xbb\xbf# settings\r\n---\r\nhand:   # a block\r\n    a: 1  # one\r\n\r\n\
          \x20\x20\x20\x20b: 'it''s # here'\r\n    inner:\r\n        c: \"x\\ty\\x41\"\r\n    d: yes\r\n\
          \x20\x20\x20\x20url: http://x#y\r\n    e: ~\r\n    f: 0x10\r\n    g: 007\r\nother: \"plain text: no\"\r\n";

    #[test]
    fn a_held_file_is_replaced_on_a_later_try() {
        let mut calls = 0;
        assert!(retry_replace(10, || {
            calls += 1;
            calls == 3
        }));
        assert_eq!(calls, 3);
        let mut calls = 0;
        assert!(!retry_replace(2, || {
            calls += 1;
            false
        }));
        assert_eq!(calls, 2);
    }

    #[test]
    fn parses_comments_quotes_crlf_and_other_indents() {
        let mut root = parsed(HAND_WRITTEN);
        assert_eq!(value(&mut root, b"hand", b"a").unwrap(), b"1");
        assert_eq!(value(&mut root, b"hand", b"b").unwrap(), b"it's # here");
        assert_eq!(value(&mut root, b"hand.inner", b"c").unwrap(), b"x\tyA");
        assert_eq!(value(&mut root, b"hand", b"d").unwrap(), b"yes");
        assert_eq!(value(&mut root, b"hand", b"url").unwrap(), b"http://x#y");
        assert_eq!(value(&mut root, b"hand", b"e").unwrap(), b"");
        // numbers keep their text: GetInt reads it
        assert_eq!(value(&mut root, b"hand", b"f").unwrap(), b"0x10");
        assert_eq!(value(&mut root, b"hand", b"g").unwrap(), b"007");
        assert_eq!(value(&mut root, b"", b"other").unwrap(), b"plain text: no");
    }

    #[test]
    fn keys_and_blocks_ignore_ascii_case_and_keep_their_first_spelling() {
        let mut root = parsed(b"Display:\n  Width: 1\ndisplay:\n  HEIGHT: 2\n");
        assert_eq!(value(&mut root, b"DISPLAY", b"width").unwrap(), b"1");
        assert_eq!(value(&mut root, b"display", b"height").unwrap(), b"2");
        assert_eq!(root.children.len(), 1);
        assert_eq!(root.children[0].name, b"Display");
    }

    #[test]
    fn a_value_replaces_a_block_of_the_same_name_and_back() {
        let mut root = parsed(b"a:\n  b: 1\nA: 5\n");
        assert_eq!(value(&mut root, b"", b"a").unwrap(), b"5");
        assert!(root.find_block(b"a", false).is_none());
        let mut root = parsed(b"a: 5\nA:\n  b: 1\n");
        assert_eq!(value(&mut root, b"a", b"b").unwrap(), b"1");
        assert!(value(&mut root, b"", b"a").is_none()); // a block is no value
    }

    /// What YAML refuses is an error with its line: the file's settings are not used.
    #[test]
    fn a_file_that_is_not_yaml_is_an_error_with_its_line() {
        let line = |text: &[u8]| parse(text).unwrap_err().line;
        assert_eq!(line(b"a: 1\na: 2\n"), 2); // a duplicate key
        assert_eq!(line(b"a:\n\tb: 1\n"), 2); // a tab indent
        assert_eq!(line(b"ok: 1\nbad: \"no close\n"), 2);
        assert_eq!(line(b"a: 1\nb: x: y\n"), 2);
        assert_eq!(line(b"b: 1\n<<: {a: 1}\n"), 2); // a merge key
        assert_eq!(line(b"- a\n- b\n"), 1); // not a mapping
        assert_eq!(line(b"a: 1\n---\nb: 2\n"), 3); // two documents
        assert_eq!(line(b"a: \xff\n"), 1);
        // a list is no setting
        let mut root = parsed(b"l: [1, 2]\nm:\n  - x\nok: 1\n");
        assert_eq!(value(&mut root, b"", b"ok").unwrap(), b"1");
        assert_eq!(root.children.len(), 1);
    }

    #[test]
    fn nulls_and_booleans() {
        let mut root = parsed(b"a: ~\nb: null\nc:\nd: '~'\ne: no\nf: TRUE\n");
        assert_eq!(value(&mut root, b"", b"a").unwrap(), b"");
        assert_eq!(value(&mut root, b"", b"b").unwrap(), b"");
        assert_eq!(value(&mut root, b"", b"c").unwrap(), b"");
        assert_eq!(value(&mut root, b"", b"d").unwrap(), b"~");
        // YAML 1.2: "no" is a text, so no integer; TRUE is a boolean
        assert_eq!(parse_int(&value(&mut root, b"", b"e").unwrap()), None);
        assert_eq!(parse_int(&value(&mut root, b"", b"f").unwrap()), Some(1));
    }

    #[test]
    fn values_are_written_as_yaml_reads_them_back() {
        let mut root = Node::root();
        let texts: [(&[u8], bool); 16] = [
            (b"Unknown", false),
            (br#"C:\Games "x""#, false),
            (b"", false),
            (b" lead", false),
            (b"trail\t", false),
            (b"-dash", false),
            (b"12", false),
            (b"12", true),
            (b"true", false),
            (b"true", true),
            (b"no", false),
            (b"~", false),
            (b"a: b", false),
            (b"a #b", false),
            (b"ctl\x01\x7f\n", false),
            ("caf\u{e9}".as_bytes(), false),
        ];
        for (k, (text, plain)) in texts.iter().enumerate() {
            root.child_or_new(format!("k{k}").as_bytes()).set_value(text.to_vec(), *plain);
        }
        let file = render(&root);
        let mut again = parse(&file).unwrap_or_else(|e| panic!("{e}: {}", String::from_utf8_lossy(&file)));
        for (k, (text, _)) in texts.iter().enumerate() {
            assert_eq!(value(&mut again, b"", format!("k{k}").as_bytes()).unwrap(), *text, "k{k}");
        }
        let text = String::from_utf8(file).unwrap();
        assert!(text.contains("\nk6: '12'\n") || text.contains("\nk6: \"12\"\n"), "{text}");
        assert!(text.contains("\nk7: 12\n"), "{text}");
        assert!(text.contains("\nk9: true\n"), "{text}");
        assert!(text.contains("\nk0: Unknown\n"), "{text}");
    }

    #[test]
    fn strtoll_matches_the_c_runtime() {
        // the C++ used strtoll; check our reading against the one the C runtime has
        for text in [
            &b"0"[..],
            b"12",
            b"-7",
            b"+5",
            b"010",
            b"0x1F",
            b"0X1f",
            b"0x",
            b"0xZ",
            b"08",
            b"09",
            b"-0x10",
            b" 42",
            b"\t\n 42",
            b"",
            b"-",
            b"+",
            b"- 5",
            b"x",
            b"12x",
            b"0x1g",
            b"4294967295",
            b"4294967296",
            b"-2147483648",
            b"-2147483649",
            b"9223372036854775807",
            b"9223372036854775808",
            b"-9223372036854775808",
            b"-9223372036854775809",
            b"99999999999999999999999",
            b"0777",
            b"0x7fffffffffffffff",
            b"0xffffffffffffffff",
        ] {
            let c_text = terminated(text);
            let mut end: *mut c_char = std::ptr::null_mut();
            // SAFETY: a NUL-terminated string; `end` receives a pointer into it.
            let expected = unsafe { libc::strtoll(c_text.as_ptr().cast(), &mut end, 0) };
            let used = (end as usize) - (c_text.as_ptr() as usize);
            // what PlatConfigGetInt keeps: a whole-string conversion and its value (the C runtimes differ on "0x":
            // glibc stops after the 0, the UCRT reports no conversion; neither is a whole-string conversion)
            let whole_c = (used > 0 && used == text.len()).then_some(expected);
            let ours = strtoll_base0(text).filter(|&(_, bytes, _)| bytes == text.len()).map(|(value, _, _)| value);
            assert_eq!(ours, whole_c, "{text:?}");
        }
    }

    #[test]
    fn integers_read_as_the_game_reads_them() {
        assert_eq!(parse_int(b"1024"), Some(1024));
        assert_eq!(parse_int(b"-7"), Some(-7));
        assert_eq!(parse_int(b"0x10"), Some(16));
        assert_eq!(parse_int(b"010"), Some(8));
        assert_eq!(parse_int(b"true"), Some(1));
        assert_eq!(parse_int(b"FALSE"), Some(0));
        assert_eq!(parse_int(b"on"), None); // YAML 1.2: a text
        assert_eq!(parse_int(b"0xffffffff"), Some(-1)); // the bit pattern
        assert_eq!(parse_int(b"4294967295"), Some(-1));
        assert_eq!(parse_int(b"4294967296"), None);
        assert_eq!(parse_int(b"-2147483648"), Some(i32::MIN));
        assert_eq!(parse_int(b"-2147483649"), None);
        assert_eq!(parse_int(b"12 monkeys"), None);
        assert_eq!(parse_int(b""), None);
        assert_eq!(parse_int(b"99999999999999999999"), None);
    }

    #[test]
    fn valid_keys() {
        assert!(valid_key(b"width"));
        assert!(valid_key(b"a:b"));
        assert!(!valid_key(b""));
        assert!(!valid_key(b"a.b"));
        assert!(!valid_key(b" a"));
        assert!(!valid_key(b"a "));
        assert!(!valid_key(b"a\tb"));
        assert!(!valid_key(b"a: b"));
        assert!(!valid_key(b"a:"));
    }

    fn store_in(dir: &std::path::Path) -> Store {
        Store::load(dir.join("config.yaml").to_str().unwrap().as_bytes().to_vec())
    }

    /// The sequence of tests/platform/plat_test.cpp TestConfig; the file is serde-saphyr's (modernization A5): as the
    /// C++ wrote it but for the `%YAML 1.2` directive and the blank lines between top-level blocks.
    #[test]
    fn writes_nested_blocks_in_first_written_order() {
        let dir = test_dir("config_write");
        let mut store = store_in(&dir);
        assert!(store.set(b"display.resolution", b"width", b"1024".to_vec(), true));
        assert!(store.set(b"display", b"negative", b"-7".to_vec(), true));
        assert!(store.set(b"player", b"path", b"C:\\Games\\Empire Earth \"AoC\"".to_vec(), false));
        assert!(store.set(b"player", b"blank", b" padded\t".to_vec(), false));
        assert!(store.set(b"player", b"empty", Vec::new(), false));
        assert!(store.set(b"player", b"number", b"12".to_vec(), false));
        assert!(store.set(b"player", b"name", b"Unknown".to_vec(), false));
        assert!(store.set(b"audio", b"music", b"true".to_vec(), true));
        assert!(store.set(b"", b"top", b"3".to_vec(), true));
        let written = std::fs::read(dir.join("config.yaml")).unwrap();
        let header = "# Empire Earth AoC settings. The game rewrites this file whenever a setting changes (comments are not kept).\n";
        let expected = format!(
            "{header}%YAML 1.2\n---\ndisplay:\n  resolution:\n    width: 1024\n  negative: -7\nplayer:\n  path: C:\\Games\\Empire Earth \"AoC\"\n  blank: \" padded\\t\"\n  empty: \"\"\n  number: \"12\"\n  name: Unknown\naudio:\n  music: true\ntop: 3\n"
        );
        assert_eq!(String::from_utf8(written).unwrap(), expected);

        assert!(store.delete(b"display", Some(b"negative")));
        assert!(!store.delete(b"display", Some(b"negative")));
        assert!(store.delete(b"player", None));
        assert!(store.delete(b"audio", Some(b"music"))); // an empty block is not written
        assert!(store.get(b"player", b"blank").is_none());
        let written = std::fs::read(dir.join("config.yaml")).unwrap();
        assert_eq!(
            String::from_utf8(written).unwrap(),
            format!("{header}%YAML 1.2\n---\ndisplay:\n  resolution:\n    width: 1024\ntop: 3\n")
        );
        crate::plat_core::test_remove_dir(dir);
    }

    #[test]
    fn an_unchanged_value_does_not_rewrite() {
        let dir = test_dir("config_unchanged");
        let mut store = store_in(&dir);
        assert!(store.set(b"a", b"k", b"v".to_vec(), false));
        let path = dir.join("config.yaml");
        std::fs::remove_file(&path).unwrap();
        assert!(store.set(b"a", b"k", b"v".to_vec(), false)); // no rewrite: the file stays gone
        assert!(!path.exists());
        assert!(store.set(b"a", b"k", b"w".to_vec(), false));
        assert!(path.exists());
        crate::plat_core::test_remove_dir(dir);
    }

    /// A new key whose value happens to equal a fresh node's (empty, not plain) must still be written.
    #[test]
    fn a_new_empty_value_is_written() {
        let dir = test_dir("config_new_empty");
        let mut store = store_in(&dir);
        assert!(store.set(b"a", b"k", Vec::new(), false));
        let written = std::fs::read(dir.join("config.yaml")).unwrap();
        assert!(written.ends_with(b"a:\n  k: \"\"\n"), "{}", String::from_utf8_lossy(&written));
        crate::plat_core::test_remove_dir(dir);
    }

    #[test]
    fn set_rejects_bad_keys_and_bad_block_paths() {
        let dir = test_dir("config_bad");
        let mut store = store_in(&dir);
        assert!(!store.set(b"a..b", b"k", b"v".to_vec(), false));
        assert!(!store.set(b".a", b"k", b"v".to_vec(), false));
        assert!(!store.set(b"a", b"bad.key", b"v".to_vec(), false));
        assert!(!dir.join("config.yaml").exists());
        crate::plat_core::test_remove_dir(dir);
    }

    #[test]
    fn set_replaces_a_block_with_a_value_and_paths_through_values() {
        let dir = test_dir("config_replace");
        let mut store = store_in(&dir);
        assert!(store.set(b"a", b"b", b"1".to_vec(), true));
        assert!(store.set(b"", b"a", b"5".to_vec(), true)); // the block "a" becomes a value
        assert_eq!(store.get(b"", b"a").unwrap(), b"5");
        assert!(store.get(b"a", b"b").is_none());
        assert!(store.set(b"a.c", b"d", b"7".to_vec(), true)); // the value "a" becomes a block again
        assert_eq!(store.get(b"a.c", b"d").unwrap(), b"7");
        crate::plat_core::test_remove_dir(dir);
    }

    /// A reader holding config.yaml without delete sharing (as a scanner does) delays a set's replace or makes it write in
    /// place; it never fails it
    /// (won_regkey_test failed its sets under load before the retry).
    #[cfg(windows)]
    #[test]
    fn a_set_waits_for_a_reader_that_holds_the_file() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = test_dir("config_held");
        let path = dir.join("config.yaml");
        std::fs::write(
            &path, b"a: 1
",
        )
        .unwrap();
        let mut store = store_in(&dir);
        // FILE_SHARE_READ | FILE_SHARE_WRITE, no FILE_SHARE_DELETE: MoveFileEx cannot replace it while it is open
        let held = std::fs::OpenOptions::new().read(true).share_mode(0x1 | 0x2).open(&path).unwrap();
        let release = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(800)); // past the replace's retries: in place
            drop(held);
        });
        assert!(store.set(b"", b"b", b"2".to_vec(), true));
        release.join().unwrap();
        let mut again = store_in(&dir);
        assert_eq!(again.get(b"", b"b").unwrap(), b"2");
        assert_eq!(again.get(b"", b"a").unwrap(), b"1");
        crate::plat_core::test_remove_dir(dir);
    }

    #[test]
    fn a_file_round_trips_through_load_and_save() {
        let dir = test_dir("config_roundtrip");
        let path = dir.join("config.yaml");
        std::fs::write(&path, HAND_WRITTEN).unwrap();
        let mut store = store_in(&dir);
        assert!(store.set(b"", b"new", b"1".to_vec(), true));
        let again = store_in(&dir);
        // the same values (a number that is not decimal, 0x10, is written quoted: it reads back as a text)
        fn texts(n: &Node, out: &mut Vec<(Vec<u8>, bool, Vec<u8>)>) {
            for c in &n.children {
                out.push((c.name.clone(), c.block, c.text.clone()));
                texts(c, out);
            }
        }
        let (mut want, mut got) = (Vec::new(), Vec::new());
        let mut root = parse(HAND_WRITTEN).unwrap();
        root.child_or_new(b"new").set_value(b"1".to_vec(), true);
        texts(&root, &mut want);
        texts(&again.root, &mut got);
        assert_eq!(got, want);
        assert!(!again.unreadable);
        crate::plat_core::test_remove_dir(dir);
    }

    /// Every block and key of the settings (docs/DATA_FORMATS.md 2.1a), hand-written: read, written and read again,
    /// the same values.
    const EVERY_SETTING: &str = r#"player:
  name: Pat O'Brien
  computer_difficulty: 2
display:
  screen: 0
  window_mode: 1
  resolution:
    width: 1920
    height: 1080
  ui_scale: 0
  render_resolution: 75
  frame_rate_limit: -1
  brightness: 100
graphics:
  texture_resolution: 4
  texture_filtering: 2
  trilinear_filter: true
  mip_levels_to_drop:
    textures: 0
    terrain: 1
  model_detail: 2
  effect_detail: 1
  unit_lighting: true
  animation_smoothing: false
  shadows: true
  clouds: false
  battlefield_ambients: true
  show_blood: false
audio:
  device: ""
  master_volume: 80
  sound_volume: 70
  music:
    enabled: false
    volume: 50
  reverb: true
  ambient_sounds: true
  max_sounds: 100
  mute_in_background: true
input:
  mouse_sensitivity: 50
  right_hand_mouse: true
  scroll:
    side_speed: 60
    grab_speed: 40
camera:
  maximum_zoom_out: 300
  zoom_style: 1
  zoom_lock: false
autosave:
  interval_ms: 300000
  count: 3
network:
  host_game_name: "Pat's game: 2v2 # no rush"
  adapter: 0
  pt_rate:
    min: 40
    max: 200
    tuning_threshold: 10
  ct_send_interval:
    max: 500
    step_down: 20
    step_up: 10
screenshots:
  jpg: false
  end_game: true
debug:
  game_log: true
  oos_handling: 0
recent:
  game_file: C:\Users\Pat\Saved Games\my game.eeg
  scenario_file: 'C:\Scenarios\café.scn'
  quick_save: ""
  auto_save: autosave1
  post_game_stats_page: 3
game_options:
  map:
    size: 2
    type: 0
  starting_resources: 1
  epochs:
    start: 1
    end: 15
  unit_limit: 1200
  wonders_for_victory: 3
  variant: 0
  difficulty: 2
  speed: 3
  record_game: false
  reveal_map: true
  allow_custom_civs: true
  lock_teams: false
  lock_speed: false
  cheat_codes: false
  victory_allowed: true
"#;

    fn values(n: &Node, path: &str, out: &mut Vec<(String, Vec<u8>)>) {
        for c in &n.children {
            let name = format!("{path}.{}", String::from_utf8_lossy(&c.name));
            if c.block {
                values(c, &name, out);
            } else {
                out.push((name, c.text.clone()));
            }
        }
    }

    #[test]
    fn every_setting_round_trips() {
        let first = parse(EVERY_SETTING.as_bytes()).unwrap();
        let (mut want, mut got) = (Vec::new(), Vec::new());
        values(&first, "", &mut want);
        assert_eq!(want.len(), 75);
        let file = render(&first);
        let again = parse(&file).unwrap();
        values(&again, "", &mut got);
        assert_eq!(got, want);
        assert_eq!(render(&again), file); // and the file is stable
        let mut first = first;
        assert_eq!(first.find_value(b"network", b"host_game_name").unwrap().text, b"Pat's game: 2v2 # no rush");
        assert_eq!(first.find_value(b"recent", b"scenario_file").unwrap().text, r"C:\Scenarios\café.scn".as_bytes());
        assert_eq!(parse_int(&first.find_value(b"display", b"frame_rate_limit").unwrap().text), Some(-1));
    }

    /// A file the hand-written writer made (before modernization A5): the same values.
    #[test]
    fn a_file_the_old_writer_made_reads_the_same() {
        let old = r#"# Empire Earth AoC settings. The game rewrites this file whenever a setting changes (comments are not kept).
display:
  resolution:
    width: 1024
  negative: -7

player:
  path: C:\Games\Empire Earth "AoC"
  blank: " padded\t"
  empty: ""
  number: "12"
  name: Unknown

audio:
  music: true
top: 3
"#;
        let mut root = parse(old.as_bytes()).unwrap();
        assert_eq!(value(&mut root, b"display.resolution", b"width").unwrap(), b"1024");
        assert_eq!(value(&mut root, b"player", b"path").unwrap(), br#"C:\Games\Empire Earth "AoC""#);
        assert_eq!(value(&mut root, b"player", b"blank").unwrap(), b" padded\t");
        assert_eq!(value(&mut root, b"player", b"number").unwrap(), b"12");
        assert_eq!(value(&mut root, b"audio", b"music").unwrap(), b"true");
        let (mut want, mut got) = (Vec::new(), Vec::new());
        values(&root, "", &mut want);
        values(&parse(&render(&root)).unwrap(), "", &mut got);
        assert_eq!(got, want);
    }

    /// A file that is not YAML: no settings are read from it, and it is kept as "<file>.bad" when the game first
    /// rewrites it.
    #[test]
    fn a_file_that_is_not_yaml_is_kept_aside() {
        let dir = test_dir("config_bad_file");
        let path = dir.join("config.yaml");
        std::fs::write(&path, b"a: 1\na: 2\n").unwrap();
        let mut store = store_in(&dir);
        assert!(store.get(b"", b"a").is_none());
        assert!(store.set(b"", b"b", b"2".to_vec(), true));
        assert_eq!(std::fs::read(dir.join("config.yaml.bad")).unwrap(), b"a: 1\na: 2\n");
        let mut again = store_in(&dir);
        assert_eq!(again.get(b"", b"b").unwrap(), b"2");
        crate::plat_core::test_remove_dir(dir);
    }

    /// The documents of the deleted C++'s golden (src/Platform/Common/PlatConfig.cpp), read and written again since
    /// the move to serde-saphyr (modernization A5): the file the game writes, or the line of the error.
    #[test]
    fn golden_documents() {
        let golden = include_str!("golden_config.txt");
        let mut cases = 0;
        let mut regen = String::new();
        for case in golden.split("\n@@\n").filter(|c| !c.trim().is_empty()) {
            let (input, output) = case.split_once("\n=>\n").expect("a golden case");
            let got = match parse(&decode(input)) {
                Ok(root) => hex(&render(&root)),
                Err(e) => format!("error: line {}", e.line),
            };
            regen += &format!("{input}\n=>\n{got}\n@@\n");
            if std::env::var_os("EE_CONFIG_GOLDEN_REGEN").is_none() {
                assert_eq!(got, output.trim(), "case: {input}");
            }
            cases += 1;
        }
        if let Some(out) = std::env::var_os("EE_CONFIG_GOLDEN_REGEN") {
            std::fs::write(out, regen).unwrap();
        }
        assert!(cases >= 20, "{cases} golden cases");
    }

    /// The golden file's input: `\xHH` escapes for any byte, everything else itself.
    fn decode(text: &str) -> Vec<u8> {
        let bytes = text.trim_end_matches('\n').as_bytes();
        let mut out = Vec::new();
        let mut i = 0;
        while i < bytes.len() {
            if bytes[i] == b'\\' && bytes.get(i + 1) == Some(&b'x') {
                let digit = |c: u8| (c as char).to_digit(16).unwrap() as u8;
                out.push(digit(bytes[i + 2]) * 16 + digit(bytes[i + 3]));
                i += 4;
            } else {
                out.push(bytes[i]);
                i += 1;
            }
        }
        out
    }

    fn hex(data: &[u8]) -> String {
        data.iter().map(|b| format!("{b:02x}")).collect()
    }

    /// The exported functions' whole flow, through EE_CONFIG (tests/platform runs the same against the C API).
    #[test]
    fn c_api_uses_ee_config_and_get_path() {
        let _guard = test_globals();
        let dir = test_dir("config_api");
        let path = dir.join("api.yaml");
        std::fs::write(&path, b"a:\n  b: 7\n").unwrap();
        test_set_env("EE_CONFIG", path.to_str().unwrap());
        // SAFETY: valid NUL-terminated strings and buffers below.
        unsafe {
            *STORE.lock().unwrap() = None;
            let mut out = [0 as c_char; 260];

            let mut number = 0;
            assert_eq!(PlatConfigGetInt(c"A".as_ptr(), c"B".as_ptr(), &mut number), 1);
            assert_eq!(number, 7);
            assert_eq!(PlatConfigGetString(c"a".as_ptr(), c"b".as_ptr(), out.as_mut_ptr(), 2), 1);
            assert_eq!(PlatConfigGetString(c"a".as_ptr(), c"b".as_ptr(), out.as_mut_ptr(), 1), 0); // too small
            assert_eq!(PlatConfigGetString(c"a".as_ptr(), std::ptr::null(), out.as_mut_ptr(), 10), 0);
            assert_eq!(PlatConfigGetString(std::ptr::null(), c"a".as_ptr(), out.as_mut_ptr(), 10), 0); // a block

            assert_eq!(PlatConfigSetBool(c"x".as_ptr(), c"on".as_ptr(), 1), 1);
            assert_eq!(PlatConfigGetInt(c"x".as_ptr(), c"on".as_ptr(), &mut number), 1);
            assert_eq!(number, 1);
            assert_eq!(PlatConfigSetInt(std::ptr::null(), c"n".as_ptr(), -3), 1);
            assert_eq!(PlatConfigGetInt(c"".as_ptr(), c"N".as_ptr(), &mut number), 1);
            assert_eq!(number, -3);
            assert_eq!(PlatConfigSetString(c"x".as_ptr(), c"s".as_ptr(), c"".as_ptr()), 1);
            assert_eq!(PlatConfigDelete(c"x".as_ptr(), std::ptr::null()), 1);
            assert_eq!(PlatConfigDelete(c"x".as_ptr(), std::ptr::null()), 0);
            assert_eq!(PlatConfigDelete(std::ptr::null(), std::ptr::null()), 0);
            *STORE.lock().unwrap() = None;
        }
        test_set_env("EE_CONFIG", "");
        crate::plat_core::test_remove_dir(dir);
    }
}
