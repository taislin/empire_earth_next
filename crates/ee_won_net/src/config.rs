//! WON's `ConfigParser` (WONConfig/ConfigParser.cpp, ConfigToken.cpp): the reader of the lobby's .cfg files. Its
//! characters (pushback first, 16-bit units in a UTF-16 file, CR LF and a lone CR read as LF, each newline counted
//! in the parser's line and the process-wide line count), comments (`#`, `//`, `/* */`), tokens (narrow and wide,
//! a key's value to the end of its line, skipped), `$name$` expansion, the define scopes and the group defines with
//! their saved states, and the open's UTF-16 sniff are here. The C++ `ConfigParser` keeps the file reader (whose
//! core is `file.rs`), the line number and the Unicode flag, the parent link,
//! the file names, the error and warning texts and their formatting.
//!
//! - The pushback is 16-bit units, as `std::wstring` on Windows: a pushed-back character is truncated to 16 bits
//!   and read back zero-extended (on POSIX the original kept a 32-bit `wchar_t`; a sign-extended byte such as
//!   0xe9 now reads back as 0xffe9 there too).
//! - The character classes are the C runtime's (`isspace` of any value below 256, the define names' `toupper` of
//!   each signed `char`), so the game's locale keeps its say (`ffi_parse::CrtCtype`).

use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicI32, Ordering};

use crate::file::{EeWonFileReader, WON_FILE_OK};
use crate::parser::Ctype;
use crate::text;

/// `ConfigParser::mLineCount`: every newline read by any parser, uncounted when pushed back.
static LINE_COUNT: AtomicI32 = AtomicI32::new(0);

/// Where a parser reads from: its file reader's bytes.
pub trait Source {
    fn try_read_byte(&mut self) -> i32;
    fn end_of_file(&self) -> bool;
    fn is_open(&self) -> bool;
}

impl Source for EeWonFileReader {
    fn try_read_byte(&mut self) -> i32 {
        EeWonFileReader::try_read_byte(self)
    }
    fn end_of_file(&self) -> bool {
        EeWonFileReader::end_of_file(self)
    }
    fn is_open(&self) -> bool {
        EeWonFileReader::is_open(self)
    }
}

/// A parser's members the C++ keeps: the reader, the line number and the Unicode flag.
pub struct Io<'a, S: Source> {
    pub source: &'a mut S,
    pub line: &'a mut i32,
    pub unicode: bool,
}

/// A saved parser position (`ConfigParserState`): the file position, the file, the line and the pushback.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedState {
    pub pos: i32,
    pub path: Vec<u8>,
    pub line: i32,
    pub back: Vec<u16>,
}

#[derive(Default)]
struct Scope {
    defines: Vec<(Vec<u8>, Vec<u8>)>,
    groups: Vec<(Vec<u8>, SavedState)>,
}

/// What a define or group define insertion warns about (the root parser's `AddWarning`, except a group define's
/// spaces, which the parser that was asked warns about).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(i32)]
pub enum DefineResult {
    Ok = 0,
    /// "Not allowed to have spaces in define names."
    Spaces = 1,
    /// "Redefintion of " + the name (the original's spelling)
    Redefinition = 2,
}

/// A token read's end: no token, a token, or one of the three errors `SetError` reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TokenResult {
    False,
    True,
    /// "Expecting end quote"
    EndQuote,
    /// "Expecting closing '$'"
    ClosingDollar,
    /// "Define not found: " + the name
    DefineNotFound(Vec<u8>),
}

/// `StringCompareNoCase`: each signed `char` through `toupper`, then the lengths.
fn compare_no_case(a: &[u8], b: &[u8], ct: &impl Ctype) -> std::cmp::Ordering {
    for (x, y) in a.iter().zip(b) {
        let (x, y) = (ct.to_upper(*x as i8 as i32), ct.to_upper(*y as i8 as i32));
        if x != y {
            return x.cmp(&y);
        }
    }
    a.len().cmp(&b.len())
}

/// The parser's own state: the pushback and the define stack (an empty scope is `None`, as the original's NULL).
#[derive(Default)]
pub struct Lexer {
    back: Vec<u16>,
    stack: Vec<Option<Scope>>,
}

impl Lexer {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn back(&self) -> &[u16] {
        &self.back
    }

