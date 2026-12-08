//! WONMisc's FTP (`src/Empire Earth/WONAPI/WONMisc/FTPGetOp.cpp`): the URL's host, user, password and path, the
//! remote path's directory and file, the reply's status and its rules, the commands, the passive reply's address
//! and the reply's step through the login, directory, type, passive, restart and retrieve states.
//!
//! `FTPGetOp` is ftpop.rs's op on the Rust op base (round 9), which calls these directly; the C ABI below serves
//! `tests/won/won_ftp_msg.h`, the original's statements the drivers keep. Reached by nothing in the game (the WON
//! patch servers are gone).

/// The bytes of a C string: up to the first NUL.
pub(crate) fn c_str(s: &[u8]) -> &[u8] {
    match s.iter().position(|&c| c == 0) {
        Some(n) => &s[..n],
        None => s,
    }
}

/// `sscanf`'s `%d` at `i`: white space, optional sign, at least one decimal digit.
fn scan_int(s: &[u8], mut i: usize) -> Option<(i32, usize)> {
    while i < s.len() && (s[i] == b' ' || (9..=13).contains(&s[i])) {
        i += 1;
    }
    let mut negative = false;
    if i < s.len() && (s[i] == b'+' || s[i] == b'-') {
        negative = s[i] == b'-';
        i += 1;
    }
    let start = i;
    let mut v: Option<u64> = Some(0);
    while let Some(d) = s.get(i).and_then(|&c| (c as char).to_digit(10)) {
        v = v.and_then(|acc| acc.checked_mul(10)).and_then(|acc| acc.checked_add(u64::from(d)));
        i += 1;
    }
    if i == start {
        return None;
    }
    let signed: i64 = match (v, negative) {
        (Some(m), false) if m <= i64::MAX as u64 => m as i64,
        (_, false) => i64::MAX,
        (Some(m), true) if m <= 1u64 << 63 => (m as i64).wrapping_neg(),
        (_, true) => i64::MIN,
    };
    Some((signed as i32, i))
}

fn find(s: &[u8], what: &[u8]) -> Option<usize> {
    s.windows(what.len()).position(|w| w == what)
}

/// The URL's parts (ranges in the URL; `None`: not set).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct UrlParts {
    pub user: Option<(usize, usize)>,
    pub password: Option<(usize, usize)>,
    pub host: (usize, usize),
    /// the remote path (after the host's '/')
    pub path: Option<(usize, usize)>,
}

/// `FTPGetOp(url, extract)`: the scheme dropped, then (when asked) a user name before the first ':' and a
/// password before the last '@' up to the first '/' of the rest, then the host up to the next '/'.
pub fn url(s: &[u8], extract: bool) -> UrlParts {
    let mut p = UrlParts::default();
    let mut at = find(s, b"://").map_or(0, |n| n + 3);
    if extract {
        let (user, password, rest) = credentials(s, at);
        p.user = user;
        p.password = password;
        at = rest;
    }
    let rest = &s[at..];
    match rest.iter().position(|&c| c == b'/') {
        None => p.host = (at, s.len()),
        Some(n) => {
            p.host = (at, at + n);
            p.path = Some((at + n + 1, s.len()));
        }
    }
    p
}

/// `ExtractUserNameAndPasswordFromURL` on `s[at..]`: a user name before the first ':', then a password before the
/// last '@' up to the first '/' of the rest; the user's and password's ranges and where the rest starts.
#[allow(clippy::type_complexity)]
pub fn credentials(s: &[u8], mut at: usize) -> (Option<(usize, usize)>, Option<(usize, usize)>, usize) {
    let mut user = None;
    let mut password = None;
    if let Some(n) = s[at..].iter().position(|&c| c == b':') {
        user = Some((at, at + n));
        at += n + 1;
    }
    let rest = &s[at..];
    // rfind('@', slash): up to and including the slash's position (all of it without one)
    let limit = rest.iter().position(|&c| c == b'/').map_or(rest.len(), |n| n + 1);
    if let Some(n) = rest[..limit].iter().rposition(|&c| c == b'@') {
        password = Some((at, at + n));
        at += n + 1;
    }
    (user, password, at)
}

