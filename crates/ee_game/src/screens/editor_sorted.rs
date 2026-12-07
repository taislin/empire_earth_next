//! The editor's three lists sorted by name, Rust-owned (UI round 14; were `sSeobTypes`, `sSeetTechs` and
//! `sSetnxTerrains` in Scenario Editor/EEUIFScenarioEditor.cpp, sorted by `std::sort`): the object screen's unit
//! types, the effect and condition types' technologies, the terrain tab's terrains.
//!
//! Every list has names that tie on the real data (scenario/RTS round 6), and MSVC's `std::sort` is not stable above
//! 32 elements: the sorts are `ee_sim::units::msvc_sort`, which keeps its order. `editor_sort_golden.txt` holds the
//! real lists in every language (their names' ranks under the real comparators) with the order clang-cl's
//! `std::sort` (the MSVC STL) gave them: tools/port/editor_sort_proof.py writes it, the test below reads it.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

#[cfg(not(test))]
pub(crate) use live::*;

#[cfg(not(test))]
mod live {
    use std::sync::Mutex;

    use ee_sim::units::msvc_sort;

    use crate::screens::editor_setnx::*;
    use crate::screens::editor_trigx::*;

    static TYPES: Mutex<Vec<u32>> = Mutex::new(Vec::new());
    static TECHS: Mutex<Vec<i32>> = Mutex::new(Vec::new());
    static TERRAINS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