    pub fn set_back(&mut self, back: &[u16]) {
        self.back = back.to_vec();
    }

    /// `Reset`'s part: the define stack and the pushback emptied.
    pub fn reset(&mut self) {
        self.stack.clear();
        self.back.clear();
    }

    pub fn end_of_file<S: Source>(&self, io: &Io<S>) -> bool {
        io.source.end_of_file() && self.back.is_empty()
    }

    pub fn get_char<S: Source>(&mut self, io: &mut Io<S>) -> i32 {
        let ch = match self.back.pop() {
            Some(u) => u as i32,
            None if io.unicode => {
                let low = io.source.try_read_byte();
                low | (io.source.try_read_byte() << 8)
            }
            None => io.source.try_read_byte(),
        };
        if ch == 0x0d {
            let next = self.get_char(io);
            if next != 0x0a {
                self.unget_char(io, next);
                LINE_COUNT.fetch_add(1, Ordering::Relaxed);
                *io.line += 1;
            }
            return 0x0a;
        }
        if ch == 0x0a {
            LINE_COUNT.fetch_add(1, Ordering::Relaxed);
            *io.line += 1;
        }
        ch
    }

    /// The next character without consuming it; -1 at the end or with no file open (even with characters pushed
    /// back).
    pub fn peek_char<S: Source>(&mut self, io: &mut Io<S>) -> i32 {
        if io.source.is_open() && !self.end_of_file(io) {
            let ch = self.get_char(io);
            self.unget_char(io, ch);
            return ch;
        }
        -1
    }

    pub fn unget_char<S: Source>(&mut self, io: &mut Io<S>, ch: i32) {
        if ch == -1 {
            return;
        }
        if ch == 0x0a {
            *io.line -= 1;
            LINE_COUNT.fetch_sub(1, Ordering::Relaxed);
        }
        self.back.push(ch as u16);
    }

    /// Pushes a narrow string back (each `char` sign-extended) so that it reads again in order.
    pub fn unget_narrow<S: Source>(&mut self, io: &mut Io<S>, s: &[u8]) {
        for b in s.iter().rev() {
            self.unget_char(io, *b as i8 as i32);
        }
    }

    /// Pushes `wchar_t` values back (as the C++ holds them: a 16-bit unit, or a 32-bit value on POSIX).
    pub fn unget_wide<S: Source>(&mut self, io: &mut Io<S>, s: &[u32]) {
        for u in s.iter().rev() {
            self.unget_char(io, *u as i32);
        }
    }

    pub fn skip_whitespace<S: Source>(&mut self, io: &mut Io<S>, ct: &impl Ctype) {
        while !self.end_of_file(io) {
            let ch = self.get_char(io);
            if (ch as u32) < 256 && ct.is_space(ch) {
                continue;
            }
            if ch == b'#' as i32 {
                self.skip_line(io);
                continue;
            }
            if ch == b'/' as i32 {
                let next = self.get_char(io);
                if next == b'/' as i32 {
                    self.skip_line(io);
                    continue;
                }
                if next == b'*' as i32 {
                    self.skip_block_comment(io);
                    continue;
                }
                self.unget_char(io, next);
            }
            self.unget_char(io, ch);
            return;
        }
    }

    pub fn skip_line<S: Source>(&mut self, io: &mut Io<S>) {
        while !self.end_of_file(io) {
            if self.get_char(io) == 0x0a {
                return;
            }
        }
    }

    pub fn skip_block_comment<S: Source>(&mut self, io: &mut Io<S>) {
        let mut star = false;
        while !self.end_of_file(io) {
            let ch = self.get_char(io);
            if star && ch == b'/' as i32 {
                return;
            }
            star = ch == b'*' as i32;
        }
    }

    // ---- defines (on the root parser: the C++ walks the parents)

    pub fn push_scope(&mut self) {
        self.stack.push(None);
    }

    pub fn pop_scope(&mut self) {
        self.stack.pop();
    }

    fn top_scope(&mut self) -> &mut Scope {
        if self.stack.is_empty() {
            self.stack.push(Some(Scope::default()));
        }
        self.stack.last_mut().unwrap().get_or_insert_with(Scope::default)
    }

