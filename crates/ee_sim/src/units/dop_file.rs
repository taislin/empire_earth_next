//! Complex doppelgangers and first-tick contact restoration.
//! The saved tail follows the base record and transform; pre-0xe6 saves omit the foundation byte.

use crate::units::dop_records::{Appearance, Observation, RecordEdit, RecordUpdate};
use crate::units::obj_fields::EeUnitsComplexDopFields;
use crate::units::rec;
use crate::world::unit_class_fields::GraphicObjectHandle;

/// The typed calls of a C++ `FSFile` the fields make ([`ee_base::fs::cppfile::CppFile`]; a byte file in the tests):
/// `Read`/`Write` of a `long` (an `int32_t` in the file), an `unsigned long` (a `uint32_t`), a `float` and a `bool`
/// (one byte).
pub trait DopFile {
    fn read_i32(&mut self, v: &mut i32) -> i32;
    fn read_u32(&mut self, v: &mut u32) -> i32;
    fn read_f32(&mut self, v: &mut f32) -> i32;
    fn read_u8(&mut self, v: &mut u8) -> i32;
    fn write_i32(&mut self, v: i32) -> i32;
    fn write_u32(&mut self, v: u32) -> i32;
    fn write_f32(&mut self, v: f32) -> i32;
    fn write_u8(&mut self, v: u8) -> i32;
}

/// Read in file order, keeping every partial read. Even a failed model read
/// replaces the saved media index, as the original initialized its local to zero.
fn read_tail(file: &mut impl DopFile, r: &mut EeUnitsComplexDopFields, major: i64, minor: i64) -> i32 {
    let mut model = 0;
    let status = file.read_i32(&mut model);
    r.mModel = GraphicObjectHandle::from_raw(model as usize);
    if status != 0 {
        return status;
    }
    macro_rules! read {
        ($read:expr) => {{
            let result = $read;
            if result != 0 {
                return result;
            }
        }};
    }
    read!(file.read_i32(&mut r.mPackedHitPoints));
    read!(file.read_u32(&mut r.mFrame));
    read!(file.read_u32(&mut r.mAnimation));
    read!(file.read_f32(&mut r.mScale));
    read!(file.read_i32(&mut r.mTileX));
    read!(file.read_i32(&mut r.mTileY));
    if major == 0 && minor < 0xe6 {
        return 0;
    }
    let mut flag = u8::from(r.mIsFoundation);
    let status = file.read_u8(&mut flag);
    r.mIsFoundation = flag != 0;
    status
}

fn write_tail(file: &mut impl DopFile, r: &EeUnitsComplexDopFields, media_id: i32) -> i32 {
    macro_rules! write {
        ($write:expr) => {{
            let result = $write;
            if result != 0 {
                return result;
            }
        }};
    }
    write!(file.write_i32(media_id));
    write!(file.write_i32(r.mPackedHitPoints));
    write!(file.write_u32(r.mFrame));
    write!(file.write_u32(r.mAnimation));
    write!(file.write_f32(r.mScale));
    write!(file.write_i32(r.mTileX));
    write!(file.write_i32(r.mTileY));
    file.write_u8(u8::from(r.mIsFoundation))
}

pub(super) fn place_simple(r: &mut EeUnitsComplexDopFields, scale: f32) {
    r.mFrame = 0;
    r.mAnimation = 0;
    r.mScale = scale;
    r.mPackedHitPoints |= i32::MIN;
    r.mIsFoundation = false;
    r.mTransformation = ee_base::math::types::GeTransformation::IDENTITY;
}

fn tile_center(tile: [i32; 2], half: f32, height: impl FnOnce(f32, f32) -> f32) -> [f32; 3] {
    let [x, y] = tile.map(|v| v as f32 + half);
    [x, y, height(x, y)]
}

