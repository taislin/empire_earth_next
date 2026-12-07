//! Replays the original UWideString's trace (`tests/string/uws_golden.cpp`, format in its header): every call again
//! on Rust records, each line regenerated. `Load`, `Save`,
//! `GetChecksum`, `Tokenize`'s vector and `sprintf` are replayed as their C++ forwarders (`UWideString.cpp`) make
//! the calls. `golden_wide.txt` holds the first 60 sequences; `EE_UWSTRING_GOLDEN=<file>` replays a longer run.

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

fn state(s: &EeUWideString) -> String {
    let bytes = &s.buf()[..s.capacity as usize];
    format!(" = {} {} {} {}", s.byte_length, s.length, s.capacity, hex(bytes))
}

fn idx(k: &str) -> usize {
    k.parse::<usize>().unwrap()
}

fn split_pair(slots: &mut [EeUWideString], k: usize, j: usize) -> (&mut EeUWideString, &EeUWideString) {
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
    slots: Vec<EeUWideString>,
}

impl Replay {
    fn replace(&mut self, k: &str, s: EeUWideString) -> String {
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
                    "def" => set_wide_default_allocation(n(1)),
                    "leg" => ee_ustring_set_legacy_text_load(f[1] == "1"),
                    _ => {}
                }
                String::new()
            }
            "new" => {
                let s = match f[2] {
                    "d" => EeUWideString::new(),
                    "n" => EeUWideString::with_characters(n(3)),
                    "s" => EeUWideString::from_bytes(&unhex(f[3])),
                    _ => self.slots[idx(f[3])].clone_record(),
                };
                self.replace(f[1], s)
            }
            "asg" | "add" | "cpy" | "insw" => {
                let (k, j) = (idx(f[1]), idx(f[2]));
                match f[0] {
                    "asg" => {
                        if k != j {
                            let (dst, src) = split_pair(&mut self.slots, k, j);
                            dst.assign_from(src);
                        }
                    }
                    "add" => {
                        let src = self.slots[j].as_bytes().to_vec();
                        self.slots[k].append_bytes(&src);
                    }
                    "cpy" => {
                        if k == j {
                            let mut clone = self.slots[j].clone_record();
                            self.slots[k].copy_from(&clone, n(3));
                            clone.free_buffer();
                        } else {
                            let (dst, src) = split_pair(&mut self.slots, k, j);
                            dst.copy_from(src, n(3));
                        }
                    }
                    _ => {
                        let src = self.slots[j].as_bytes().to_vec();
                        self.slots[k].insert_bytes(&src, n(3), f[4] == "1");
                    }
                }
                state(&self.slots[k])
            }
            "asgs" | "adds" | "cpys" | "ins" => {
                let (k, t) = (idx(f[1]), unhex(f[2]));
                match f[0] {
                    "asgs" => self.slots[k].assign_bytes(&t),
                    "adds" => self.slots[k].append_bytes(&t),
                    "cpys" => self.slots[k].copy_bytes(&t, n(3)),
                    _ => self.slots[k].insert_bytes(&t, n(3), f[4] == "1"),
                }
                state(&self.slots[k])
            }
            "plus" => {
                let (i, j) = (idx(f[2]), idx(f[3]));
                let mut res = EeUWideString::with_characters(self.slots[i].length + self.slots[j].length + 1);
                res.assign_from(&self.slots[i]);
                res.append_bytes(self.slots[j].as_bytes());
                self.replace(f[1], res)
            }
            "pluss" => {
                let (i, t) = (idx(f[2]), unhex(f[3]));
                let extra = t.len() as u32;
                let mut res = EeUWideString::with_characters(self.slots[i].length + extra + 1);
                res.assign_from(&self.slots[i]);
                res.append_bytes(&t);
                self.replace(f[1], res)
            }
            "isub" => {
                let i = idx(f[2]);
                let s = self.slots[i].indexed_substring(n(3), n(4));
                self.replace(f[1], s)
            }
            "at" => format!(" = {}", self.slots[idx(f[1])].at(f[2].parse().unwrap())),
            "size" => {
                let k = &self.slots[idx(f[1])];
                format!(" = {} {}", k.bytes_to_save(), k.export_size())
            }
            "find" | "finds" => {
                let k = &self.slots[idx(f[1])];
                let r = if f[0] == "finds" {
                    k.find_bytes(&unhex(f[2]), n(3))
                } else {
                    k.find_wide(&self.slots[idx(f[2])], n(3))
                };
                format!(" = {r}")
            }
            "tok" => {
                let (ki, ji) = (idx(f[1]), idx(f[2]));
                let pairs = self.slots[ki].tokenize(&self.slots[ji]);
                let mut out = format!("tok {} {} =", f[1], f[2]);
                for (first, last) in pairs {
                    // push_back copies the substring (the copy holds the text up to its terminator)
                    let mut s = self.slots[ki].indexed_substring(first, last);
                    let mut c = s.clone_record();
                    out += &state(&c);
                    s.free_buffer();
                    c.free_buffer();
                }
                return out;
            }
            "imp" => {
                let (k, data) = (idx(f[1]), unhex(f[2]));
                let r = self.slots[k].import_bytes(&data);
                format!(" = {r}{}", state(&self.slots[k]))
            }
            "exp" => {
                let k = &self.slots[idx(f[1])];
                let mut data = vec![0xeeu8; k.export_size() as usize + 3];
                k.export(&mut data);
                return format!("exp {} = {}", f[1], hex(&data));
            }
            "sum" => {
                // GetChecksum: the entry's name is "UWideString (<text>)", its value the checksum
                let k = &self.slots[idx(f[1])];
                let mut name = b"UWideString (".to_vec();
                name.extend_from_slice(k.as_bytes());
                name.push(b')');
                return format!("sum {} = {} {}", f[1], hex(&name), k.checksum());
            }
            "clr" | "real" => {
                let k = &mut self.slots[idx(f[1])];
                if f[0] == "clr" {
                    k.clear();
                } else {
                    k.reallocate(n(2));
                }
                state(k)
            }
            "load" => {
                // UWideString::Load over the driver's scripted file
                let k = &mut self.slots[idx(f[1])];
                let (mode, size, data) = (f[2], n(3), unhex(f[4]));
                let mut result: i64 = if mode == "0" { 5 } else { 0 };
                if result == 0 {
                    let buffer = k.load_buffer(size);
                    if mode == "2" {
                        result = 5;
                    } else {
                        let read = (size as usize).min(data.len());
                        buffer[..read].copy_from_slice(&data[..read]);
                        k.load_end(size);
                        if read as u32 != size {
                            result = 9;
                        }
                    }
                }
                if result != 0 {
                    k.clear();
                }
                format!(" = {result}{}", state(k))
            }
            "save" => {
                let k = &self.slots[idx(f[1])];
                let mode = f[2];
                let size = k.bytes_to_save() - 4;
                let mut written = Vec::new();
                let result = if mode == "1" {
                    5
                } else {
                    written.extend_from_slice(&size.to_le_bytes());
                    if mode == "2" {
                        5
                    } else {
                        let w = if mode == "3" { size - 1 } else { size };
                        written.extend_from_slice(&k.buf()[..w as usize]);
                        if w < size {
                            9
                        } else {
                            0
                        }
                    }
                };
                format!(" = {result} {}", hex(&written))
            }
            "fmt" => {
                let k = &mut self.slots[idx(f[1])];
                let mut text = unhex(f[2]);
                text.extend_from_slice(format!("|{}", f[3]).as_bytes());
                let size = text.len() as u32 + 1;
                k.format_bytes(&text);
                format!(" = {}{}", size - 1, state(k))
            }
            other => panic!("unknown line {other}"),
        };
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
    let null = || EeUWideString { string: std::ptr::null_mut(), byte_length: 0, length: 0, capacity: 0 };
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
fn golden_wide_trace_replays() {
    let (count, failed, first) = replay(include_str!("golden_wide.txt"));
    assert!(count > 1000, "{count} lines");
    assert_eq!(failed, 0, "{failed} of {count} lines differ; {}", first.unwrap_or_default());
}

#[test]
fn golden_wide_trace_replays_long_run() {
    let Ok(path) = std::env::var("EE_UWSTRING_GOLDEN") else { return };
    let text = std::fs::read_to_string(path).unwrap();
    let (count, failed, first) = replay(&text);
    println!("{count} lines, {failed} differ");
    assert_eq!(failed, 0, "{failed} of {count} lines differ; {}", first.unwrap_or_default());
}
