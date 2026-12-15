//! The map and media records used by a single random map attempt.
use super::db_media::{self, EeGameCliff, EeGameTerrain};
use super::db_text;
use super::map_more as mx;
use super::records as rec;
use ee_base::fs::spec::{EeFsString, TempSpec};
use ee_base::ustring::ee_ustring_startup_path;
use ee_sim::rmap::game::EeRmapGameTerrainInfo;
use ee_sim::rmap::object::{sort_generators, Generator, GeneratorCatalog, MapGame};
use ee_sim::rmap::rmv::{script_generator, script_name};

struct RmapWorld {
    map: usize,
    directory: Vec<u8>,
    // Each attempt and every nested include sees the same first result, including a missing file.
    inputs: std::cell::RefCell<std::collections::BTreeMap<Vec<u8>, Option<Vec<u8>>>>,
}

fn startup(directory: bool) -> *const EeFsString {
    ee_ustring_startup_path(directory) as *const EeFsString
}

/// `EERandomMap::CreateRandomMap` for `options`, `players`, `local_index`, `generator`, `seed`, `map`.
pub(crate) fn create_random_map(
    start_epoch: i32,
    players: &[usize],
    local_index: u32,
    generator: Option<&ee_sim::rmap::object::Generator>,
    seed: u32,
    map: usize,
    out_location: &mut [f32; 3],
) -> i32 {
    let mut directory = rec::ref_of(startup(false)).bytes().to_vec();
    directory.extend_from_slice(rec::ref_of(startup(true)).bytes());
    directory.extend_from_slice(b"Data\\Random Map Scripts\\");
    let world_arg = ee_sim::rmap::object::World {
        game: &RmapWorld { map, directory, inputs: Default::default() },
        players,
        map,
        start_epoch,
        set_carbon: |enabled| super::records::g_fields().mUsingCarbon = enabled,
        progress: crate::screens::ui_objects::ui_set_load_progress,
    };
    ee_sim::rmap::object::create_selected_map(world_arg, local_index, generator, seed, out_location)
}

impl RmapWorld {
    fn read_input(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.inputs
            .borrow_mut()
            .entry(name.to_vec())
            .or_insert_with(|| {
                let mut path = self.directory.clone();
                path.extend_from_slice(name);
                ee_base::plat_sys::file::safe::read_text(&path)
            })
            .clone()
    }
}

impl MapGame for RmapWorld {
    fn class_by_name(&self, name: &[u8]) -> i32 {
        db_text::class_by_name(name)
    }
    fn start_profile(&self, label: &'static str) -> Box<dyn FnOnce()> {
        let start = ee_base::time::ee_time_get();
        Box::new(move || {
            let elapsed = ee_base::time::ee_time_get().wrapping_sub(start) as f32 * 0.001;
            ee_base::error::debug_out_str(&format!("{label} completed in {:6.2} s\n", elapsed as f64));
        })
    }
    fn debug_out(&self, line: &str) {
        ee_base::error::debug_out_str(line);
    }
    fn is_edge_tile(&self, tile: [i32; 2]) -> bool {
        let [x, y] = tile;
        let r = super::map::rts(self.map);
        let sum = x.wrapping_add(y);
        sum == r.mL195608 || y.wrapping_sub(x) == r.mL195610 || sum == r.mL19560C || x.wrapping_sub(y) == r.mL195610
    }
    fn paint_terrain(&self, tile: [i32; 2], texture: i32) {
        mx::ee_gamecpp_mx_paint(std::ptr::with_exposed_provenance_mut(self.map), tile[0], tile[1], texture);
    }
    fn set_cliff_texture(&self, texture: i32) {
        mx::ee_gamecpp_mx_set_cliff_texture(std::ptr::with_exposed_provenance_mut(self.map), texture);
    }
    fn update_cliffs(&self) {
        let size = super::map::rts(self.map).mSize;
        mx::ee_gamecpp_mx_update_cliffs(std::ptr::with_exposed_provenance_mut(self.map), 0, size, 0, size);
    }
    fn tile_unit(&self) -> f32 {
        super::map::rts(self.map).mF1955F4
    }
    fn terrain(&self, texture: i32) -> Option<EeRmapGameTerrainInfo> {
        let p = db_media::terrain_get(texture);
        if p == 0 {
            return None;
        }
        Some(EeRmapGameTerrainInfo {
            unit_count: rec::at_head_mut::<EeGameTerrain>(p, 0).members.mUnitClasses.len() as u32,
            ambient_chance: db_media::terrain_ambient_chance(texture),
        })
    }
    fn terrain_unit_class(&self, texture: i32, index: u32) -> i32 {
        rec::at_head_mut::<EeGameTerrain>(db_media::terrain_get(texture), 0).members.mUnitClasses[index as usize] as i32
    }
    fn mesh_z(&self, x: u32, y: u32) -> f32 {
        super::rast::terrain_of_mut(self.map).z(x, y)
    }
    fn mesh_set_z(&self, x: u32, y: u32, z: f32) {
        super::rast::terrain_of_mut(self.map).set_z(x, y, z);
    }
    fn mesh_valid_point(&self, x: u32, y: u32) -> bool {
        super::rast::terrain_of_mut(self.map).is_valid_point(x, y)
    }
    fn mesh_valid_tile(&self, x: u32, y: u32) -> bool {
        super::rast::terrain_of_mut(self.map).is_valid_tile(x, y)
    }
    fn mesh_set_water_color_set(&self, x: u32, y: u32) {
        super::rast::terrain_of_mut(self.map).set_water_color_set(x, y);
    }
    fn mesh_vertex_normal(&self, x: u32, y: u32) {
        super::rast::terrain_of_mut(self.map).compute_vertex_normal(x, y);
    }
    fn mesh_set_is_water(&self, x: u32, y: u32, is_water: bool) {
        super::rast::terrain_of_mut(self.map).set_is_water(x, y, is_water);
    }
    fn mesh_shorelines(&self, x: u32, y: u32) {
        super::rast::terrain_of_mut(self.map).compute_shorelines(x, y);
    }
    fn max_starting_citizens(&self, player: usize) -> i32 {
        if player == 0 {
            0
        } else {
            super::message::pfields(player).mMaxStartingCitizens
        }
    }
    fn enemies(&self, player: usize, other: usize) -> bool {
        let id = if other == 0 { 0 } else { super::message::prts(other).mPlayerID };
        player != 0 && super::message::psaved(player).mEnemies.get(id as usize).copied().unwrap_or(0) != 0
    }
    fn set_built(&self, unit: usize) {
        #[cfg(test)]
        panic!("no game to build unit {unit}");
        #[cfg(not(test))]
        ee_sim::units::cu_body::game::set_built_with_input(
            unit as u64,
            true,
            false,
            false,
            super::unit_ai_host::replant,
        );
    }
    fn animation(&self, unit: usize) -> i32 {
        rec::cx(unit).mAnimation as i32
    }
    fn script(&self, name: &[u8]) -> Option<Vec<u8>> {
        self.read_input(&[name, b".rmv"].concat())
    }