/// `SetRemotePath`: the directory before the last '/' and the file after it (no '/': no directory).
pub fn remote_path(path: &[u8]) -> (&[u8], &[u8]) {
    match path.iter().rposition(|&c| c == b'/') {
        None => (&[], path),
        Some(n) => (&path[..n], &path[n + 1..]),
    }
}

/// `WS_FTP_InvalidResponse`, `WS_FTP_StatusError`, `WS_FTP_InvalidPasvResponse`.
pub const EE_WON_FTP_INVALID_RESPONSE: i32 = 100089;
pub const EE_WON_FTP_STATUS_ERROR: i32 = 100090;
pub const EE_WON_FTP_INVALID_PASV: i32 = 100091;

/// `ExtractStatus`: the status scanned (`None`: the op finishes with `WS_FTP_InvalidResponse`) and whether it
/// is one the transfer goes on with (2xx, 331, 125, 150, 350, 504; else `WS_FTP_StatusError`).
pub fn status(line: &[u8]) -> Option<(i32, bool)> {
    let (v, _) = scan_int(c_str(line), 0)?;
    Some((v, (200..300).contains(&v) || matches!(v, 331 | 125 | 150 | 350 | 504)))
}

/// The request states (`RequestState`).
pub const EE_WON_FTP_START: i32 = 0;
pub const EE_WON_FTP_USER: i32 = 1;
pub const EE_WON_FTP_PASSWORD: i32 = 2;
pub const EE_WON_FTP_CHANGE_DIR: i32 = 3;
pub const EE_WON_FTP_CHANGE_TYPE: i32 = 4;
pub const EE_WON_FTP_PASSIVE: i32 = 5;
pub const EE_WON_FTP_RESTART: i32 = 6;
pub const EE_WON_FTP_RETRIEVE: i32 = 7;

/// What `SendRequest` sends in a state.
pub struct Command<'a> {
    pub user: &'a [u8],
    pub password: &'a [u8],
    pub directory: &'a [u8],
    pub file: &'a [u8],
    pub binary: bool,
    pub local_size: u32,
}

/// `SendRequest`'s line (CR LF ended; an unknown state sends only the CR LF).
pub fn command(state: i32, c: &Command) -> Vec<u8> {
    let mut r = Vec::new();
    match state {
        EE_WON_FTP_USER => {
            r.extend_from_slice(b"USER ");
            r.extend_from_slice(c.user);
        }
        EE_WON_FTP_PASSWORD => {
            r.extend_from_slice(b"PASS ");
            r.extend_from_slice(c.password);
        }
        EE_WON_FTP_CHANGE_DIR => {
            r.extend_from_slice(b"CWD ");
            r.extend_from_slice(c.directory);
        }
        EE_WON_FTP_CHANGE_TYPE => r.extend_from_slice(if c.binary { b"TYPE I" } else { b"TYPE A" }),
        EE_WON_FTP_PASSIVE => r.extend_from_slice(b"PASV"),
        // sprintf("REST %d") of the DWORD size
        EE_WON_FTP_RESTART => r.extend_from_slice(format!("REST {}", c.local_size as i32).as_bytes()),
        EE_WON_FTP_RETRIEVE => {
            r.extend_from_slice(b"RETR ");
            r.extend_from_slice(c.file);
        }
        _ => {}
    }
    r.extend_from_slice(b"\r\n");
    r
}

/// `ParsePasv`: `sscanf(from '(', "(%d,%d,%d,%d,%d,%d)")`: the host (the four numbers' bytes, high first) and
/// the port; `None` when there is no '(' or fewer than six numbers.
pub fn pasv(line: &[u8]) -> Option<(u32, u16)> {
    let s = c_str(line);
    let mut i = s.iter().position(|&c| c == b'(')? + 1;
    let mut n = [0i32; 6];
    for (k, v) in n.iter_mut().enumerate() {
        if k > 0 {
            if s.get(i) != Some(&b',') {
                return None;
            }
            i += 1;
        }
        let (x, end) = scan_int(s, i)?;
        *v = x;
        i = end;
    }
    let host =
        (n[0] as u32).wrapping_shl(24) | (n[1] as u32).wrapping_shl(16) | (n[2] as u32).wrapping_shl(8) | n[3] as u32;
    let port = ((n[4] as u32).wrapping_shl(8) | n[5] as u32) as u16;
    Some((host, port))
}

