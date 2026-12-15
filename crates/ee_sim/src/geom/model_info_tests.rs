use super::*;
use crate::geom::model_store::{CemFrame, CemMaterial, CemPolygons, Counts};
use ee_base::math::types::GeVector;

fn frame(target: u32, radius: Option<f32>, tags: &[f32], ty: f32, bbox: &[f32]) -> CemFrame {
    CemFrame {
        radius,
        target,
        points: vec![Ge3DPoint::new(0.0, 0.0, 0.0), Ge3DPoint::new(1.0, 0.0, 0.0), Ge3DPoint::new(0.0, 1.0, 0.0)],
        normals: vec![GeVector::new(0.0, 0.0, 1.0); 3],
        uvs: vec![[0.0, 0.0], [1.0, 0.0], [0.0, 1.0]],
        tag_points: tags.chunks(3).map(|c| Ge3DPoint::new(c[0], c[1], c[2])).collect(),
        transform: vec![1.0, 0.0, 0.0, 0.5, 0.0, 1.0, 0.0, ty, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        bbox: bbox.to_vec(),
    }
}

/// A root with tag points, a shared frame, two levels of detail, materials with every value, a sub-model and a
/// refused sub-model.
pub(crate) fn sample() -> (CemModel, Vec<(u32, i32)>) {
    let sub = CemModel {
        counts: Some(Counts { polygon: 1, vertex: 3, tag_point: 1, material: 1, frame: 3, sub_model: 0, lod: 1 }),
        name: b"turret".to_vec(),
        center: vec![0.5, 0.25],
        lods: vec![CemPolygons { created: None, indices: vec![0, 1, 2] }],
        materials: vec![CemMaterial {
            name: b"player color".to_vec(),
            values: vec![2, 0, 1, 0, 3],
            texture_filename: b"skin".to_vec(),
        }],
        tag_point_names: vec![b"weapon_mount01".to_vec()],
        frames: vec![frame(0, Some(1.5), &[1.0, 2.0, 3.0], 0.0, &[0.0, 0.0, 0.0, 1.0, 1.0, 0.5])],
        ..CemModel::default()
    };
    let refused = CemModel { result: 1, ..CemModel::default() };
    let root = CemModel {
        counts: Some(Counts { polygon: 2, vertex: 3, tag_point: 2, material: 3, frame: 3, sub_model: 3, lod: 2 }),
        name: b"tank".to_vec(),
        center: vec![0.1, 0.2, 0.3],
        lods: vec![
            CemPolygons { created: None, indices: vec![0, 1, 2, 0, 2, 1] },
            CemPolygons { created: Some(1), indices: vec![0, 1, 2] },
        ],
        materials: vec![
            CemMaterial { name: b"hull".to_vec(), values: vec![1, 0, 1, 0, 1, 0, 3], texture_filename: b"a".to_vec() },
            CemMaterial { name: b"trim".to_vec(), values: vec![0, 1, 1], texture_filename: Vec::new() },
        ],
        tag_point_names: vec![b"attack".to_vec(), b"status bar".to_vec()],
        frames: vec![
            frame(0, Some(3.0), &[1.0, 0.0, 0.0, 0.0, 0.0, 2.0], 0.0, &[-1.0, -1.0, 0.0, 1.0, 1.0, 2.0]),
            frame(1, None, &[4.0, 0.0, 0.0, 0.0, 0.0, 5.0], 1.0, &[-1.0, -1.0, 0.0]),
            // frame 2 shares frame 1's arrays: its tag points go to frame 1's
            frame(1, Some(2.5), &[7.0, 0.0, 0.0, 0.0, 0.0, 8.0], 2.0, &[-2.0, -2.0, 0.0, 2.0, 2.0, 4.0]),
        ],
        sub_models: vec![sub, refused],
        ..CemModel::default()
    };
    (root, vec![(2, -1)])
}

#[test]
fn the_facts_are_the_files_with_the_arrays_defaults() {
    let (root, shared) = sample();
    let info = ModelInfo::from_cem(&root, &shared);
    assert_eq!(info.name, b"tank");
    assert_eq!(info.center, Ge3DPoint::new(0.1, 0.2, 0.3));
    assert_eq!(info.frame_count(), 3);
    assert_eq!(info.tag_count(), 2);
    assert_eq!(info.radius(1), Some(0.0), "no radius in the file: the array's 0");
    assert_eq!(info.internal(2).unwrap().y(), 2.0);
    // a short box keeps the unit box's dimensions
    let short = info.bounding_box(1).unwrap();
    assert_eq!((short.width, short.height, short.depth), (1.0, 1.0, 1.0));
    assert_eq!(short.bottom_left_front, Ge3DPoint::new(-1.0, -1.0, 0.0));
    assert_eq!(info.bounding_box(0).unwrap().height, 2.0);
    // the shared frame reads (and its file wrote) frame 1's tag points
    assert_eq!(info.tag_point(1, 1), Some(Ge3DPoint::new(0.0, 0.0, 8.0)));
    assert_eq!(info.tag_point(1, 2), info.tag_point(1, 1));
    assert_eq!(info.tag_point(0, 0), Some(Ge3DPoint::new(1.0, 0.0, 0.0)));
    assert_eq!(info.tag_point(2, 0), None);
    // the materials: every value of the first, the second short, the third the constructor's
    assert_eq!(
        info.materials[0],
        MaterialInfo {
            name: b"hull".to_vec(),
            texture_filename: b"a".to_vec(),
            texture_index: 1,
            lod_ranges: vec![(0, 1), (0, 1)],
            vertex_start: 0,
            vertex_length: 3,
        }
    );
    assert_eq!(info.materials[1].lod_ranges, vec![(1, 1), (0, 0)]);
    assert_eq!(info.materials[2], MaterialInfo { lod_ranges: vec![(0, 0); 2], ..MaterialInfo::default() });
    // the sub-models: one loaded, one refused (as constructed), one slot without a file
    let sub = info.sub_model(0).unwrap();
    assert_eq!(sub.center, Ge3DPoint::new(0.5, 0.25, 0.0));
    assert_eq!(sub.tag_point(0, 0), Some(Ge3DPoint::new(1.0, 2.0, 3.0)));
    assert_eq!(sub.tag_point(0, 2), Some(Ge3DPoint::default()), "a frame without a file frame");
    assert!(Arc::ptr_eq(&sub.parent().unwrap(), &info));
    let refused = info.sub_model(1).unwrap();
    assert_eq!((refused.frame_count(), refused.lod_count, refused.materials.len()), (0, 1, 0));
    assert!(info.sub_model(2).is_none());
    assert!(info.parent().is_none());
    // the chain: the sub-model's transform, then the root's
    let chain = sub.chain_at(0);
    assert_eq!(chain.len(), 2);
    assert_eq!(chain[0].x(), 0.5);
}