    fn age_of_ai_options(&self) -> Option<Vec<u8>> {
        self.read_input(b"AgeOfAI Options.txt")
    }

    fn script_size(&self, height: u32) -> Option<i32> {
        ee_data::ffi::game_rules()
            .game_options
            .map_sizes
            .iter()
            .filter(|size| size.tiles as u32 >= height)
            .min_by_key(|size| size.tiles as i32)
            .map(|size| size.script_size as i32)
    }
    fn terrain_names(&self) -> Vec<(Vec<u8>, i32)> {
        (0..db_media::terrains_len())
            .filter_map(|i| {
                let p = db_media::terrain_get(i as i32);
                if p == 0 {
                    return None;
                }
                let name = &rec::at_head_mut::<EeGameTerrain>(p, 0).members.mName;
                Some((script_name(name.as_record().filter(|s| !s.as_ptr().is_null())?.text_bytes())?, i as i32))
            })
            .collect()
    }
    fn cliff_names(&self) -> Vec<(Vec<u8>, i32)> {
        (0..db_media::cliff_count())
            .filter_map(|i| {
                let p = db_media::cliff_get(i);
                if p == 0 {
                    return None;
                }
                let name = &rec::at_head_mut::<EeGameCliff>(p, 0).members.mName;
                Some((script_name(name.as_record().filter(|s| !s.as_ptr().is_null())?.text_bytes())?, i as i32))
            })
            .collect()
    }
}

/// Keep the file search and localized strings local to the UI's catalog build.
pub(super) fn discover_generators() -> GeneratorCatalog {
    ee_base::error::debug_out_str("EERandomMap::Initialize: Default random map generator detected.\n");
    let mut list = Vec::new();
    {
        let mut directory = TempSpec::startup();
        let mut file = TempSpec::startup();
        let (vol, dir) = (rec::ref_of(startup(false)), rec::ref_of(startup(true)));
        directory.0.volume.assign(vol);
        let mut d = dir.bytes().to_vec();
        d.extend_from_slice(b"Data\\Random Map Scripts\\");
        directory.0.directory.assign_bytes(&d);
        let mut status = directory.0.first_file(c"*.rmv", &mut file.0, vol, dir);
        while status == 0 {
            let mut path = file.0.volume.bytes().to_vec();
            path.extend_from_slice(file.0.directory.bytes());
            path.extend_from_slice(file.0.file.bytes());
            let script = ee_base::plat_sys::file::safe::read_text(&path);
            if let Some(g) = script.and_then(|text| script_generator(file.0.file.bytes(), &text)) {
                let module = g.module.split(|&c| c == 0).next().unwrap_or_default();
                if module == b"Default" {
                    let display = g.string_id.and_then(|id| {
                        let w = super::wstr::WStr::new();
                        (super::wstr::resource(w.0, id as u32 as i64) == 0).then(|| super::wstr::bytes(w.0))
                    });
                    list.push(Generator::new(&g.name, display.as_deref().unwrap_or(&g.name), module));
                }
            }
            status = directory.0.next_file(&mut file.0);
        }
    }
    if list.is_empty() {
        ee_base::error::verify("EERandomMap.cpp", 1652, "a[0] != 0");
    }
    sort_generators(&mut list);
    // Append the built-in generator after sorting to preserve saved stock indices.
    list.push(Generator::new(b"Age of AI", b"Age of AI", b"Default"));
    list.into()
}