    fn with<T, R>(list: &Mutex<Vec<T>>, f: impl FnOnce(&mut Vec<T>) -> R) -> R {
        f(&mut list.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// `std::sort(list.begin(), list.end(), less)`: the list taken out while the comparator runs (it calls the hosts).
    fn sort<T: Copy>(list: &Mutex<Vec<T>>, less: impl FnMut(&T, &T) -> bool) {
        let mut v = with(list, core::mem::take);
        msvc_sort::sort_by(&mut v, less);
        with(list, |l| *l = v);
    }

    /// The object screen's kept unit types (were `ee_screenscpp_seobx` cases); None for another statement.
    pub(crate) fn seobx(op: u32, i: &[i32; 4]) -> Option<i32> {
        Some(match op {
            EE_SCREENS_SEOBX_TYPES_CLEAR => with(&TYPES, |v| {
                v.clear();
                0
            }),
            EE_SCREENS_SEOBX_TYPES_PUSH => with(&TYPES, |v| {
                v.push(i[0] as u32);
                0
            }),
            EE_SCREENS_SEOBX_TYPES_SORT => {
                use crate::screens::editor_trigx_ffi::ee_screens_trgx_unit_type_less as less;
                sort(&TYPES, |a, b| less(*a, *b));
                0
            }
            EE_SCREENS_SEOBX_TYPES_COUNT => with(&TYPES, |v| v.len() as i32),
            EE_SCREENS_SEOBX_TYPES_AT => with(&TYPES, |v| v[i[0] as u32 as usize] as i32),
            _ => return crate::screens::editor_more_direct::seobx(op, i),
        })
    }

    /// The kept technologies (were `ee_screenscpp_seetx` cases); None for another statement.
    pub(crate) fn seetx(op: u32, i: &[i32; 4]) -> Option<i32> {
        Some(match op {
            EE_SCREENS_SEETX_TECHS_CLEAR => with(&TECHS, |v| {
                v.clear();
                0
            }),
            EE_SCREENS_SEETX_TECHS_NODE_IDS => {
                // `gTechTree.GetNodeIDs` appended
                let tree = crate::tech_tree::objects::global_tree() as *mut core::ffi::c_void;
                // SAFETY: the database tree; the count, then the ids into the grown list
                unsafe {
                    use crate::tech_tree::host::ee_gamecpp_tech_node_ids as ids;
                    let more = ids(tree, true, 0, core::ptr::null_mut(), 0);
                    with(&TECHS, |v| {
                        let n = v.len();
                        v.resize(n + more, 0);
                        ids(tree, true, 0, v.as_mut_ptr().add(n), more);
                    });
                }
                0
            }
            EE_SCREENS_SEETX_TECHS_PUSH => with(&TECHS, |v| {
                v.push(i[0] as u32 as u32 as i32);
                0
            }),
            EE_SCREENS_SEETX_TECHS_COUNT => with(&TECHS, |v| v.len() as i32),
            EE_SCREENS_SEETX_TECHS_AT => with(&TECHS, |v| v[i[0] as u32 as usize] as i32),
            EE_SCREENS_SEETX_TECHS_ERASE => with(&TECHS, |v| {
                v.remove(i[0] as usize);
                0
            }),
            EE_SCREENS_SEETX_TECHS_SORT => {
                use crate::screens::editor_trigx_ffi::ee_screens_trgx_tech_less as less;
                sort(&TECHS, |a, b| less(*a, *b));
                0
            }
            _ => return None,
        })
    }

    /// The effect and condition hosts' `EE_SCREENS_SEET_OP_TECH`: kept technology `index`.
    pub(crate) fn tech_at(index: i32) -> i32 {
        with(&TECHS, |v| v[index as usize] as i32)
    }

    /// The terrain tab's kept terrains (were `ee_screenscpp_setnx` cases; p0 the out slot); None for another statement.
    pub(crate) fn setnx(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
        Some(match op {
            EE_SCREENS_SETNX_T_CLEAR => with(&TERRAINS, |v| {
                v.clear();
                0
            }),
            EE_SCREENS_SETNX_T_PUSH => {
                // `EETerrainTable::Get(i0)` (its record at its address)
                let t = ee_data::db_tables::terrains().at(i[0] as u32 as usize)
                    as *const ee_data::tables::EeDataTerrainFields;
                // SAFETY: a loaded terrain's record (its first base)
                let t = if t.is_null() || unsafe { (*t).mID } < 0 { 0 } else { t as usize };
                with(&TERRAINS, |v| {
                    v.push(t);
                    0
                })
            }
            EE_SCREENS_SETNX_T_SIZE => with(&TERRAINS, |v| v.len() as i32),
            EE_SCREENS_SETNX_T_SORT => {
                use crate::screens::editor_terrain_ffi::ee_screens_setnx_terrain_less as less;
                let name = |t: &usize| crate::gamecpp::records::terrain(*t).mNameID as i32;
                sort(&TERRAINS, |a, b| less(name(a), name(b)));
                0
            }
            EE_SCREENS_SETNX_T_AT => {
                // SAFETY: p0 the statement's out slot
                unsafe { *(p[0] as *mut usize) = with(&TERRAINS, |v| v[i[0] as u32 as usize]) };
                0
            }
            _ => return crate::screens::editor_more_direct::setnx(op, p, i, f),
        })
    }
}

/// The comparators over the names alone (the proof's and the test's: the hosts' comparators with the names looked
/// up): `SeetTechNameLess` (the names' byte order), `EESETSOUnitTypeNameLess` (type 0 first, then the names' byte
/// order), `EESETerrainNameLess` (the names without case).
#[cfg(test)]
mod order {
    /// One element of a list: its id, its name, whether it is the unit types' type 0.
    pub struct Item {
        pub id: i64,
        pub name: Vec<u8>,
        pub first: bool,
    }

    fn z(t: &[u8]) -> Vec<u8> {
        let mut v: Vec<u8> = t.iter().copied().take_while(|&b| b != 0).collect();
        v.push(0);
        v
    }

    pub fn less(list: &str, a: &Item, b: &Item) -> bool {
        let (x, y) = (z(&a.name), z(&b.name));
        // SAFETY: two NUL-terminated strings
        unsafe {
            match list {
                "types" => a.first || ee_base::plat_core::string::PlatMbsCmp(x.as_ptr(), y.as_ptr()) < 0,
                "techs" | "techs2" => ee_base::plat_core::string::PlatMbsCmp(x.as_ptr(), y.as_ptr()) < 0,
                _ => ee_base::plat_core::string::PlatMbsICmp(x.as_ptr(), y.as_ptr()) < 0,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::order::{less, Item};
    use ee_sim::units::msvc_sort;

    /// The comparisons a sort makes, in order: their count and an FNV-1a hash of each pair of indices.
    struct Trace {
        count: u64,
        hash: u64,
    }

    impl Trace {
        fn new() -> Self {
            Trace { count: 0, hash: 0xcbf2_9ce4_8422_2325 }
        }
        fn note(&mut self, a: u64, b: u64) {
            self.count += 1;
            self.hash = (self.hash ^ (a * 65536 + b)).wrapping_mul(0x0100_0000_01b3);
        }
    }

    fn hex(t: &str) -> Vec<u8> {
        if t == "-" {
            return Vec::new();
        }
        (0..t.len() / 2).map(|k| u8::from_str_radix(&t[2 * k..2 * k + 2], 16).unwrap()).collect()
    }

    /// The proof's first half (tools/port/editor_sort_proof.py runs it): for every case of `EE_EDITOR_SORT_CASES`
    /// (the real lists with every language's names), the names' ranks under the real comparator (checked against
    /// it for every pair) and the order `msvc_sort` gives the list with the real comparator, into
    /// `EE_EDITOR_SORT_OUT`. The script's C++ half sorts the same ranks with `std::sort`.
    #[test]
    #[ignore = "run by tools/port/editor_sort_proof.py"]
    fn editor_sort_emit() {
        let cases = std::fs::read_to_string(std::env::var("EE_EDITOR_SORT_CASES").unwrap()).unwrap();
        let mut out = String::new();
        let mut lines = cases.lines();
        while let Some(head) = lines.next() {
            let h: Vec<&str> = head.split(' ').collect();
            assert_eq!(h[0], "case");
            let (list, n) = (h[2], h[3].parse::<usize>().unwrap());
            let items: Vec<Item> = (0..n)
                .map(|_| {
                    let l: Vec<&str> = lines.next().unwrap().split(' ').collect();
                    Item { id: l[0].parse().unwrap(), name: hex(l[1]), first: l[2] == "1" }
                })
                .collect();
            // the ranks: a stable sort by the comparator, equal neighbours sharing a rank (type 0: rank -1)
            let mut by: Vec<usize> = (0..n).filter(|&k| !items[k].first).collect();
            by.sort_by(|&a, &b| {
                if less(list, &items[a], &items[b]) {
                    std::cmp::Ordering::Less
                } else if less(list, &items[b], &items[a]) {
                    std::cmp::Ordering::Greater
                } else {
                    std::cmp::Ordering::Equal
                }
            });
            let mut rank = vec![-1i64; n];
            let mut r = 0;
            for (k, &e) in by.iter().enumerate() {
                if k > 0 && less(list, &items[by[k - 1]], &items[e]) {
                    r += 1;
                }
                rank[e] = r;
            }
            // the ranks are the comparator: every pair (a strict weak order, but for type 0's "always first")
            for a in 0..n {
                for b in 0..n {
                    let want = if items[a].first { true } else { rank[a] < rank[b] };
                    assert_eq!(less(list, &items[a], &items[b]), want, "{head}: {} {}", items[a].id, items[b].id);
                }
            }
            let mut order: Vec<usize> = (0..n).collect();
            let mut trace = Trace::new();
            msvc_sort::sort_by(&mut order, |a, b| {
                trace.note(*a as u64, *b as u64);
                less(list, &items[*a], &items[*b])
            });
            out += &format!("{head}\n");
            out += &items.iter().map(|i| i.id.to_string()).collect::<Vec<_>>().join(" ");
            out += "\n";
            out += &rank.iter().map(|r| r.to_string()).collect::<Vec<_>>().join(" ");
            out += "\n";
            out += &order.iter().map(|k| k.to_string()).collect::<Vec<_>>().join(" ");
            out += &format!("\n{} {}\n", trace.count, trace.hash);
        }
        std::fs::write(std::env::var("EE_EDITOR_SORT_OUT").unwrap(), out).unwrap();
    }

    /// The real lists in every language (their names' ranks) come out of `msvc_sort` in the order clang-cl's
    /// `std::sort` (the MSVC STL) gave them, after the same comparisons in the same order (`editor_sort_golden.txt`:
    /// per case its head, the ids, the ranks, the C++ order as indices, the C++ comparisons' count and hash). The
    /// same comparisons: the terrain tab's comparator keeps the last name for a string the language lacks (Korean
    /// lacks thirteen), so its answers depend on the order it is asked in.
    #[test]
    fn sorted_lists_keep_the_msvc_order() {
        let golden = include_str!("editor_sort_golden.txt");
        let lines: Vec<&str> = golden.lines().collect();
        let mut cases = 0;
        for c in lines.chunks(5) {
            let nums = |l: &str| l.split(' ').map(|v| v.parse::<i64>().unwrap()).collect::<Vec<i64>>();
            let (rank, want) = (nums(c[2]), nums(c[3]));
            let mut order: Vec<i64> = (0..rank.len() as i64).collect();
            let mut trace = Trace::new();
            msvc_sort::sort_by(&mut order, |a, b| {
                trace.note(*a as u64, *b as u64);
                rank[*a as usize] == -1 || rank[*a as usize] < rank[*b as usize]
            });
            assert_eq!(order, want, "{}", c[0]);
            assert_eq!(format!("{} {}", trace.count, trace.hash), c[4], "{}: the comparisons", c[0]);
            cases += 1;
        }
        assert!(cases >= 44, "the lists (the technologies in both forms) in eleven languages");
    }
}