/// What `HandleReply` does with a line.
pub const EE_WON_FTP_MORE: i32 = 0;
/// finish with `status`
pub const EE_WON_FTP_FINISH: i32 = 1;
/// send the command of `state`
pub const EE_WON_FTP_SEND: i32 = 2;
/// the passive reply: the data address (`host`, `port`), then the data connection, then the command of `state`
pub const EE_WON_FTP_DATA: i32 = 3;
/// receive the content
pub const EE_WON_FTP_RECV: i32 = 4;
/// return false (an unknown state)
pub const EE_WON_FTP_NONE: i32 = 5;

/// A reply's step.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWonFtpStep {
    pub action: i32,
    /// the status scanned (assigned to `mFTPStatus` when `scanned`)
    pub scanned: bool,
    pub ftp_status: i32,
    pub status: i32,
    /// the new request state (`SEND`, `DATA`)
    pub state: i32,
    /// `mDoResume` turned off (a 504 to the restart)
    pub no_resume: bool,
    pub host: u32,
    pub port: u16,
}

/// `HandleReply` on a line (the reply op succeeded): its step in `state`, with a directory set or not and a
/// resume asked or not.
pub fn reply(line: &[u8], state: i32, has_directory: bool, resume: bool) -> EeWonFtpStep {
    let mut s = EeWonFtpStep { state, ..Default::default() };
    if line.len() >= 4 && line[3] == b'-' {
        s.action = EE_WON_FTP_MORE;
        return s;
    }
    let Some((v, ok)) = status(line) else {
        s.action = EE_WON_FTP_FINISH;
        s.status = EE_WON_FTP_INVALID_RESPONSE;
        return s;
    };
    s.scanned = true;
    s.ftp_status = v;
    if !ok {
        s.action = EE_WON_FTP_FINISH;
        s.status = EE_WON_FTP_STATUS_ERROR;
        return s;
    }
    let send = |mut s: EeWonFtpStep, state: i32| {
        s.action = EE_WON_FTP_SEND;
        s.state = state;
        s
    };
    match state {
        EE_WON_FTP_START => send(s, EE_WON_FTP_USER),
        EE_WON_FTP_USER | EE_WON_FTP_PASSWORD | EE_WON_FTP_CHANGE_DIR => {
            if state == EE_WON_FTP_USER && v == 331 {
                send(s, EE_WON_FTP_PASSWORD)
            } else if state != EE_WON_FTP_CHANGE_DIR && has_directory {
                send(s, EE_WON_FTP_CHANGE_DIR)
            } else {
                send(s, EE_WON_FTP_CHANGE_TYPE)
            }
        }
        EE_WON_FTP_CHANGE_TYPE => send(s, EE_WON_FTP_PASSIVE),
        EE_WON_FTP_PASSIVE => match pasv(line) {
            None => {
                s.action = EE_WON_FTP_FINISH;
                s.status = EE_WON_FTP_INVALID_PASV;
                s
            }
            Some((host, port)) => {
                s.action = EE_WON_FTP_DATA;
                s.state = if resume { EE_WON_FTP_RESTART } else { EE_WON_FTP_RETRIEVE };
                s.host = host;
                s.port = port;
                s
            }
        },
        EE_WON_FTP_RESTART => {
            s.no_resume = v == 504;
            send(s, EE_WON_FTP_RETRIEVE)
        }
        EE_WON_FTP_RETRIEVE => {
            s.action = EE_WON_FTP_RECV;
            s
        }
        _ => {
            s.action = EE_WON_FTP_NONE;
            s
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn urls() {
        let s = b"ftp://bob:pw@host/dir/file";
        let p = url(s, true);
        assert_eq!(p.user, Some((6, 9)));
        assert_eq!(p.password, Some((10, 12)));
        assert_eq!(p.host, (13, 17));
        assert_eq!(p.path, Some((18, 26)));
        let p = url(b"ftp://bob:pw@host/dir/file", false);
        assert_eq!((p.user, p.host), (None, (6, 17)));
        let p = url(b"host", true);
        assert_eq!((p.user, p.password, p.host, p.path), (None, None, (0, 4), None));
        // the '@' after the first '/' is not the password's
        assert_eq!(url(b"h/a@b", true).password, None);
        assert_eq!(url(b"a@/x", true).password, Some((0, 1)));
        assert_eq!(remote_path(b"a/b/c"), (&b"a/b"[..], &b"c"[..]));
        assert_eq!(remote_path(b"c"), (&b""[..], &b"c"[..]));
    }

    #[test]
    fn statuses_and_commands() {
        assert_eq!(status(b"220 hi"), Some((220, true)));
        assert_eq!(status(b"530 no"), Some((530, false)));
        assert_eq!(status(b"331"), Some((331, true)));
        assert_eq!(status(b"x"), None);
        let c =
            Command { user: b"u", password: b"p", directory: b"d", file: b"f", binary: false, local_size: 0xffffffff };
        assert_eq!(command(EE_WON_FTP_USER, &c), b"USER u\r\n");
        assert_eq!(command(EE_WON_FTP_CHANGE_TYPE, &c), b"TYPE A\r\n");
        assert_eq!(command(EE_WON_FTP_RESTART, &c), b"REST -1\r\n");
        assert_eq!(command(EE_WON_FTP_START, &c), b"\r\n");
        assert_eq!(pasv(b"227 Entering (10,0,0,1,4,1)."), Some((0x0a000001, 0x401)));
        assert_eq!(pasv(b"227 (1,2,3,4,5)"), None);
        assert_eq!(pasv(b"227 ( 1, 2,3,4,5,6"), Some((0x01020304, 0x506)));
        assert_eq!(pasv(b"227 (1 ,2,3,4,5,6)"), None);
        assert_eq!(pasv(b"227"), None);
    }

    #[test]
    fn steps() {
        assert_eq!(reply(b"220-more", 0, false, false).action, EE_WON_FTP_MORE);
        let s = reply(b"331 pw", EE_WON_FTP_USER, true, false);
        assert_eq!((s.action, s.state), (EE_WON_FTP_SEND, EE_WON_FTP_PASSWORD));
        let s = reply(b"230 ok", EE_WON_FTP_USER, true, false);
        assert_eq!(s.state, EE_WON_FTP_CHANGE_DIR);
        let s = reply(b"230 ok", EE_WON_FTP_PASSWORD, false, false);
        assert_eq!(s.state, EE_WON_FTP_CHANGE_TYPE);
        let s = reply(b"250 ok", EE_WON_FTP_CHANGE_DIR, true, false);
        assert_eq!(s.state, EE_WON_FTP_CHANGE_TYPE);
        let s = reply(b"227 (1,2,3,4,0,21)", EE_WON_FTP_PASSIVE, true, true);
        assert_eq!((s.action, s.state, s.port), (EE_WON_FTP_DATA, EE_WON_FTP_RESTART, 21));
        let s = reply(b"504 no", EE_WON_FTP_RESTART, true, true);
        assert!(s.no_resume);
        assert_eq!(reply(b"150 go", EE_WON_FTP_RETRIEVE, true, true).action, EE_WON_FTP_RECV);
        let s = reply(b"550 no", EE_WON_FTP_RETRIEVE, true, true);
        assert_eq!((s.action, s.status, s.scanned), (EE_WON_FTP_FINISH, EE_WON_FTP_STATUS_ERROR, true));
        assert_eq!(reply(b"x", 0, false, false).status, EE_WON_FTP_INVALID_RESPONSE);
        assert_eq!(reply(b"200", 9, false, false).action, EE_WON_FTP_NONE);
    }
}
