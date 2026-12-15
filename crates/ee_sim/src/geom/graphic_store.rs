//! Shared graphic records. The preloader publishes a complete table and
//! retains renderer resources through the last in-flight row reader.
use super::graphic::{GraphicPart, Tags, TurretPart};
use super::model_handle::ModelHandle;
use crate::world::unit_fields::EeUnitsWheel;
use ee_base::render_ids::AnimatedTextureId;
use ee_data::media::EeDataMediaUse;
use std::collections::BTreeMap;
use std::sync::{Arc, Mutex};

pub const GRAPHIC_NAMES: usize = 32;
#[derive(Default)]
pub struct GraphicParts {
    pub turrets: Vec<EeTurretPart>,
    pub orbitals: Vec<EeOrbital>,
    pub wheels: Vec<EeUnitsWheel>,
}

/// Only the record address is published, never the enclosing allocation. The names
/// and parts remain owned by this allocation throughout its lifetime.
pub struct GraphicAllocation {
    pub record: EeGameGraphicObject,
    pub names: Box<[Box<[u8]>; GRAPHIC_NAMES]>,
    pub parts: GraphicParts,
}

/// `EETurretPart` (ee/EEGraphicObject.h).
#[allow(non_snake_case)]
#[derive(Clone, Copy)]
pub struct EeTurretPart {
    pub mPosition: ee_base::math::types::Ge3DPoint,
    pub mTransformation: ee_base::math::types::GeTransformation,
    pub mModel: Option<ModelHandle>,
}

/// `EEOrbital` (ee/EEGraphicObject.h).
#[allow(non_snake_case)]
pub struct EeOrbital {
    pub mModel: Option<ModelHandle>,
    pub mSpeed: f32,
    pub mAngle: f32,
}

/// Renderer view of an `EEGraphicObject`. The use counter is kept separately
/// so waiting users never need a mutable borrow of a loading record.
#[allow(non_snake_case)]
pub struct EeGameGraphicObject {
    pub fields: ee_data::tables::EeDataGraphicObjectFields,
    pub mTags: Option<Box<crate::geom::tags::EeGfxGraphicTags>>,
    pub mDefaultPoint: ee_base::math::types::Ge3DPoint,
    pub mTopPoint: ee_base::math::types::Ge3DPoint,
    pub mBar: ee_base::math::types::Ge3DPoint,
    pub file_name_hash: u32,
    /// The renderer's textures (R4.5b step 5; the original's `GETexture*`s)
    pub mTextures: [Option<AnimatedTextureId>; 14],
    pub mModels: [Option<ModelHandle>; 14],
    pub mModel: Option<ModelHandle>,
    pub mTexture: Option<AnimatedTextureId>,
    pub mShadowModel: Option<ModelHandle>,
    pub mShadowTexture: Option<AnimatedTextureId>,
    pub mSounds1: [usize; 14],
    pub mSounds2: [usize; 14],
}

impl Default for EeGameGraphicObject {
    fn default() -> Self {
        Self {
            fields: ee_data::tables::graphic_object_default(),
            mTags: None,
            mDefaultPoint: ee_base::math::types::Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
            mTopPoint: ee_base::math::types::Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
            mBar: ee_base::math::types::Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
            file_name_hash: 0,
            mTextures: [None; 14],
            mModels: [None; 14],
            mModel: None,
            mTexture: None,
            mShadowModel: None,
            mShadowTexture: None,
            mSounds1: [0; 14],
            mSounds2: [0; 14],
        }
    }
}

pub struct GraphicRow {
    pub usage: EeDataMediaUse,
    pub storage: Mutex<GraphicAllocation>,
}

/// The owner loads and releases this row's resources synchronously.
pub trait GraphicMedia: Send + Sync {
    fn load_media(&self, load: bool) -> i32;
}

/// The game supplies its media release guard once on construction. It owns
/// a reference to the same row and runs only after the last lease ends.
pub struct GraphicLease {
    media: Box<dyn GraphicMedia>,
    row: Arc<GraphicRow>,
}

impl GraphicLease {
    pub fn load_media(&self, load: bool) -> i32 {
        self.media.load_media(load)
    }
}

impl std::ops::Deref for GraphicLease {
    type Target = GraphicRow;
    fn deref(&self) -> &GraphicRow {
        &self.row
    }
}

#[derive(Default)]
pub struct GraphicTable {
    rows: Vec<Option<Arc<GraphicLease>>>,
    indices: BTreeMap<usize, usize>,
}

impl GraphicTable {
    pub fn push<T: GraphicMedia + 'static>(
        &mut self,
        owner: GraphicAllocation,
        guard: impl FnOnce(Arc<GraphicRow>) -> T,
    ) {
        if owner.record.fields.mMediaIndex == 0 {
            self.rows.push(None);
            return;
        }
        let row = Arc::new(GraphicRow { usage: EeDataMediaUse::default(), storage: Mutex::new(owner) });
        let handle = std::ptr::from_ref(&row.storage.lock().unwrap().record).expose_provenance();
        let lease = GraphicLease { media: Box::new(guard(Arc::clone(&row))), row };
        self.indices.insert(handle, self.rows.len());
        self.rows.push(Some(Arc::new(lease)));
    }

    pub fn row_count(&self) -> usize {
        self.rows.len()
    }
    pub fn indices(&self) -> &BTreeMap<usize, usize> {
        &self.indices
    }

    pub fn lookup(&self, handle: usize) -> Option<Arc<GraphicLease>> {
        self.rows[*self.indices.get(&handle)?].clone()
    }
}

