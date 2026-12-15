//! The terrain palette is collected and sorted once per editor. Keep the database index of
//! each visible colour type because a terrain references that index, not the displayed row.

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Terrain {
    pub table: usize,
    pub id: i32,
    pub colour_type: i32,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub(crate) struct Colour {
    pub index: usize,
    pub table: usize,
    pub id: i32,
}

#[derive(Default)]
pub(crate) struct Tables {
    pub colours: Vec<Colour>,
    pub terrains: Vec<Terrain>,
}

impl Tables {
    pub fn colour_rows(&self) -> Vec<i32> {
        self.terrains
            .iter()
            .map(|terrain| {
                self.colours.iter().position(|c| c.index == terrain.colour_type as usize).unwrap_or(0) as i32
            })
            .collect()
    }
}

/// Sort exactly as the native case-insensitive comparator, including its ordering of ties.
/// A failed resource lookup leaves the preceding text in place.
fn sorted_rows(mut rows: Vec<(Terrain, i32)>, mut lookup: impl FnMut(i32) -> Option<Vec<u8>>) -> Vec<Terrain> {
    let mut previous = Vec::new();
    ee_sim::units::msvc_sort::sort_by(&mut rows, |a, b| {
        if let Some(name) = lookup(a.1) {
            previous = name;
        }
        let Some(name) = lookup(b.1) else { return false };
        let first = core::mem::replace(&mut previous, name);
        ee_base::plat_core::utf8::compare_folded(&first, &previous) < 0
    });
    rows.into_iter().map(|row| row.0).collect()
}

/// The map tab and palette both skip missing entries and negative IDs.
#[cfg(not(test))]
pub(crate) fn terrain(index: usize) -> Option<Terrain> {
    let table = ee_data::db_tables::terrains().at(index) as usize;
    if table == 0 {
        return None;
    }
    let t = crate::gamecpp::records::terrain(table);
    (t.mID >= 0).then_some(Terrain { table, id: t.mID, colour_type: t.mColorType })
}

#[cfg(not(test))]
pub(crate) fn load() -> Tables {
    use ee_data::tables::{ee_data_list_count, ee_data_list_get, EeDataList};
    let colours = (0..ee_data_list_count(EeDataList::TerrainTypes))
        .filter_map(|index| {
            let table = ee_data_list_get(EeDataList::TerrainTypes, index) as usize;
            if table == 0 {
                return None;
            }
            let c = crate::gamecpp::records::terrain_type(table);
            c.mIsInEditor.then_some(Colour { index, table, id: c.mID })
        })
        .collect();
    let rows = (0..ee_data::db_tables::terrains().len())
        .filter_map(terrain)
        .filter_map(|row| {
            let t = crate::gamecpp::records::terrain(row.table);
            t.mIsInEditor.then_some((row, t.mNameID))
        })
        .collect();
    let terrains = sorted_rows(rows, |id| {
        let Some(mut text) = ee_base::util::strings::resource_string_for_get(id as u16) else {
            ee_base::error::ee_error_record_native(1814);
            return None;
        };
        if let Some(end) = text.iter().position(|&b| b == 0) {
            text.truncate(end);
        }
        Some(text)
    });
    Tables { colours, terrains }
}

#[cfg(test)]
#[path = "editor_setnx_tests.rs"]
mod tests;
