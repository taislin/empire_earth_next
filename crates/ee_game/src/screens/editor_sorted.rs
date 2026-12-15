//! The editor's three lists sorted by name, Rust-owned (UI round 14; were `sSeobTypes`, `sSeetTechs` and
//! `sSetnxTerrains` in Scenario Editor/EEUIFScenarioEditor.cpp, sorted by `std::sort`): the object screen's unit
//! types, the effect and condition types' technologies, the terrain tab's terrains.
//!
//! Every list has names that tie on the real data (scenario/RTS round 6), and MSVC's `std::sort` is not stable above
//! 32 elements: the sorts are `ee_sim::units::msvc_sort`, which keeps its order. `editor_sort_golden.txt` holds the
//! real lists in every language (their names' ranks under the real comparators) with the order clang-cl's
//! `std::sort` (the MSVC STL) gave them: tools/port/editor_sort_proof.py writes it, the test below reads it.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use ee_sim::ids::ClassId;

/// Resolve each resource outside the World borrow. EESETSOUnitTypeNameLess compares against the
/// underlying name of slot zero on the right, but the displayed label is always "any class".
pub(crate) fn object_classes<'a>(
    entries: Vec<(ClassId, Option<i32>)>,
    mut resource: impl FnMut(u32) -> &'a [u8],
) -> Vec<(u32, Vec<u8>)> {
    let mut named: Vec<_> = entries
        .into_iter()
        .map(|(id, name)| (id.index() as u32, name.map(|n| resource(n as u32)).unwrap_or_default()))
        .collect();
    ee_sim::units::msvc_sort::sort_by(&mut named, |a, b| a.0 == 0 || super::editor_trigx::mbs_less(a.1, b.1));
    named
        .into_iter()
        .map(|(id, name)| {
            let label = if id == 0 { resource(super::editor_object::EE_SCREENS_SEOB_IDS_ANY_CLASS) } else { name };
            (id, label.to_vec())
        })
        .collect()
}

/// Build the IDs once, preserving the native node-then-epoch input for equal names.
/// Reopening a page refreshes the labels for its saved IDs without resorting or filtering.
fn technology_rows<'a>(
    kept: &[i32],
    condition: bool,
    node_ids: impl FnOnce() -> Vec<i32>,
    epochs: i32,
    mut node: impl FnMut(i32) -> Option<ee_sim::tech::nodes::EeTechNodeDataFields>,
    class_name: impl Fn(i32) -> Option<i32>,
    resource: impl Fn(i32) -> &'a [u8],
) -> Vec<(i32, Vec<u8>)> {
    let first = kept.is_empty();
    let ids = if first {
        let mut ids = node_ids();
        ids.extend(0..epochs);
        ids
    } else {
        kept.to_vec()
    };
    let mut rows = Vec::with_capacity(ids.len());
    for id in ids {
        let Some(data) = node(id) else {
            assert!(!first, "missing database technology {id}");
            rows.push((id, None, &[][..]));
            continue;
        };
        if first && (!data.mShowInEditor || (condition && data.mMakesUnit)) {
            continue;
        }
        let label = class_name(data.mUnitClass).unwrap_or(data.mNameID);
        rows.push((id, Some(data.mID), resource(label)));
    }
    if first {
        ee_sim::units::msvc_sort::sort_by(&mut rows, |a, b| super::editor_trigx::mbs_less(a.2, b.2));
    }
    rows.into_iter()
        .map(|(id, node_id, name)| {
            let line = match node_id {
                Some(n) if !condition && name.split(|&b| b == 0).next() == Some(&b"FONTS"[..]) => {
                    format!("BAD Node {n} - (name not available in release)").into_bytes()
                }
                _ => name.to_vec(),
            };
            (id, line)
        })
        .collect()
}

