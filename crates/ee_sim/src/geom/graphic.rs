//! An owned view of one graphic animation. No pointer into a media table survives a host call.
use super::model_handle::ModelHandle;

pub type Tag = (ModelHandle, u32);

pub struct ModelFrame {
    pub bounds: ee_base::math::types::GeBoundingBox,
    pub internal: ee_base::math::types::GeTransformation,
    pub count: u32,
}

/// Read the count alone for frequent size checks. Copy points only when they will be used.
#[derive(Clone, Copy)]
pub enum Tags {
    Count,
    Weapon,
    WeaponWithTurrets,
    Kind(i32),
}

#[derive(Default)]
pub struct GraphicPart {
    pub main: Option<ModelHandle>,
    pub model: Option<ModelHandle>,
    pub sounds: [u64; 2],
    pub top: [f32; 3],
    pub default_point: [f32; 3],
    pub turrets: usize,
    /// A missing list and a present empty list differ for carrier and launch decisions.
    pub tag_count: Option<usize>,
    pub points: Vec<Tag>,
    pub turret_models: Vec<Option<ModelHandle>>,
}

pub struct TurretPart {
    pub position: [f32; 3],
    pub transform: [[f32; 4]; 4],
}

impl GraphicPart {
    /// Find the first matching part. Absent tags can match a part with no model.
    pub fn turret_for(&self, tag: usize) -> Option<u32> {
        let model = self.points.get(tag).map(|p| p.0);
        self.turret_models.iter().position(|&m| m == model).map(|i| i as u32)
    }
}

/// Scale the basis without changing translation.
pub fn scale(t: &mut ee_base::math::types::GeTransformation, s: f32) {
    for row in &mut t.m[..3] {
        for v in &mut row[..3] {
            *v *= s;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn carrier_scale_preserves_translation() {
        use ee_base::math::types::{Ge3DPoint, GeTransformation};
        let mut t = GeTransformation { m: [[1., 0., 0., 7.], [0., 1., 0., 8.], [0., 0., 1., 9.], [0., 0., 0., 1.]] };
        scale(&mut t, 2.0);
        let p = t.apply_point(Ge3DPoint { x: 1., y: 2., z: 3. });
        assert_eq!([p.x, p.y, p.z], [9., 12., 15.]);
    }

    #[test]
    fn turret_lookup_matches_first_model_including_missing_tags() {
        let model = ModelHandle::new(3, std::num::NonZeroU32::MIN);
        let part = GraphicPart {
            points: vec![(model, 9)],
            turret_models: vec![None, Some(model), Some(model)],
            ..Default::default()
        };
        assert_eq!(part.turret_for(0), Some(1));
        assert_eq!(part.turret_for(1), Some(0));
        assert_eq!(GraphicPart::default().turret_for(0), None);
    }
}