/// `RestoreLoadedContacts()`: each loaded unit's contacts as saved, put back at the first tick in two passes (clear
/// every unit's, then add each unit's ids last first), skipping a unit that is no longer the world's of its id.
pub(crate) fn restore_loaded_contacts(
    saved: Vec<(u64, u32, Vec<u32>)>,
    mut find: impl FnMut(u32) -> u64,
    mut resolve: impl FnMut(u32) -> u64,
    mut clear_if_current: impl FnMut(u64, u32),
    mut add: impl FnMut(u64, u64),
) {
    for &(unit, id, _) in &saved {
        clear_if_current(unit, id);
    }
    for (unit, id, ids) in saved {
        if find(id) != unit {
            continue;
        }
        // AddContact inserts at the head.
        for id in ids.into_iter().rev() {
            let peer = resolve(id);
            if peer != 0 {
                add(unit, peer);
            }
        }
    }
}

/// Complex images can be recorded in one visit. A simple image still needs
/// the terrain mesh, so finish its placement only after releasing the world.
struct ObserveUnit {
    unit: u64,
    complex: u64,
}
enum Observed {
    Complex(Option<GraphicObjectHandle>),
    Simple { model: GraphicObjectHandle, tile: [i32; 2], scale: f32, half: f32 },
}

impl RecordUpdate for ObserveUnit {
    type Output = (std::sync::Arc<crate::world::game_hooks::SharedWorld>, Observed);
    fn apply(self, world: &mut crate::World, dop: u64) -> Self::Output {
        let Self { unit, complex } = self;
        RecordEdit::PackAmount(unit).apply(world, dop);
        let source = rec::unit_in(world, unit);
        let class = source.and_then(|u| u.unit.mUnitClass).and_then(|id| world.class(id));
        // A linked foundation uses its own player and the source's class.
        let foundation = rec::unit_in(world, complex).filter(|u| {
            u.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT && u.complex.mIsFoundation
        });
        let model = match foundation {
            Some(u) => crate::units::uu_body::foundation_graphic(world, u.rts.mPlayer, class),
            None => {
                source.map_or(GraphicObjectHandle::NONE, |u| crate::units::uu_body::linked_graphic(world, u, class))
            }
        };
        if complex != 0 {
            let appearance = Appearance::Complex(complex);
            return (
                world.shared.clone(),
                Observed::Complex(Observation { unit, model, appearance }.apply(world, dop)),
            );
        }
        let (scale, half) = class.map(|c| (c.fields.mScale, c.fields.mTileSize as f32 * 0.5)).unwrap_or_default();
        let tile = source.map(|u| [u.rts.mTileX, u.rts.mTileY]).unwrap_or_default();
        (world.shared.clone(), Observed::Simple { model, tile, scale, half })
    }
}

pub(crate) mod game {
    use super::*;
    use crate::units::dop_records::ModelView;
    use crate::units::{dm_body::game::Game, dm_body::ImageSource, dm_dop};
    use crate::world::game_hooks::GameWorld;
    use ee_base::fs::{CppFile, FsFile, FsWrite};

    impl DopFile for CppFile {
        fn read_i32(&mut self, v: &mut i32) -> i32 {
            CppFile::read_i32(self, v)
        }
        fn read_u32(&mut self, v: &mut u32) -> i32 {
            FsFile::read_u32(self, v)
        }
        fn read_f32(&mut self, v: &mut f32) -> i32 {
            CppFile::read_f32(self, v)
        }
        // (a `bool` is one byte in the file, read and written as the byte: `Read(unsigned char&)`)
        fn read_u8(&mut self, v: &mut u8) -> i32 {
            CppFile::read_u8(self, v)
        }
        fn write_i32(&mut self, v: i32) -> i32 {
            CppFile::write_i32(self, v)
        }
        fn write_u32(&mut self, v: u32) -> i32 {
            FsWrite::write_u32(self, v)
        }
        fn write_f32(&mut self, v: f32) -> i32 {
            CppFile::write_f32(self, v)
        }
        fn write_u8(&mut self, v: u8) -> i32 {
            CppFile::write_u8(self, v)
        }
    }