#[cfg(not(test))]
pub(crate) fn technologies(
    kept: &[i32],
    condition: bool,
    classes: &ee_sim::units::uc_rest::ScenarioUnitCatalog,
) -> Vec<(i32, Vec<u8>)> {
    use crate::tech_tree::objects::{get, global_tree, nd};
    let tree = global_tree();
    technology_rows(
        kept,
        condition,
        || crate::tech_tree::host::node_ids(tree),
        ee_sim::tech::tech_ids::ee_tech_epoch_count(),
        |id| get(tree, id).map(nd),
        |slot| classes.class_name(slot),
        |id| super::hud_direct::resource_string(id as u32 as i64).unwrap_or_default(),
    )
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

    fn before_nul(t: &[u8]) -> &[u8] {
        t.split(|&b| b == 0).next().unwrap_or_default()
    }

    pub fn less(list: &str, a: &Item, b: &Item) -> bool {
        use ee_base::plat_core::utf8;
        let (x, y) = (before_nul(&a.name), before_nul(&b.name));
        match list {
            "types" => a.first || utf8::compare(x, y) < 0,
            "techs" | "techs2" => utf8::compare(x, y) < 0,
            _ => utf8::compare_folded(x, y) < 0,
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn object_picker_sorts_names_and_resolves_each_label_once() {
        let entries =
            [(0, None), (7, Some(107)), (9, Some(109))].map(|(id, name)| (ee_sim::ids::ClassId::new(id), name));
        let mut seen = Vec::new();
        let rows = super::object_classes(entries.to_vec(), |id| {
            seen.push(id);
            match id {
                107 => b"Zulu",
                109 => b"Alpha",
                crate::screens::editor_object::EE_SCREENS_SEOB_IDS_ANY_CLASS => b"Wildcard",
                _ => panic!("unexpected resource {id}"),
            }
        });
        assert_eq!(seen, [107, 109, crate::screens::editor_object::EE_SCREENS_SEOB_IDS_ANY_CLASS]);
        assert_eq!(rows, [(0, b"Wildcard".to_vec()), (9, b"Alpha".to_vec()), (7, b"Zulu".to_vec())]);
    }

    #[test]
    fn technologies_include_epochs_and_sort_visible_nodes_by_class_or_node_name() {
        let rows = |condition| {
            super::technology_rows(
                &[],
                condition,
                || vec![10, 11, 12],
                2,
                |id| {
                    Some(ee_sim::tech::nodes::EeTechNodeDataFields {
                        mID: id,
                        mShowInEditor: id != 11,
                        mMakesUnit: id == 12,
                        mUnitClass: if id == 12 { 4 } else { -1 },
                        mNameID: id,
                        ..Default::default()
                    })
                },
                |slot| (slot == 4).then_some(77),
                |id| match id {
                    0 => b"Epoch A",
                    1 => b"Epoch B",
                    10 => b"Advance",
                    77 => b"Class",
                    _ => panic!("unexpected resource {id}"),
                },
            )
        };
        let names = [(10, b"Advance".to_vec()), (0, b"Epoch A".to_vec()), (1, b"Epoch B".to_vec())];
        assert_eq!(rows(true), names);
        let mut all = names.to_vec();
        all.insert(1, (12, b"Class".to_vec()));
        assert_eq!(rows(false), all);
    }

    #[test]
    fn retained_technologies_preserve_order_and_only_effects_replace_fonts_label() {
        let rows = |condition| {
            super::technology_rows(
                &[3, 2, 1],
                condition,
                || panic!("must not rebuild a retained list"),
                1,
                |id| {
                    (id != 2).then_some(ee_sim::tech::nodes::EeTechNodeDataFields {
                        mID: 42,
                        mUnitClass: 5,
                        mNameID: id,
                        ..Default::default()
                    })
                },
                |_| None,
                |id| if id == 3 { b"FONTS" } else { b"A" },
            )
        };
        assert_eq!(rows(true), [(3, b"FONTS".to_vec()), (2, Vec::new()), (1, b"A".to_vec())]);
        assert_eq!(rows(false)[0].1, b"BAD Node 42 - (name not available in release)");
    }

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