    /// `AddDefine`: into the innermost scope; `redefine` replaces the value (the first spelling of the name stays).
    pub fn add_define(&mut self, name: &[u8], value: &[u8], redefine: bool, ct: &impl Ctype) -> DefineResult {
        if name.contains(&b' ') {
            return DefineResult::Spaces;
        }
        let scope = self.top_scope();
        match scope.defines.iter_mut().find(|(n, _)| compare_no_case(n, name, ct).is_eq()) {
            Some((_, v)) if redefine => {
                *v = value.to_vec();
                DefineResult::Ok
            }
            Some(_) => DefineResult::Redefinition,
            None => {
                scope.defines.push((name.to_vec(), value.to_vec()));
                DefineResult::Ok
            }
        }
    }

    /// `GetDefine`: from the innermost scope outwards.
    pub fn get_define(&self, name: &[u8], ct: &impl Ctype) -> Option<&[u8]> {
        self.stack.iter().rev().flatten().find_map(|scope| {
            scope.defines.iter().find(|(n, _)| compare_no_case(n, name, ct).is_eq()).map(|(_, v)| v.as_slice())
        })
    }

    /// `AddGroupDefine`'s insertion: the state is the asking parser's (or the caller's).
    pub fn add_group(&mut self, name: &[u8], state: &SavedState, ct: &impl Ctype) -> DefineResult {
        if name.contains(&b' ') {
            return DefineResult::Spaces;
        }
        let scope = self.top_scope();
        if scope.groups.iter().any(|(n, _)| compare_no_case(n, name, ct).is_eq()) {
            return DefineResult::Redefinition;
        }
        scope.groups.push((name.to_vec(), state.clone()));
        DefineResult::Ok
    }

    pub fn get_group(&self, name: &[u8], ct: &impl Ctype) -> Option<&SavedState> {
        self.stack
            .iter()
            .rev()
            .flatten()
            .find_map(|scope| scope.groups.iter().find(|(n, _)| compare_no_case(n, name, ct).is_eq()).map(|(_, s)| s))
    }
}

/// A token being read: narrow `char`s or `wchar_t` values (`wchar_size` 2 or 4 for a define's text).
pub enum Token<'a> {
    Narrow(&'a mut Vec<u8>),
    Wide(&'a mut Vec<u32>, u32),
}

impl Token<'_> {
    fn clear(&mut self) {
        match self {
            Token::Narrow(t) => t.clear(),
            Token::Wide(t, _) => t.clear(),
        }
    }
    fn is_empty(&self) -> bool {
        match self {
            Token::Narrow(t) => t.is_empty(),
            Token::Wide(t, _) => t.is_empty(),
        }
    }
    fn push(&mut self, ch: i32) {
        match self {
            Token::Narrow(t) => t.push(ch as u8),
            Token::Wide(t, _) => t.push(ch as u16 as u32),
        }
    }
    /// A define's value: its bytes, or `StringToWString` of them (up to a NUL).
    fn push_value(&mut self, value: &[u8]) {
        match self {
            Token::Narrow(t) => t.extend_from_slice(value),
            Token::Wide(t, size) => {
                let end = value.iter().position(|&b| b == 0).unwrap_or(value.len());
                if *size == 2 {
                    t.extend(text::utf16_from_game(&value[..end]).into_iter().map(u32::from));
                } else {
                    t.extend(text::utf32_from_game(&value[..end]));
                }
            }
        }
    }
}