#[derive(Default)]
pub struct GraphicLibrary(Mutex<GraphicTable>);

impl std::fmt::Debug for GraphicLibrary {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("GraphicLibrary").finish_non_exhaustive()
    }
}

impl GraphicLibrary {
    pub const fn new() -> Self {
        Self(Mutex::new(GraphicTable { rows: Vec::new(), indices: BTreeMap::new() }))
    }

    /// Publish the renderer address view in the same transaction. The caller
    /// drops old media outside the lock so unloading can call sound services.
    #[must_use]
    pub fn replace(&self, next: GraphicTable, publish: impl FnOnce(&GraphicTable)) -> GraphicTable {
        let mut current = self.0.lock().unwrap();
        publish(&next);
        std::mem::replace(&mut *current, next)
    }

    pub fn lookup(&self, handle: usize) -> Option<Arc<GraphicLease>> {
        self.0.lock().unwrap().lookup(handle)
    }

    pub fn fields(&self, handle: u64) -> Option<ee_data::tables::EeDataGraphicObjectFields> {
        let row = self.lookup(handle as usize)?;
        let storage = row.storage.lock().unwrap();
        Some(storage.record.fields)
    }

    pub fn model(&self, handle: u64, animation: usize) -> Option<ModelHandle> {
        let row = self.lookup(handle as usize)?;
        let storage = row.storage.lock().unwrap();
        storage.record.mModels.get(animation).copied().flatten()
    }

    pub fn main(&self, handle: u64) -> Option<ModelHandle> {
        let row = self.lookup(handle as usize)?;
        let storage = row.storage.lock().unwrap();
        storage.record.mModel
    }

    pub fn turret_count(&self, handle: u64) -> usize {
        let Some(row) = self.lookup(handle as usize) else { return 0 };
        let storage = row.storage.lock().unwrap();
        storage.parts.turrets.len()
    }

    pub fn components(&self, handle: u64) -> crate::units::cu_life::GraphicComponents {
        let Some(row) = self.lookup(handle as usize) else { return Default::default() };
        let storage = row.storage.lock().unwrap();
        let parts = &storage.parts;
        crate::units::cu_life::GraphicComponents {
            turrets: parts.turrets.len(),
            orbitals: parts
                .orbitals
                .iter()
                .map(|src| crate::world::unit_fields::EeUnitsOrbital {
                    model: src.mModel,
                    speed: src.mSpeed,
                    angle: src.mAngle,
                })
                .collect(),
            wheels: parts.wheels.clone(),
        }
    }

    pub fn turret(&self, handle: u64, index: usize) -> Option<TurretPart> {
        let row = self.lookup(handle as usize)?;
        let storage = row.storage.lock().unwrap();
        let part = storage.parts.turrets.get(index)?;
        let p = part.mPosition;
        Some(TurretPart { position: [p.x, p.y, p.z], transform: part.mTransformation.m })
    }

    pub fn part(&self, handle: u64, animation: usize, tags: Tags) -> GraphicPart {
        let Some(row) = self.lookup(handle as usize) else { return GraphicPart::default() };
        let storage = row.storage.lock().unwrap();
        part_snapshot(&storage, animation, tags)
    }
}

pub fn part_snapshot(storage: &GraphicAllocation, animation: usize, tags: Tags) -> GraphicPart {
    let r = &storage.record;
    let model = r.mModels.get(animation).copied().flatten();
    let list = r.mTags.as_ref().and_then(|lists| match tags {
        Tags::Count | Tags::Weapon | Tags::WeaponWithTurrets => lists.weapon(animation),
        Tags::Kind(kind) => lists.find(model?, kind),
    });
    let points = match (tags, list) {
        (Tags::Count, _) | (_, None) => Vec::new(),
        (_, Some(list)) => list.points().iter().map(|p| (p.model, p.index)).collect(),
    };
    let point = |p: ee_base::math::types::Ge3DPoint| [p.x, p.y, p.z];
    GraphicPart {
        main: r.mModel,
        model,
        sounds: [&r.mSounds1, &r.mSounds2].map(|v| v.get(animation).copied().unwrap_or_default() as u64),
        top: point(r.mTopPoint),
        default_point: point(r.mDefaultPoint),
        turrets: storage.parts.turrets.len(),
        tag_count: list.map(|v| v.len()),
        turret_models: if matches!(tags, Tags::WeaponWithTurrets) {
            storage.parts.turrets.iter().map(|p| p.mModel).collect()
        } else {
            Vec::new()
        },
        points,
    }
}
