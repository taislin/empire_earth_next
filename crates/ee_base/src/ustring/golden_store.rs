//! Replays the original UString's storage trace (`tests/string/us_store_golden.cpp`, format in its header): every
//! call again on Rust records, each line regenerated. `Load`, `Save`,
//! the tokenizers' vectors and `sprintf` are replayed as their C++ forwarders (`UString.cpp`) make the calls.
//! `golden_store.txt` holds the first 60 sequences; `EE_USTRING_STORE_GOLDEN=<file>` replays a longer run.

use super::*;

fn unhex(s: &str) -> Vec<u8> {
    if s == "-" {
        return Vec::new();
    }
    (0..s.len()).step_by(2).map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap()).collect()
}

fn hex(b: &[u8]) -> String {
    if b.is_empty() {
        return "-".into();
    }
    b.iter().map(|c| format!("{c:02x}")).collect()
}

fn state(s: &EeUString) -> String {
    let bytes = &s.buf()[..s.capacity as usize];
    format!(" = {} {} {}", s.length, s.capacity, hex(bytes))
}

fn idx(k: &str) -> usize {
    k.parse::<usize>().unwrap()
}

fn split_pair(slots: &mut [EeUString], k: usize, j: usize) -> (&mut EeUString, &EeUString) {
    assert_ne!(k, j);
    if k < j {
        let (a, b) = slots.split_at_mut(j);
        (&mut a[k], &b[0])
    } else {
        let (a, b) = slots.split_at_mut(k);
        (&mut b[0], &a[j])
    }
}

struct Replay {
    slots: Vec<EeUString>,
}

impl Replay {
    /// Slot `k` becomes `s` (the old one freed): its state.
    fn replace(&mut self, k: &str, s: EeUString) -> String {
        let i = idx(k);
        if !self.slots[i].string.is_null() {
            self.slots[i].free_buffer();
        }
        self.slots[i] = s;
        state(&self.slots[i])
    }

