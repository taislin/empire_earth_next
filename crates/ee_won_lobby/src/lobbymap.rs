//! The lobby's containers as Rust objects (round 17): every ordered map and set of LobbyModel (a client list's
//! clients, a server's rooms and address names, the server list, a game list's two maps) and of
//! LobbyPersistentData (users, user ids, ignored names, blocked keys, friends, the two option tables, reconnect
//! ids, LAN names, direct connects), and LobbyOptionSet's ordered values. One object type, [`EeWonLobbyMap`], an
//! ordered vector of entries under the original's comparator for its key kind:
//!
//! - an id (`unsigned short`, `unsigned long`; or `long`, signed), compared as the number;
//! - an `IPAddr` (its Rust value, ipobj.rs), compared as `operator<` compared the six wire bytes;
//! - a `GUIString`'s `wchar_t` units, ignoring case (`GUIStringLessNoCase`: `CompareNoCase`, the CRT's `towupper`)
//!   or exactly (`GUIString::operator<`: `Compare`);
//! - narrow text ignoring case (`StringLessNoCase`: `StringCompareNoCase`, strcase.rs);
//! - LobbyOptionSet's values: unique by `Compare`, in insertion order.
//!
//! As in a `std::map`, a key already present keeps its first spelling. An entry's value is what its container held:
//! a C++ object pointer (a `SmartPtr`'s reference or an owned record; the map's hooks copy it when the map is copied
//! and drop it when the entry goes, the C++ AddRef / Release or new / delete), two numbers and a text. Hooks run after
//! the map's borrow ends (a Release may destroy an object whose destructor reaches another map). The C++ wrappers
//! (`WONLobbyMap.h`) give the classes their old operations over it; positions are indices into the order.
//! The behaviour is `golden_lobbymap.txt`, recorded over the original's std containers and comparators.

use std::cmp::Ordering;

use ee_won_core::guistring;
use ee_won_net::chat::CrtChat;
use ee_won_net::ipobj::EeWonIpAddr;
#[cfg(test)]
use ee_won_net::strcase;

/// A container's key kind (its comparator).
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonLobbyKeyKind {
    /// `unsigned short` / `unsigned long` ids
    Unsigned = 0,
    /// `long` ids
    Signed = 1,
    /// `IPAddr`
    Addr = 2,
    /// `GUIString`, `GUIStringLessNoCase`
    NoCase = 3,
    /// `GUIString`, `operator<`
    Text = 4,
    /// `std::string`, `StringLessNoCase`
    NarrowNoCase = 5,
    /// LobbyOptionSet: `GUIString` values unique by `Compare`, in insertion order
    InOrder = 6,
}