/// `ReadToken`: the next token, or with `to_end_line` the rest of the line (whitespace runs as one space, a
/// backslash before the newline joins the next line), up to `;`, `#`, a comment or an unquoted `}` (a lone `}` is
/// a token); quotes stay in the token. `$name$` expands to the define's value (from `root`'s scopes, or this
/// parser's when `root` is `None`), except after an escape inside quotes; `skip` reads without keeping or
/// expanding. True for a token (always, when skipping).
pub fn read_token<S: Source>(
    lexer: &mut Lexer,
    io: &mut Io<S>,
    ct: &impl Ctype,
    root: Option<&Lexer>,
    token: &mut Token,
    to_end_line: bool,
    skip: bool,
) -> TokenResult {
    if lexer.end_of_file(io) {
        return TokenResult::False;
    }
    token.clear();
    let mut line = *io.line;
    lexer.skip_whitespace(io, ct);
    if to_end_line && line != *io.line {
        return TokenResult::True;
    }
    let space = |c: i32| (c as u32) < 256 && ct.is_space(c);
    let mut quoted = false;
    let mut escaped = false;
    let mut ch = 0i32;
    while !lexer.end_of_file(io) {
        escaped = ch == b'\\' as i32 && !escaped;
        ch = lexer.get_char(io);
        if ch == -1 {
            break;
        }
        if space(ch) {
            if !quoted {
                if !to_end_line || (ch == 0x0a && !escaped) {
                    lexer.unget_char(io, ch);
                    break;
                }
                if !skip {
                    token.push(b' ' as i32);
                }
                line = *io.line;
                lexer.skip_whitespace(io, ct);
                if line != *io.line {
                    break;
                }
                continue;
            }
            if ch == 0x0a {
                return TokenResult::EndQuote;
            }
        } else if ch == b'}' as i32 {
            if !quoted {
                if token.is_empty() && !skip {
                    token.push(b'}' as i32);
                } else {
                    lexer.unget_char(io, ch);
                }
                break;
            }
        } else if ch == b';' as i32 {
            if !quoted {
                break;
            }
        } else if ch == b'/' as i32 {
            if !quoted {
                let next = lexer.peek_char(io);
                if next == b'*' as i32 || next == b'/' as i32 {
                    lexer.unget_char(io, ch);
                    break;
                }
            }
        } else if ch == b'#' as i32 {
            if !quoted {
                lexer.unget_char(io, ch);
                break;
            }
        } else if ch == b'"' as i32 {
            if quoted {
                if !escaped {
                    quoted = false;
                }
            } else {
                quoted = true;
            }
        } else if ch == b'\\' as i32 {
            let next = lexer.get_char(io);
            if next == 0x0a {
                continue;
            }
            lexer.unget_char(io, next);
        } else if ch == b'$' as i32 {
            if skip {
                continue;
            }
            if !quoted || !escaped {
                let mut name = Vec::new();
                while !lexer.end_of_file(io) {
                    let next = lexer.get_char(io);
                    if space(next) {
                        return TokenResult::ClosingDollar;
                    }
                    if next == b'$' as i32 {
                        break;
                    }
                    name.push(next as u8);
                }
                let value = match root {
                    Some(r) => r.get_define(&name, ct),
                    None => lexer.get_define(&name, ct),
                };
                match value {
                    Some(v) => {
                        let v = v.to_vec();
                        token.push_value(&v);
                    }
                    None => return TokenResult::DefineNotFound(name),
                }
                continue;
            }
        }
        if !skip {
            token.push(ch);
        }
    }
    if skip || !token.is_empty() {
        TokenResult::True
    } else {
        TokenResult::False
    }
}

/// `OpenFile`'s part after the names: opens the file as text, and when it starts FF FE ?? 00 reopens it binary past
/// the two bytes (a UTF-16 file); then reads it into memory. The status is the reader's (an exception in C++).
pub fn open_file(reader: &mut EeWonFileReader, unicode: &mut bool, path: &CStr) -> (bool, i32) {
    reader.open_text_path(path);
    if reader.is_open() {
        let first = reader.try_read_byte();
        let second = reader.try_read_byte();
        reader.try_read_byte();
        let fourth = reader.try_read_byte();
        if first == 0xff && second == 0xfe && fourth == 0 {
            reader.open_path(path);
            let status = reader.skip(2);
            if status != WON_FILE_OK {
                return (reader.is_open(), status);
            }
            *unicode = true;
        } else {
            reader.rewind();
        }
    }
    let status = reader.read_into_memory();
    (reader.is_open(), status)
}

// ---- process-wide line counter & saved state C ABI types

pub fn ee_won_config_line_count() -> i32 {
    LINE_COUNT.load(Ordering::Relaxed)
}

pub fn ee_won_config_reset_line_count() {
    LINE_COUNT.store(0, Ordering::Relaxed)
}

/// A saved state across the C ABI: the file position, name and line, and the pushback's units.
pub struct EeWonConfigState {
    pub pos: i32,
    pub path: *const u8,
    pub path_len: usize,
    pub line: i32,
    pub back: *const u16,
    pub back_len: usize,
}

/// Receives a saved state; valid only during the call.
pub type EeWonConfigStateSink = unsafe extern "C" fn(context: *mut c_void, state: *const EeWonConfigState);

#[cfg(test)]
#[path = "config_golden.rs"]
pub(crate) mod config_golden;