    fn line(&mut self, f: &[&str]) -> String {
        let n = |i: usize| f[i].parse::<u32>().unwrap();
        let tail = match f[0] {
            "seq" | "def" | "leg" => {
                match f[0] {
                    "def" => set_default_allocation(n(1)),
                    "leg" => ee_ustring_set_legacy_text_load(f[1] == "1"),
                    _ => {}
                }
                String::new()
            }
            "new" => {
                let s = match f[2] {
                    "d" => EeUString::new(),
                    "n" => EeUString::with_capacity(n(3)),
                    "s" => EeUString::from_bytes(&unhex(f[3])),
                    _ => self.slots[idx(f[3])].clone_record(),
                };
                self.replace(f[1], s)
            }
            "asg" => {
                let (k, j) = (idx(f[1]), idx(f[2]));
                if k == j {
                    let s = &mut self.slots[k];
                    let size = s.capacity;
                    if size > 0 {
                        s.buf_mut()[(size - 1) as usize] = 0;
                        s.measure();
                    }
                } else {
                    let (dst, src) = split_pair(&mut self.slots, k, j);
                    dst.assign_from(src);
                }
                state(&self.slots[k])
            }
            "add" => {
                let (k, j) = (idx(f[1]), idx(f[2]));
                if k == j {
                    let s = &mut self.slots[k];
                    let len = s.length;
                    let space = if s.capacity == 0 { 0 } else { s.capacity.wrapping_sub(len).wrapping_sub(1) };
                    if space != 0 {
                        let count = len.min(space) as usize;
                        let start = len as usize;
                        let buf = s.buf_mut();
                        buf.copy_within(0..count, start);
                        buf[start + count] = 0;
                        s.measure();
                    }
                } else {
                    let (dst, src) = split_pair(&mut self.slots, k, j);
                    dst.append_from(src);
                }
                state(&self.slots[k])
            }
            "asgs" | "adds" => {
                let (k, t) = (idx(f[1]), unhex(f[2]));
                if f[0] == "asgs" {
                    self.slots[k].assign_bytes(&t);
                } else {
                    self.slots[k].append_bytes(&t);
                }
                state(&self.slots[k])
            }
            "plus" => {
                let (i, j) = (idx(f[2]), idx(f[3]));
                let s = self.slots[i].concat(&self.slots[j]);
                self.replace(f[1], s)
            }
            "pluss" => {
                let (i, t) = (idx(f[2]), unhex(f[3]));
                let s = self.slots[i].concat_bytes(&t);
                self.replace(f[1], s)
            }
            "sub" | "isub" => {
                let i = idx(f[2]);
                let s = if f[0] == "sub" {
                    self.slots[i].substring(n(3), n(4))
                } else {
                    self.slots[i].indexed_substring(n(3), n(4))
                };
                self.replace(f[1], s)
            }
            "copy" => {
                let (k, j) = (idx(f[1]), idx(f[2]));
                let span = CopySpan { start: n(3), count: n(4), destination: n(5) };
                if k == j {
                    self.slots[k].copy_within(span, f[6] == "1");
                } else {
                    let (dst, src) = split_pair(&mut self.slots, k, j);
                    dst.copy_from(src, span, f[6] == "1");
                }
                state(&self.slots[k])
            }
            "copys" => {
                let (k, t) = (idx(f[1]), unhex(f[2]));
                let span = CopySpan { start: n(3), count: n(4), destination: n(5) };
                self.slots[k].copy_bytes(&t, span, f[6] == "1");
                state(&self.slots[k])
            }
            "compact" => {
                let k = idx(f[1]);
                self.slots[k].compact();
                state(&self.slots[k])
            }
            "at" => format!(" = {}", self.slots[idx(f[1])].at(f[2].parse().unwrap())),
            "size" => {
                let k = &self.slots[idx(f[1])];
                format!(" = {} {}", k.size_of_record(), k.bytes_to_save())
            }
            "find" | "back" | "finds" | "backs" => {
                let k = &self.slots[idx(f[1])];
                let back = f[0].starts_with("back");
                let owned;
                let needle = if f[0].ends_with('s') {
                    owned = unhex(f[2]);
                    &owned[..]
                } else {
                    self.slots[idx(f[2])].text_bytes()
                };
                let r = if back {
                    find_backwards(k.text_bytes(), needle, n(3))
                } else {
                    find(k.text_bytes(), needle, n(3))
                };
                format!(" = {r}")
            }
            "cmp" | "cmps" => {
                let ab = self.slots[idx(f[1])].as_bytes();
                let owned;
                let bb = if f[0] == "cmps" {
                    owned = unhex(f[2]);
                    &owned[..]
                } else {
                    self.slots[idx(f[2])].as_bytes()
                };
                let c = compare(ab, bb);
                let bits =
                    [c == 0, c != 0, c < 0, c <= 0, c > 0, c >= 0, c == 0, compare_count(ab, bb, n(3) as usize) == 0];
                format!(" = {}", bits.iter().map(|&x| if x { '1' } else { '0' }).collect::<String>())
            }
            "tok" | "nest" => {
                let (ki, ji) = (idx(f[1]), idx(f[2]));
                let mut brackets = if f[0] == "nest" { Some(EeUString::from_bytes(&unhex(f[3]))) } else { None };
                let text = self.slots[ki].text_bytes();
                let seps = self.slots[ji].text_bytes();
                let pairs = if let Some(b) = brackets.as_ref() {
                    let pair = b.buf();
                    nested_tokenize(text, seps, pair[0], pair[1])
                } else {
                    tokenize(text, seps)
                };
                if let Some(b) = brackets.as_mut() {
                    b.free_buffer();
                }
                let mut out = String::new();
                for &(first, last) in &pairs {
                    let mut s = self.slots[ki].indexed_substring(first, last);
                    out += &state(&s);
                    s.free_buffer();
                }
                // the head ends at the first "=" (a token's state has its own)
                let mut h = f[..if f[0] == "nest" { 4 } else { 3 }].join(" ");
                h += " =";
                return h + &out;
            }
            "load" => {
                // UString::Load over the driver's scripted file
                let k = &mut self.slots[idx(f[1])];
                let (mode, length, data) = (f[2], n(3), unhex(f[4]));
                let mut result: i64 = if mode == "0" { 5 } else { 0 };
                if result == 0 && length != 0 {
                    let buffer = k.load_buffer(length);
                    let read;
                    if mode == "2" {
                        read = 0;
                        result = 5;
                    } else {
                        read = (length as usize).min(data.len());
                        buffer[..read].copy_from_slice(&data[..read]);
                    }
                    if result == 0 && read as u32 != length {
                        result = 9;
                    }
                }
                k.load_end(result == 0 && length != 0, length);
                format!(" = {result}{}", state(k))
            }
            "save" => {
                // UString::Save over the driver's scripted file
                let k = &self.slots[idx(f[1])];
                let mode = f[2];
                let length = k.length + 1;
                let mut written = Vec::new();
                let result = if mode == "1" {
                    5
                } else {
                    written.extend_from_slice(&length.to_le_bytes());
                    if mode == "2" {
                        5
                    } else {
                        let w = if mode == "3" { length - 1 } else { length };
                        written.extend_from_slice(&k.buf()[..w as usize]);
                        if w < length {
                            9
                        } else {
                            0
                        }
                    }
                };
                format!(" = {result} {}", hex(&written))
            }
            "fmt" => {
                // sprintf(s, "%s|%d", text, number): sized, formatted into the buffer it gives, measured
                let k = &mut self.slots[idx(f[1])];
                let mut text = unhex(f[2]);
                text.extend_from_slice(format!("|{}", f[3]).as_bytes());
                let size = text.len() as u32 + 1;
                k.format_bytes(&text);
                format!(" = {}{}", size - 1, state(k))
            }
            other => panic!("unknown line {other}"),
        };
        // the head is everything before the first " = " (a state's own "=" comes after it)
        let mut h = String::new();
        for (i, x) in f.iter().enumerate() {
            if *x == "=" {
                break;
            }
            if i > 0 {
                h.push(' ');
            }
            h += x;
        }
        h + &tail
    }
}