/// What a map does with its entries' objects: `copy` makes the copy's object (a reference added, or a new record),
/// `drop` lets one go (a reference released, or the record deleted). Either may be absent (the entries hold none).
#[cfg(test)]
#[derive(Clone, Copy, Debug, Default)]
pub struct EeWonLobbyMapHooks {
    pub copy: Option<fn(usize) -> usize>,
    pub drop: Option<fn(usize)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Key {
    Num(u64),
    Addr(EeWonIpAddr),
    Units(Vec<u32>),
    #[cfg(test)]
    Bytes(Vec<u8>),
}

#[cfg(test)]
#[derive(Debug)]
struct Entry {
    key: Key,
    obj: usize,
    num: [i64; 2],
    text: Vec<u32>,
}

#[cfg(test)]
impl Entry {
    fn new(key: Key) -> Entry {
        Entry { key, obj: 0, num: [0; 2], text: Vec::new() }
    }
}

fn ordering(c: i32) -> Ordering {
    c.cmp(&0)
}

/// The kind's comparator.
pub(crate) fn compare(kind: EeWonLobbyKeyKind, a: &Key, b: &Key) -> Ordering {
    use EeWonLobbyKeyKind as K;
    match (kind, a, b) {
        (K::Unsigned, Key::Num(x), Key::Num(y)) => x.cmp(y),
        (K::Signed, Key::Num(x), Key::Num(y)) => (*x as i64).cmp(&(*y as i64)),
        (K::Addr, Key::Addr(x), Key::Addr(y)) => x.compare(y),
        (K::NoCase, Key::Units(x), Key::Units(y)) => ordering(guistring::compare_no_case(x, y, &CrtChat)),
        (K::Text | K::InOrder, Key::Units(x), Key::Units(y)) => ordering(guistring::compare(x, y)),
        #[cfg(test)]
        (K::NarrowNoCase, Key::Bytes(x), Key::Bytes(y)) => ordering(strcase::compare_no_case(x, y)),
        _ => panic!("lobby map: a key of another kind"),
    }
}

/// An ordered container of the lobby (see the module).
#[cfg(test)]
#[derive(Debug)]
pub struct EeWonLobbyMap {
    kind: EeWonLobbyKeyKind,
    hooks: EeWonLobbyMapHooks,
    entries: Vec<Entry>,
}

#[cfg(test)]
impl EeWonLobbyMap {
    pub fn new(kind: EeWonLobbyKeyKind, hooks: EeWonLobbyMapHooks) -> EeWonLobbyMap {
        EeWonLobbyMap { kind, hooks, entries: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// The entry's position (`Ok`) or where it would go (`Err`); in insertion order, the end.
    fn search(&self, key: &Key) -> Result<usize, usize> {
        if self.kind == EeWonLobbyKeyKind::InOrder {
            return match self.entries.iter().position(|e| compare(self.kind, &e.key, key) == Ordering::Equal) {
                Some(i) => Ok(i),
                None => Err(self.entries.len()),
            };
        }
        self.entries.binary_search_by(|e| compare(self.kind, &e.key, key))
    }

    /// `find`: the position or `None`.
    fn find(&self, key: &Key) -> Option<usize> {
        self.search(key).ok()
    }
    /// `lower_bound`.
    fn lower_bound(&self, key: &Key) -> usize {
        self.entries.partition_point(|e| compare(self.kind, &e.key, key) == Ordering::Less)
    }
    /// `upper_bound`.
    fn upper_bound(&self, key: &Key) -> usize {
        self.entries.partition_point(|e| compare(self.kind, &e.key, key) != Ordering::Greater)
    }
    /// `insert(value_type(key, empty))` (and `operator[]`): the position, and whether it is new.
    fn insert(&mut self, key: Key) -> (usize, bool) {
        match self.search(&key) {
            Ok(i) => (i, false),
            Err(i) => {
                self.entries.insert(i, Entry::new(key));
                (i, true)
            }
        }
    }
    /// `erase(key)`: the object to drop, whether one went.
    #[must_use]
    fn erase(&mut self, key: &Key) -> (bool, Vec<usize>) {
        match self.find(key) {
            Some(i) => (true, self.erase_at(i)),
            None => (false, Vec::new()),
        }
    }
    #[must_use]
    fn erase_at(&mut self, i: usize) -> Vec<usize> {
        if i < self.entries.len() {
            vec![self.entries.remove(i).obj]
        } else {
            Vec::new()
        }
    }
    /// `erase(position, end())`.
    #[must_use]
    fn erase_from(&mut self, i: usize) -> Vec<usize> {
        if i < self.entries.len() {
            self.entries.drain(i..).map(|e| e.obj).collect()
        } else {
            Vec::new()
        }
    }
    #[must_use]
    fn clear(&mut self) -> Vec<usize> {
        self.erase_from(0)
    }

    /// Lets the objects go through the drop hook (after every borrow of a map ended).
    fn release(hooks: EeWonLobbyMapHooks, objs: Vec<usize>) {
        if let Some(d) = hooks.drop {
            for o in objs.into_iter().filter(|&o| o != 0) {
                d(o);
            }
        }
    }

    #[cfg(test)]
    fn assign_from(&mut self, from: &EeWonLobbyMap) {
        let copy = from.hooks.copy;
        let copies: Vec<Entry> = from
            .entries
            .iter()
            .map(|e| Entry {
                key: e.key.clone(),
                obj: match (copy, e.obj) {
                    (Some(c), o) if o != 0 => c(o),
                    (_, o) => o,
                },
                num: e.num,
                text: e.text.clone(),
            })
            .collect();
        let old = std::mem::replace(&mut self.entries, copies);
        let drop_hooks = self.hooks;
        self.kind = from.kind;
        self.hooks = from.hooks;
        Self::release(drop_hooks, old.into_iter().map(|e| e.obj).collect());
    }

    #[cfg(test)]
    fn set_obj(&mut self, i: usize, obj: usize) {
        let old = self.entries.get_mut(i).map(|e| std::mem::replace(&mut e.obj, obj)).unwrap_or(0);
        if old != 0 {
            Self::release(self.hooks, vec![old]);
        }
    }
}

#[cfg(test)]
impl Drop for EeWonLobbyMap {
    fn drop(&mut self) {
        let objs = self.clear();
        Self::release(self.hooks, objs);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_won_net::ipaddr::Addr;

    // golden_lobbymap.txt's candidates (won_model_test's lists)
    const IDS: [u64; 12] = [0, 1, 2, 3, 7, 10, 0xfffe, 0xffff, 0x10000, 0x7fffffff, 0x80000000, 0xffffffff];
    const SIGNED: [i64; 10] = [0, 1, -1, 2, -2, 100, -100, 0x7fffffff, -0x7fffffff - 1, 5];
    const HOSTS: [u32; 8] = [0x7f000001, 0x0a000001, 0xc0a80105, 0x0a000001, 0x7f000001, 0, 0xffffffff, 0x01020304];
    const PORTS: [u16; 8] = [8585, 8585, 15100, 15101, 1, 0, 65535, 0x0100];
    const WIDE: [&str; 17] = [
        "Alpha",
        "alpha",
        "ALPHA",
        "Beta",
        "beta2",
        "",
        "Gamma",
        "gAmma",
        "Zed",
        "a",
        "A",
        "_x",
        "[x",
        "zz",
        "Alph",
        "Alpha ",
        "\u{e9}t\u{e9}",
    ];
    const NARROW: [&[u8]; 11] = [
        b"Server.won.net",
        b"server.WON.net",
        b"a",
        b"B",
        b"_c",
        b"[d",
        b"",
        b"Zz",
        b"\xc3\xa9",
        b"server.won.net2",
        b"b",
    ];

    fn kind_of(k: usize) -> EeWonLobbyKeyKind {
        use EeWonLobbyKeyKind as K;
        [K::Unsigned, K::Signed, K::Addr, K::NoCase, K::Text, K::NarrowNoCase][k]
    }
    fn key(kind: EeWonLobbyKeyKind, i: usize) -> Key {
        use EeWonLobbyKeyKind as K;
        match kind {
            K::Unsigned => Key::Num(IDS[i]),
            K::Signed => Key::Num(SIGNED[i] as u64),
            K::Addr => {
                let mut a = EeWonIpAddr::default();
                a.set_host_order(HOSTS[i], PORTS[i]);
                Key::Addr(a)
            }
            K::NoCase | K::Text | K::InOrder => Key::Units(WIDE[i].encode_utf16().map(u32::from).collect()),
            K::NarrowNoCase => Key::Bytes(NARROW[i].to_vec()),
        }
    }
    // the candidate a stored key is (its first spelling)
    fn index_of(kind: EeWonLobbyKeyKind, k: &Key) -> usize {
        let n = match kind {
            EeWonLobbyKeyKind::Unsigned => IDS.len(),
            EeWonLobbyKeyKind::Signed => SIGNED.len(),
            EeWonLobbyKeyKind::Addr => HOSTS.len(),
            EeWonLobbyKeyKind::NarrowNoCase => NARROW.len(),
            _ => WIDE.len(),
        };
        (0..n).find(|&i| key(kind, i) == *k).expect("a candidate")
    }
    fn dump(m: &EeWonLobbyMap) -> String {
        let mut s = format!("{}:", m.len());
        for e in &m.entries {
            s += &format!(" {}={}", index_of(m.kind, &e.key), e.num[0]);
        }
        s
    }
    fn pos(m: &EeWonLobbyMap, i: Option<usize>) -> String {
        match i {
            Some(i) if i < m.len() => i.to_string(),
            _ => "-1".into(),
        }
    }

    /// golden_lobbymap.txt, replayed: each step on the Rust container gives the line the std container gave.
    #[test]
    fn golden() {
        let golden = include_str!("golden_lobbymap.txt");
        let mut maps: std::collections::BTreeMap<String, (EeWonLobbyMap, EeWonLobbyMap)> = Default::default();
        let mut sets: std::collections::BTreeMap<String, EeWonLobbyMap> = Default::default();
        let mut lines = 0;
        for line in golden.lines() {
            let w: Vec<&str> = line.split(' ').collect();
            let got = if w[0] == "map" {
                let kind = kind_of(w[1].parse().unwrap());
                let id = format!("{} {}", w[1], w[2]);
                let (m, copy) = maps.entry(id).or_insert_with(|| {
                    (EeWonLobbyMap::new(kind, Default::default()), EeWonLobbyMap::new(kind, Default::default()))
                });
                let arg = |n: usize| -> usize { w[n].parse().unwrap() };
                let s = match w[3] {
                    "ins" => {
                        let (i, new) = m.insert(key(kind, arg(4)));
                        format!("ins {} -> {} {}", arg(4), i, new as i32)
                    }
                    "set" => {
                        let (i, _) = m.insert(key(kind, arg(4)));
                        m.entries[i].num[0] = w[5].parse().unwrap();
                        format!("set {} {} -> {}", arg(4), w[5], i)
                    }
                    "find" => format!("find {} -> {}", arg(4), pos(m, m.find(&key(kind, arg(4))))),
                    "erase" => {
                        let (gone, _) = m.erase(&key(kind, arg(4)));
                        format!("erase {} -> {}", arg(4), gone as i32)
                    }
                    "lb" => format!("lb {} -> {}", arg(4), pos(m, Some(m.lower_bound(&key(kind, arg(4)))))),
                    "ub" => format!("ub {} -> {}", arg(4), pos(m, Some(m.upper_bound(&key(kind, arg(4)))))),
                    "eraseat" if w[4] == "none" => "eraseat none".into(),
                    "eraseat" => {
                        let _ = m.erase_at(arg(4));
                        format!("eraseat {}", arg(4))
                    }
                    "erasefrom" => {
                        let _ = m.erase_from(arg(4));
                        format!("erasefrom {}", arg(4))
                    }
                    "dump" => "dump".into(),
                    "clear" => {
                        let _ = m.clear();
                        "clear".into()
                    }
                    "copy" => {
                        let _ = copy.clear();
                        copy.entries = m
                            .entries
                            .iter()
                            .map(|e| Entry { key: e.key.clone(), obj: e.obj, num: e.num, text: e.text.clone() })
                            .collect();
                        "copy".into()
                    }
                    "copied" => format!("copied {}", dump(copy)),
                    op => panic!("op {op}"),
                };
                format!("map {} {} {} | {}", w[1], w[2], s, dump(m))
            } else {
                let o = sets
                    .entry(w[1].to_string())
                    .or_insert_with(|| EeWonLobbyMap::new(EeWonLobbyKeyKind::InOrder, Default::default()));
                let s = match w[2] {
                    "add" => {
                        let v: usize = w[3].parse().unwrap();
                        let (_, new) = o.insert(key(EeWonLobbyKeyKind::InOrder, v));
                        format!("add {v} -> {}", new as i32)
                    }
                    "erase" => {
                        let v: usize = w[3].parse().unwrap();
                        let (gone, _) = o.erase(&key(EeWonLobbyKeyKind::InOrder, v));
                        format!("erase {v} -> {}", gone as i32)
                    }
                    _ => {
                        let _ = o.clear();
                        "clear".into()
                    }
                };
                let mut s = format!("opt {} {} |", w[1], s);
                for e in &o.entries {
                    s += &format!(" {}", index_of(EeWonLobbyKeyKind::InOrder, &e.key));
                }
                s
            };
            assert_eq!(got, line, "golden line {}", lines + 1);
            lines += 1;
        }
        assert_eq!(lines, 6480);
    }

    static DROPS: std::sync::Mutex<Vec<usize>> = std::sync::Mutex::new(Vec::new());
    fn copy_hook(o: usize) -> usize {
        o + 1000
    }
    fn drop_hook(o: usize) {
        DROPS.lock().unwrap().push(o);
    }

    /// Set, replace, erase, copy, clear and drop invoke the hooks in order.
    #[test]
    fn objects_through_hooks() {
        let hooks = EeWonLobbyMapHooks { copy: Some(copy_hook), drop: Some(drop_hook) };
        let mut m = EeWonLobbyMap::new(EeWonLobbyKeyKind::Unsigned, hooks);
        let (i, new) = m.insert(Key::Num(5));
        assert!(new);
        m.set_obj(i, 1);
        m.set_obj(i, 2);
        let (j, new) = m.insert(Key::Num(3));
        assert_eq!((j, new), (0, true));
        m.set_obj(j, 3);
        assert_eq!(m.find(&Key::Num(5)), Some(1));
        assert_eq!(m.entries[1].obj, 2);
        let mut c = EeWonLobbyMap::new(EeWonLobbyKeyKind::Unsigned, hooks);
        c.assign_from(&m);
        assert_eq!(c.entries[0].obj, 1003);
        assert_eq!(c.entries[1].key, Key::Num(5));
        let (erased, objs) = m.erase(&Key::Num(3));
        assert!(erased);
        EeWonLobbyMap::release(hooks, objs);
        let (erased, _) = m.erase(&Key::Num(3));
        assert!(!erased);
        drop(m);
        let objs = c.clear();
        EeWonLobbyMap::release(hooks, objs);
        drop(c);
        assert_eq!(*DROPS.lock().unwrap(), vec![1, 3, 2, 1003, 1002]);
    }

    /// Text values and keys, numbers, address keys: what goes in comes out.
    #[test]
    fn values_and_keys() {
        let mut m = EeWonLobbyMap::new(EeWonLobbyKeyKind::Addr, Default::default());
        let mut a = EeWonIpAddr::default();
        a.set_host_order(0x0a000001, 8585);
        let (i, _) = m.insert(Key::Addr(a));
        m.entries[i].text = vec![0x41, 0xe9, 0x42];
        m.entries[i].num[1] = -7;
        assert_eq!(m.entries[i].text, vec![0x41, 0xe9, 0x42]);
        assert_eq!(m.entries[i].num, [0, -7]);
        assert_eq!(
            match &m.entries[i].key {
                Key::Addr(addr) => Some(addr.addr()),
                _ => None,
            },
            Some(Addr { address: 0x0a000001u32.to_be(), port: 8585u16.to_be() })
        );
        assert!(m.entries.get(1).is_none());

        let mut n = EeWonLobbyMap::new(EeWonLobbyKeyKind::NarrowNoCase, Default::default());
        let _ = n.insert(Key::Bytes(b"Server".to_vec()));
        assert_eq!(n.find(&Key::Bytes(b"SERVER".to_vec())), Some(0));
        assert_eq!(n.entries[0].key, Key::Bytes(b"Server".to_vec()));
    }
}