    pub(crate) fn load_in(owner: &dyn GameWorld, dop: u64, mut file: CppFile, (major, minor): (i64, i64)) -> i64 {
        let (result, linked) = dm_dop::load(&mut Game::for_owner(owner), dop, file.0 as usize as u64);
        if result != 0 {
            return result;
        }
        let Some(mut fields) = linked.complex else { return 0 };
        ee_data::value_codecs::transform_load(&mut fields.mTransformation, file);
        let status = read_tail(&mut file, &mut fields, major, minor);
        RecordEdit::Model(ModelView::Decoded(fields)).commit_in(owner, dop);
        i64::from(status)
    }

    /// The save owns the image fields and graphics library until the tail is written.
    #[cfg(not(test))]
    pub struct ImageSave(dm_dop::SaveRecord<<crate::World as dm_dop::SaveView>::Tail>);

    #[cfg(not(test))]
    impl ImageSave {
        pub fn capture(world: &crate::World, id: crate::ids::DoppelgangerId, tile: u64) -> Option<Self> {
            use dm_dop::SaveView;
            let image = crate::units::obj_fields::DoppelgangerView::new(world, id)?;
            image.saved_on(tile).then(|| Self(world.save_record(id.to_raw())))
        }
        pub fn write_in(self, owner: &dyn GameWorld, mut file: CppFile) -> i64 {
            let (fields, graphics) = match dm_dop::save(self.0, &mut Game::for_owner(owner), file.0 as usize as u64) {
                Err(status) => return status,
                Ok(None) => return 0,
                Ok(Some(fields)) => fields,
            };
            ee_data::value_codecs::transform_save(&fields.mTransformation, file);
            let media = graphics.fields(fields.mModel.raw() as u64).map_or(0, |g| g.mMediaIndex);
            i64::from(write_tail(&mut file, &fields, media))
        }
        pub fn write(self, file: CppFile) -> i64 {
            self.write_in(&crate::astar::world_view::RegisteredWorld, file)
        }
    }

    #[cfg(not(test))]
    pub fn initialize_copy_in(owner: &dyn GameWorld, dop: u64, (other, player): (u64, u64)) {
        if dm_dop::initialize_copy(&mut Game::for_owner(owner), dop, other, player) {
            RecordEdit::Model(ModelView::Copy(other)).commit_in(owner, dop);
        }
    }

    #[cfg(not(test))]
    pub fn initialize_copy(dop: u64, other: u64, player: u64) {
        initialize_copy_in(&crate::astar::world_view::RegisteredWorld, dop, (other, player));
    }

    pub(crate) fn initialize_in(
        owner: &dyn GameWorld,
        dop: u64,
        ImageSource { unit, player }: ImageSource,
        (view_tile, complex): (u64, u64),
    ) {
        if !dm_dop::initialize(&mut Game::for_owner(owner), dop, unit, player, view_tile) {
            return;
        }
        let (assets, observation) = (ObserveUnit { unit, complex }).commit_in(owner, dop);
        let graphic = match observation {
            Observed::Complex(model) => model,
            Observed::Simple { model, tile, scale, half } => {
                let position = tile_center(tile, half, |x, y| {
                    owner
                        .inspect(|w| crate::units::rec::MapSource::terrain(0).select(w).map(|m| m.terrain.mesh_z(x, y)))
                        .expect("terrain map")
                });
                let appearance = Appearance::Simple { scale, position };
                Observation { unit, model, appearance }.commit_in(owner, dop)
            }
        };
        if let Some(graphic) = graphic {
            #[cfg(not(test))]
            assets.object_media(graphic.raw(), true);
            #[cfg(test)]
            let _ = (assets, graphic);
        }
    }
}

#[cfg(test)]
#[path = "dop_file_tests.rs"]
mod tests;
