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
#[path = "config_tests.rs"]
mod tests;