/// -> (lines, lines that differ, the first difference)
fn replay(golden: &str) -> (usize, usize, Option<String>) {
    // the legacy text flag and the default capacities are process-wide: one replay at a time
    let _held = crate::ustring::GOLDEN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let (mut failed, mut first) = (0, None);
    let mut count = 0;
    let null = || EeUString { string: std::ptr::null_mut(), length: 0, capacity: 0 };
    let mut r = Replay { slots: (0..4).map(|_| null()).collect() };
    for line in golden.lines() {
        count += 1;
        let f: Vec<&str> = line.split(' ').collect();
        if f[0] == "seq" {
            for s in r.slots.iter_mut() {
                if !s.string.is_null() {
                    s.free_buffer();
                }
            }
        }
        let got = r.line(&f);
        if got != line {
            failed += 1;
            if first.is_none() {
                first = Some(format!("line {count}:\n  want {line}\n  got  {got}"));
            }
        }
    }
    for s in r.slots.iter_mut() {
        if !s.string.is_null() {
            s.free_buffer();
        }
    }
    (count, failed, first)
}

#[test]
fn golden_store_trace_replays() {
    let (count, failed, first) = replay(include_str!("golden_store.txt"));
    assert!(count > 1000, "{count} lines");
    assert_eq!(failed, 0, "{failed} of {count} lines differ; {}", first.unwrap_or_default());
}

#[test]
fn golden_store_trace_replays_long_run() {
    let Ok(path) = std::env::var("EE_USTRING_STORE_GOLDEN") else { return };
    let text = std::fs::read_to_string(path).unwrap();
    let (count, failed, first) = replay(&text);
    println!("{count} lines, {failed} differ");
    assert_eq!(failed, 0, "{failed} of {count} lines differ; {}", first.unwrap_or_default());
}
