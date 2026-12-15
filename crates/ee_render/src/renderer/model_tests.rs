//! The models pass: its description with no device (the hierarchy walk, the level of detail, the mesh table, the
//! pieces, the state and piece words, the instanced runs) and its pixels on the fallback adapter.
// a mesh's level-of-detail ranges are a Vec of ranges (one range is a one-level mesh); the fake source's table rows
#![allow(clippy::single_range_in_vec_init, clippy::type_complexity)]

use super::capture;
use super::model_pass::{blend_factors, cull_face, ModelPass};
use super::models::*;
use super::sky_tests::{clear_depth, pixel};
use super::targets::FrameTargets;
use super::terrain::{DirectionalLight, Fog, TerrainSampler};
use super::test_gpu;
use super::textures::{AnimatedTextures, MaterialTexture, TextureStage, Textures};

const IDENTITY: [[f32; 4]; 4] =
    [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];

fn translate(x: f32) -> [[f32; 4]; 4] {
    let mut t = IDENTITY;
    t[0][3] = x;
    t
}

/// A fake hierarchy: model i's facts, its materials (per LOD the same), its sub-models, whether it is visible.
struct Fake {
    models: Vec<(ModelFacts, Vec<MaterialFacts<u32>>, Vec<usize>, bool)>,
    pixel_size: f32,
}

impl ModelSource for Fake {
    type Model = usize;
    type Texture = u32;
    fn facts(&mut self, model: usize) -> ModelFacts {
        self.models[model].0
    }
    fn visible(&mut self, model: usize, _: f32, _: &[[f32; 4]; 4]) -> bool {
        self.models[model].3
    }
    fn pixel_size(&mut self, _: usize, _: &[[f32; 4]; 4], _: f32) -> f32 {
        self.pixel_size
    }
    fn view_width(&mut self) -> f32 {
        800.0
    }
    fn material(&mut self, model: usize, index: u32, _: u32) -> MaterialFacts<u32> {
        self.models[model].1[index as usize]
    }
    fn sub_model(&mut self, model: usize, index: u32) -> usize {
        self.models[model].2[index as usize]
    }
}

fn facts(materials: u32, subs: u32, transform: [[f32; 4]; 4]) -> ModelFacts {
    ModelFacts {
        material_count: materials,
        lod_count: 3,
        sub_model_count: subs,
        frame_count: 4,
        scale: 1.0,
        opacity: 1.0,
        transform,
        ..ModelFacts::default()
    }
}

fn material(texture: u32, polygons: u32) -> MaterialFacts<u32> {
    MaterialFacts { texture, polygon_length: polygons, opacity: 1.0, color: [1.0; 3], ..MaterialFacts::default() }
}

#[test]
fn the_level_of_detail_follows_the_size_on_the_screen() {
    // the size's share (times 800 over the view's width, over the detail): 1 or more the finest, 0 the coarsest
    assert_eq!(level_of_detail(1.0, 800.0, 1.0, 3), 0);
    assert_eq!(level_of_detail(40.0, 800.0, 1.0, 3), 0, "past 1: the finest");
    assert_eq!(level_of_detail(0.0, 800.0, 1.0, 3), 2, "3 is past the last");
    assert_eq!(level_of_detail(0.5, 800.0, 1.0, 3), 2, "(1 - 0.5) x 3 = 1.5: ties to even, 2");
    assert_eq!(level_of_detail(0.75, 800.0, 1.0, 3), 1, "0.75 rounds to 1");
    assert_eq!(level_of_detail(0.5, 800.0, 0.5, 3), 0, "the detail halves the size needed");
    assert_eq!(level_of_detail(0.5, 1600.0, 1.0, 2), 1, "the view's width: 800 pixels the reference");
}

#[test]
fn the_walk_composes_transforms_and_skips_the_invisible_and_the_empty() {
    let mut fake = Fake {
        models: vec![
            // the root: two materials (one empty), two sub-models
            (facts(2, 2, translate(10.0)), vec![material(7, 4), material(8, 0)], vec![1, 2], true),
            // an invisible sub-model whose own sub-model is visible
            (facts(1, 1, translate(1.0)), vec![material(9, 2)], vec![3], false),
            (facts(1, 0, translate(2.0)), vec![material(10, 1)], vec![], true),
            (facts(1, 0, translate(3.0)), vec![material(11, 5)], vec![], true),
        ],
        pixel_size: 800.0,
    };
    let walked = model_pieces(&mut fake, 0, 1.0);
    let found: Vec<_> =
        walked.iter().map(|(path, w)| (path.clone(), w.model, w.material.texture, w.world[0][3])).collect();
    assert_eq!(
        found,
        vec![(vec![], 0, 7, 10.0), (vec![0, 0], 3, 11, 14.0), (vec![1], 2, 10, 12.0)],
        "the root's material, then depth first: the invisible sub-model's own sub-model at 10 + 1 + 3"
    );
    assert_eq!(walked[0].1.lod, 0, "the root's level from its size");
    assert_eq!(walked[1].1.lod, 0, "sub-models draw their first level");
}

#[test]
fn a_mesh_is_read_once_and_found_again_by_its_key() {
    let mut table = MeshTable::default();
    let key = MeshKey { name: b"tree".to_vec(), path: vec![], vertices: 3, frames: 1, polygons: 1, content_hash: 1 };
    let loads = std::cell::Cell::new(0);
    let load = || {
        loads.set(loads.get() + 1);
        MeshData { vertex_count: 3, frame_count: 1, indices: vec![0, 1, 2], lods: vec![0..3], ..MeshData::default() }
    };
    let a = table.id(key.clone(), load);
    let b = table.id(key.clone(), load);
    assert_eq!((a, loads.get()), (b, 1));
    let other = table.id(MeshKey { path: vec![0], ..key.clone() }, load);
    assert_ne!(a, other, "a sub-model is its own mesh");
    let same_counts_diff_content = table.id(MeshKey { content_hash: 2, ..key }, load);
    assert_ne!(a, same_counts_diff_content, "distinct geometry with same name and counts must not collide");
    assert_eq!(loads.get(), 3);
    assert!(table.take_data(a).is_some());
    assert!(table.take_data(a).is_none(), "taken once, by the upload");
    assert_eq!(table.get(a).map(|e| e.lods.clone()), Some(vec![0..3]), "the ranges stay");
    table.clear();
    assert!(table.is_empty() && table.get(a).is_none(), "clearing drops all meshes");
}

#[test]
fn stage_ops_address_modes_and_color_key_encode_cleanly() {
    assert_eq!(StageOp::from_ge(0), StageOp::Diffuse);
    assert_eq!(StageOp::from_ge(1), StageOp::Texture);
    assert_eq!(StageOp::from_ge(2), StageOp::Modulate);
    assert_eq!(StageOp::from_ge(3), StageOp::Modulate);
    assert_eq!(AddressMode::from_ge(0), AddressMode::Clamp);
    assert_eq!(AddressMode::from_ge(1), AddressMode::Mirror);
    assert_eq!(AddressMode::from_ge(2), AddressMode::Wrap);
    let keyed = ModelState { vertex_color: true, color_key: true, ..ModelState::default() };
    assert_eq!(state_words(&keyed)[12], 0b11, "bit 0 vertex_color, bit 1 color_key");
    let mut d = ModelDraws::default();
    let s = d.state(ModelState::default());
    let mesh = MeshTable::default().id(MeshKey::default(), MeshData::default);
    let base = ModelPiece {
        mesh,
        indices: 0..3,
        vertex_start: 0,
        frame: 0,
        next_frame: 0,
        fraction: 0.0,
        world: IDENTITY,
        texture: None,
        diffuse: [1.0; 4],
        ambient: [1.0; 3],
        specular: [0.0; 3],
        specular_power: 0.0,
        state: s,
        mip_map_bias: -1.0,
        address_mode: AddressMode::Wrap,
        color_mode: StageOp::Texture,
        alpha_mode: StageOp::Diffuse,
    };
    let w = piece_words(&base);
    assert_eq!(f32::from_bits(w[30]), -1.0);
    assert_eq!(w[31] & 3, StageOp::Texture.bits());
    assert_eq!((w[31] >> 2) & 3, StageOp::Diffuse.bits());
    d.pieces = vec![base.clone(), ModelPiece { address_mode: AddressMode::Clamp, ..base }];
    assert_eq!(instance_runs(&d), vec![0..1, 1..2], "different address modes split instanced runs");
}

#[test]
fn a_piece_is_the_material_s_range_in_its_level_with_its_frames_and_colours() {
    let mut table = MeshTable::default();
    let mesh = table.id(MeshKey::default(), || MeshData {
        vertex_count: 4,
        frame_count: 3,
        indices: vec![0; 30],
        lods: vec![0..18, 18..30],
        ..MeshData::default()
    });
    let entry = table.get(mesh).unwrap();
    let walked = WalkedPiece {
        model: 0usize,
        depth: 0,
        lod: 1,
        material: MaterialFacts {
            texture: 0u32,
            polygon_start: 1,
            polygon_length: 2,
            vertex_start: 2,
            opacity: 0.5,
            color: [1.0, 0.5, 0.25],
            ..MaterialFacts::default()
        },
        facts: ModelFacts { current_frame: 1, next_frame: 2, fraction: 0.25, opacity: 0.5, ..ModelFacts::default() },
        world: translate(5.0),
    };
    let p = piece(&walked, mesh, entry, None, 3).expect("a piece");
    assert_eq!(p.indices, 21..27, "LOD 1 from 18, polygon 1 of it, two polygons");
    assert_eq!((p.vertex_start, p.frame, p.next_frame, p.fraction), (2, 1, 2, 0.25));
    assert_eq!(p.diffuse, [1.0, 0.5, 0.25, 0.25], "the material's opacity times the model's");
    assert_eq!((p.ambient, p.state), ([1.0, 0.5, 0.25], 3));
    let still = WalkedPiece { facts: ModelFacts { fraction: 0.0, ..walked.facts }, ..walked };
    let p = piece(&still, mesh, entry, None, 0).unwrap();
    assert_eq!((p.next_frame, p.fraction), (1, 0.0), "no fraction: the frame alone");
    let past = WalkedPiece { material: MaterialFacts { polygon_length: 9, ..walked.material }, ..walked };
    assert_eq!(piece(&past, mesh, entry, None, 0), None, "past the level's indices");
}

#[test]
fn states_and_pieces_cross_to_the_gpu_as_words() {
    let state = ModelState {
        lighting: Some(Lighting {
            ambient: [0.25, 0.5, 0.75],
            lights: vec![ModelLight { diffuse: [1.0, 0.5, 0.0], specular: [0.2, 0.4, 0.6], to_light: [0.0, 0.0, 1.0] }],
        }),
        vertex_color: true,
        specular: true,
        fog: Some(Fog { start: 10.0, end: 20.0, color: [255, 0, 51] }),
        alpha_test: Some((Compare::Greater, 12.0)),
        ..ModelState::default()
    };
    let w = state_words(&state);
    let f = f32::from_bits;
    assert_eq!([f(w[0]), f(w[1]), f(w[2]), f(w[3])], [0.25, 0.5, 0.75, 1.0], "the ambient, lit");
    assert_eq!([f(w[4]), f(w[5]), f(w[6])], [10.0, 20.0, 1.0]);
    assert_eq!([f(w[8]), f(w[9]), f(w[10])], [1.0, 0.0, 0.2]);
    assert_eq!((w[12], w[13], w[14], f(w[15])), (0b101, 1, 5, 12.0));
    assert_eq!(
        [f(w[16]), f(w[17]), f(w[18]), f(w[20]), f(w[21]), f(w[22]), f(w[24]), f(w[25]), f(w[26])],
        [1.0, 0.5, 0.0, 0.2, 0.4, 0.6, 0.0, 0.0, 1.0]
    );
    assert_eq!(state_words(&ModelState::default())[3], 0, "unlit");
    assert_eq!(
        state_words(&ModelState { specular: true, ..ModelState::default() })[12] & 4,
        0,
        "specular bit off when unlit"
    );
    let p = ModelPiece {
        mesh: MeshTable::default().id(MeshKey::default(), MeshData::default),
        indices: 0..3,
        vertex_start: 0,
        frame: 0,
        next_frame: 1,
        fraction: 0.5,
        world: translate(7.0),
        texture: None,
        diffuse: [1.0, 0.0, 0.0, 0.5],
        ambient: [0.0, 1.0, 0.0],
        specular: [0.25, 0.5, 0.75],
        specular_power: 16.0,
        state: 4,
        mip_map_bias: -1.0,
        address_mode: AddressMode::Wrap,
        color_mode: StageOp::Modulate,
        alpha_mode: StageOp::Modulate,
    };
    let w = piece_words(&p);
    assert_eq!(f(w[12]), 7.0, "the translation column");
    assert_eq!(
        (f(w[19]), f(w[21]), f(w[24]), f(w[27]), f(w[28]), w[29], f(w[30])),
        (0.5, 1.0, 0.25, 16.0, 0.5, 4, -1.0)
    );
}

#[test]
fn like_pieces_in_a_row_are_one_instanced_draw() {
    let mut table = MeshTable::default();
    let a = table.id(MeshKey { name: b"a".to_vec(), ..MeshKey::default() }, MeshData::default);
    let b = table.id(MeshKey { name: b"b".to_vec(), ..MeshKey::default() }, MeshData::default);
    let mut d = ModelDraws::default();
    let opaque = d.state(ModelState::default());
    let added = d.state(ModelState { blend: Blend::Add, ..ModelState::default() });
    assert_eq!((opaque, added), (0, 1));
    assert_eq!(d.state(ModelState { blend: Blend::Add, ..ModelState::default() }), 1, "the same state again");
    let base = ModelPiece {
        mesh: a,
        indices: 0..3,
        vertex_start: 0,
        frame: 0,
        next_frame: 0,
        fraction: 0.0,
        world: IDENTITY,
        texture: None,
        diffuse: [1.0; 4],
        ambient: [1.0; 3],
        specular: [0.0; 3],
        specular_power: 0.0,
        state: opaque,
        mip_map_bias: 0.0,
        address_mode: AddressMode::Wrap,
        color_mode: StageOp::Modulate,
        alpha_mode: StageOp::Modulate,
    };
    d.pieces = vec![
        base.clone(),
        ModelPiece { world: translate(1.0), fraction: 0.5, ..base.clone() },
        ModelPiece { mesh: b, ..base.clone() },
        ModelPiece { mesh: b, frame: 1, ..base.clone() },
        ModelPiece { mesh: b, frame: 1, state: added, ..base.clone() },
        base.clone(),
    ];
    assert_eq!(instance_runs(&d), vec![0..2, 2..3, 3..4, 4..5, 5..6], "the order is kept: a returns as its own run");
}

#[test]
fn the_depth_and_the_blending_are_the_classic_s() {
    let d = Depth::from_ge(3, 2, (0.0, 1.0));
    assert_eq!((d.test, d.write), (Some(Compare::LessEqual), true), "test and write");
    let d = Depth::from_ge(2, 1, (0.0, 0.0));
    assert_eq!((d.test, d.write, d.range), (Some(Compare::Less), false, (0.0, 0.0)), "the rings: test only, in front");
    assert_eq!(Depth::from_ge(0, 2, (0.0, 1.0)).test, None, "off");
    assert_eq!(Compare::from_ge(6), Compare::Greater);
    assert_eq!(blend_factors(Blend::Add), (wgpu::BlendFactor::One, wgpu::BlendFactor::One));
    assert_eq!(blend_factors(Blend::Other(4, 5)), blend_factors(Blend::Alpha));
    assert_eq!(cull_face(1), Some(wgpu::Face::Back), "GE's clockwise culling: GX's back faces");
    assert_eq!(cull_face(0), None);
}

/// A unit square's two triangles in two frames: the second one 0.5 to the right.
fn square() -> MeshData {
    let corner = |x: f32, y: f32, dx: f32| ModelVertex {
        position: [x + dx, y, 0.0],
        normal: [0.0, 0.0, 1.0],
        color: 0xffff_ffff,
        uv: [x, y],
    };
    let frame = |dx| vec![corner(0.0, 0.0, dx), corner(1.0, 0.0, dx), corner(0.0, 1.0, dx), corner(1.0, 1.0, dx)];
    MeshData {
        vertex_count: 4,
        frame_count: 2,
        vertices: [frame(0.0), frame(0.5)].concat(),
        indices: vec![0, 1, 2, 1, 3, 2],
        lods: vec![0..6],
    }
}

#[test]
fn the_models_pass_draws_lit_blended_frames_with_the_scene_s_states() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = 8;
    let (color, depth) = test_gpu::target(&gpu, (size, size));
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (size, size),
        logical: (size, size),
    };
    let mut meshes = MeshTable::default();
    let mesh = meshes.id(MeshKey::default(), square);
    let mut textures = Textures::default();
    let mut pass = ModelPass::default();
    // the camera: world x, y over the target's -1..1 as 0..1, depth 0.5
    let mut d = ModelDraws {
        camera_inverse: IDENTITY,
        camera_to_clip: [[2.0, 0.0, 0.0, -1.0], [0.0, 2.0, 0.0, -1.0], [0.0, 0.0, 0.0, 0.5], [0.0, 0.0, 0.0, 1.0]],
        viewport: [0, 0, size, size],
        ..ModelDraws::default()
    };
    // lit: a quarter ambient plus a half light straight on, a red-orange material
    let lit = d.state(ModelState {
        lighting: Some(Lighting {
            ambient: [0.25; 3],
            lights: vec![DirectionalLight { diffuse: [0.5; 3], to_light: [0.0, 0.0, 1.0] }.into()],
        }),
        ..ModelState::default()
    });
    let piece = ModelPiece {
        mesh,
        indices: 0..6,
        vertex_start: 0,
        frame: 0,
        next_frame: 0,
        fraction: 0.0,
        world: IDENTITY,
        texture: None,
        diffuse: [1.0, 0.5, 0.0, 1.0],
        ambient: [1.0, 0.5, 0.0],
        specular: [0.0; 3],
        specular_power: 0.0,
        state: lit,
        mip_map_bias: 0.0,
        address_mode: AddressMode::Wrap,
        color_mode: StageOp::Modulate,
        alpha_mode: StageOp::Modulate,
    };
    d.pieces = vec![piece.clone()];
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]); // blue (BGRA)
    clear_depth(&gpu, &depth_view, 1.0);
    let sampler = TerrainSampler::default();
    assert_eq!(pass.draw(&d, sampler, &mut meshes, &mut textures, &targets), 1);
    assert!(pass.holds(mesh) && meshes.take_data(mesh).is_none(), "uploaded once");
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    // (0.25 + 0.5) x (1, 0.5, 0) = (0.75, 0.375, 0): (191, 96, 0)
    let p = pixel(&pixels, size, 2, 4);
    let near = |a: u8, b: i32| (i32::from(a) - b).abs() <= 1;
    assert!(near(p[2], 191) && near(p[1], 96) && p[0] == 0, "{p:?}");

    // half way to frame 1 (0.25 right): the left quarter shows the blue below; the depth written hides a later piece
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    d.pieces = vec![ModelPiece { next_frame: 1, fraction: 0.5, ..piece.clone() }];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, size, 0, 4), [255, 0, 0, 255], "blended to the right: the left column uncovered");
    assert!(near(pixel(&pixels, size, 7, 4)[2], 191), "covered");

    // unlit and added: the vertex colour (white) alone, added over what is there; no depth write
    let added = d.state(ModelState {
        blend: Blend::Add,
        depth: Depth { test: Some(Compare::LessEqual), write: false, range: (0.0, 1.0) },
        ..ModelState::default()
    });
    test_gpu::fill(&gpu, &color, [0, 0, 64, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    d.pieces = vec![ModelPiece { state: added, diffuse: [0.0; 4], ..piece.clone() }];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, size, 4, 4), [255, 255, 255, 255], "white added: saturated; the material ignored");

    // the alpha test: alpha 0.25 (64) against greater than 128 discards
    let tested = d.state(ModelState {
        lighting: Some(Lighting::default()),
        alpha_test: Some((Compare::Greater, 128.0)),
        ..ModelState::default()
    });
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    d.pieces = vec![ModelPiece { state: tested, diffuse: [1.0, 1.0, 1.0, 0.25], ..piece.clone() }];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, size, 4, 4), [255, 0, 0, 255], "discarded");

    // the depth range 0..0 (the rings' and bars'): in front of a nearer depth, drawn without writing
    let front = d.state(ModelState {
        depth: Depth { test: Some(Compare::Less), write: false, range: (0.0, 0.0) },
        ..ModelState::default()
    });
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 0.1);
    d.pieces = vec![ModelPiece { state: front, ..piece.clone() }];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, size, 4, 4), [255, 255, 255, 255], "drawn in front");

    // two like pieces: one instanced draw
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    let half = |x: f32| ModelPiece {
        world: [[0.5, 0.0, 0.0, x], [0.0, 1.0, 0.0, 0.0], IDENTITY[2], IDENTITY[3]],
        ..piece.clone()
    };
    d.pieces = vec![half(0.0), half(0.5)];
    assert_eq!(pass.draw(&d, sampler, &mut meshes, &mut textures, &targets), 1, "one draw call");
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert!(near(pixel(&pixels, size, 1, 4)[2], 191) && near(pixel(&pixels, size, 6, 4)[2], 191));

    // colour key: a textured piece with alpha == 0 discards even when alpha testing is off
    let tex_zero_alpha = textures.insert(
        super::textures::Image { width: 1, height: 1, rgba: vec![255, 255, 255, 0] },
        super::textures::TextureLoad::default(),
    );
    let keyed = d.state(ModelState {
        color_key: true,
        blend: Blend::Other(1, 0), // One, Zero: without discard this would overwrite blue with white
        ..ModelState::default()
    });
    test_gpu::fill(&gpu, &color, [255, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    d.pieces = vec![ModelPiece { state: keyed, texture: Some(tex_zero_alpha), ..piece.clone() }];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let pixels = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("a read-back");
    assert_eq!(pixel(&pixels, size, 4, 4), [255, 0, 0, 255], "colour-keyed texel discarded");

    // clear_meshes drops GPU meshes cleanly
    pass.clear_meshes();
    assert!(!pass.holds(mesh), "cleared from GPU");
}

#[test]
fn specular_highlight_matches_classic_blinn_phong_arithmetic() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = 8;
    let (color, depth) = test_gpu::target(&gpu, (size, size));
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (size, size),
        logical: (size, size),
    };
    let mut meshes = MeshTable::default();
    let mut textures = Textures::default();
    let mut pass = ModelPass::default();
    // Normal pointing straight towards GE camera viewer (0, -1, 0), so N = (0, -1, 0), L = (0, -1, 0),
    // H = normalize(L + V) = (0, -1, 0), dot(N, H) = 1.0 -> full specular highlight.
    // Also test angled normal N = (0, -0.70710678, 0.70710678) with L = (0, 0, 1):
    // H = normalize((0, 0, 1) + (0, -1, 0)) = (0, -0.70710678, 0.70710678) == N -> dot(N, H) = 1.0,
    // while dot(N, L) = 0.70710678 (> 0). With power = 2.0 and angled N2 = (0, -1, 0), dot(N2, H) = 0.70710678 -> pow^2 = 0.5!
    let s = std::f32::consts::FRAC_1_SQRT_2;
    let make_quad = |normal: [f32; 3]| {
        let v = |x, y| ModelVertex { position: [x, y, 0.0], normal, color: 0xffff_ffff, uv: [0.0, 0.0] };
        MeshData {
            vertex_count: 4,
            frame_count: 1,
            vertices: vec![v(0.0, 0.0), v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)],
            indices: vec![0, 1, 2, 0, 2, 3],
            lods: vec![0..6],
        }
    };
    let mesh_peak = meshes.id(
        MeshKey {
            name: b"spec_peak".to_vec(),
            vertices: 4,
            frames: 1,
            polygons: 2,
            content_hash: 1,
            ..Default::default()
        },
        || make_quad([0.0, -s, s]),
    );
    let mut d = ModelDraws {
        camera_inverse: IDENTITY,
        camera_to_clip: [[2.0, 0.0, 0.0, -1.0], [0.0, 2.0, 0.0, -1.0], [0.0, 0.0, 0.0, 0.5], [0.0, 0.0, 0.0, 1.0]],
        viewport: [0, 0, size, size],
        ..ModelDraws::default()
    };
    // Light from (0, 0, 1) with diffuse = 0 and specular = (0.0, 1.0, 0.5); ambient = (0.2, 0.0, 0.0)
    // Material diffuse = ambient = (1.0, 0.0, 0.0), specular = (0.0, 0.5, 1.0), power = 4.0
    // At N = (0, -s, s) == H: ndl = s > 0, ndh = 1.0 -> spec = (0.0, 0.5, 0.5), base = (0.2, 0.0, 0.0)
    // Result RGB = (0.2, 0.5, 0.5) -> BGRA ~ (128, 128, 51, 255)
    let spec_on = d.state(ModelState {
        lighting: Some(Lighting {
            ambient: [0.2, 0.0, 0.0],
            lights: vec![ModelLight { diffuse: [0.0; 3], specular: [0.0, 1.0, 0.5], to_light: [0.0, 0.0, 1.0] }],
        }),
        specular: true,
        ..ModelState::default()
    });
    let spec_off = d.state(ModelState {
        lighting: Some(Lighting {
            ambient: [0.2, 0.0, 0.0],
            lights: vec![ModelLight { diffuse: [0.0; 3], specular: [0.0, 1.0, 0.5], to_light: [0.0, 0.0, 1.0] }],
        }),
        specular: false,
        ..ModelState::default()
    });
    let piece = ModelPiece {
        mesh: mesh_peak,
        indices: 0..6,
        vertex_start: 0,
        frame: 0,
        next_frame: 0,
        fraction: 0.0,
        world: IDENTITY,
        texture: None,
        diffuse: [1.0, 0.0, 0.0, 1.0],
        ambient: [1.0, 0.0, 0.0],
        specular: [0.0, 0.5, 1.0],
        specular_power: 4.0,
        state: spec_on,
        mip_map_bias: 0.0,
        address_mode: AddressMode::Wrap,
        color_mode: StageOp::Modulate,
        alpha_mode: StageOp::Modulate,
    };
    let sampler = TerrainSampler::default();
    let near = |a: u8, b: i32| (i32::from(a) - b).abs() <= 2;

    // Specular ON: RGB = (0.2, 0.5, 0.5) -> BGRA = (128, 128, 51, 255)
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    d.pieces = vec![piece.clone()];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("read-back");
    let p = pixel(&px, size, 4, 4);
    assert!(near(p[2], 51) && near(p[1], 128) && near(p[0], 128), "specular ON expected ~(128,128,51), got {p:?}");

    // Specular OFF: RGB = (0.2, 0.0, 0.0) -> BGRA = (0, 0, 51, 255)
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    d.pieces = vec![ModelPiece { state: spec_off, ..piece }];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("read-back");
    let p = pixel(&px, size, 4, 4);
    assert!(near(p[2], 51) && p[1] == 0 && p[0] == 0, "specular OFF expected ~(0,0,51), got {p:?}");
}

fn gltf_base64(data: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::new();
    for chunk in data.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (chunk.get(1).copied().unwrap_or(0) as u32) << 8
            | chunk.get(2).copied().unwrap_or(0) as u32;
        out.push(ALPHABET[(n >> 18) as usize & 63] as char);
        out.push(ALPHABET[(n >> 12) as usize & 63] as char);
        if chunk.len() > 1 {
            out.push(ALPHABET[(n >> 6) as usize & 63] as char);
        }
        if chunk.len() > 2 {
            out.push(ALPHABET[n as usize & 63] as char);
        }
    }
    out
}

/// Builds a glTF 2.0 model with a root mesh (2 materials = 2 triangles, 2 frames via morph target) and a child
/// sub-model mesh. In glTF Y-up space, under the AXES Z-up->Y-up wrapper `[1,0,0,0, 0,0,-1,0, 0,1,0,0, 0,0,0,1]`,
/// vertex `(x, y, z)` in glTF becomes `(x, -z, y)` in GE Z-up space.
fn multi_material_hierarchy_gltf() -> Vec<u8> {
    let mut bin = Vec::new();
    let push_f32 = |buf: &mut Vec<u8>, vals: &[f32]| {
        for &v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    };
    let push_u16 = |buf: &mut Vec<u8>, vals: &[u16]| {
        for &v in vals {
            buf.extend_from_slice(&v.to_le_bytes());
        }
    };

    // Primitive 0 (left half quad: 2 triangles covering x in [0.0, 0.5], y in [0.0, 1.0], z = 0.0)
    let p0_pos_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 1.0, 0.0, 0.0, 1.0, 0.0]);
    let p0_nrm_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let p0_uv_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]);
    // Morph target delta: shift +0.5 along X for frame 1
    let p0_morph_off = bin.len();
    push_f32(&mut bin, &[0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 0.0, 0.0, 0.5, 0.0, 0.0]);
    let p0_idx_off = bin.len();
    push_u16(&mut bin, &[0, 1, 2, 0, 2, 3]);

    // Primitive 1 (right half quad: x in [0.5, 1.0], y in [0.0, 1.0], z = 0.0)
    let p1_pos_off = bin.len();
    push_f32(&mut bin, &[0.5, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 1.0, 0.0, 0.5, 1.0, 0.0]);
    let p1_nrm_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let p1_uv_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 1.0, 1.0, 0.0, 1.0]);
    // Morph target delta: 0 for primitive 1
    let p1_morph_off = bin.len();
    push_f32(&mut bin, &[0.0; 12]);
    let p1_idx_off = bin.len();
    push_u16(&mut bin, &[0, 1, 2, 0, 2, 3]);

    // Child sub-model triangle
    let c_pos_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0]);
    let c_nrm_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let c_uv_off = bin.len();
    push_f32(&mut bin, &[0.0, 0.0, 1.0, 0.0, 0.0, 1.0]);
    let c_idx_off = bin.len();
    push_u16(&mut bin, &[0, 1, 2]);
    bin.extend_from_slice(&[0, 0]); // pad to 4-byte alignment

    let total_len = bin.len();
    let b64 = gltf_base64(&bin);
    format!(
        concat!(
            r#"{{"asset":{{"version":"2.0"}},"scene":0,"scenes":[{{"nodes":[0]}}],"#,
            r#""nodes":["#,
            r#"{{"name":"axes","matrix":[1,0,0,0,0,0,-1,0,0,1,0,0,0,0,0,1],"children":[1]}},"#,
            r#"{{"name":"root.001","mesh":0,"children":[2]}},"#,
            r#"{{"name":"child_part","mesh":1}}"#,
            r#"],"#,
            r#""meshes":["#,
            r#"{{"primitives":["#,
            r#"{{"attributes":{{"POSITION":0,"NORMAL":1,"TEXCOORD_0":2}},"indices":4,"material":0,"targets":[{{"POSITION":3}}]}},"#,
            r#"{{"attributes":{{"POSITION":5,"NORMAL":6,"TEXCOORD_0":7}},"indices":9,"material":1,"targets":[{{"POSITION":8}}]}}"#,
            r#"]}},"#,
            r#"{{"primitives":[{{"attributes":{{"POSITION":10,"NORMAL":11,"TEXCOORD_0":12}},"indices":13,"material":0}}]}}"#,
            r#"],"#,
            r#""materials":["#,
            r#"{{"name":"mat_a","pbrMetallicRoughness":{{"baseColorTexture":{{"index":0}}}},"extras":{{"ee_textureIndex":3}}}},"#,
            r#"{{"name":"mat_b","pbrMetallicRoughness":{{"baseColorTexture":{{"index":1}}}},"extras":{{"ee_textureIndex":5}}}}"#,
            r#"],"#,
            r#""textures":[{{"source":0}},{{"source":1}}],"#,
            r#""images":[{{"uri":"tex_a.png"}},{{"uri":"tex_b.png"}}],"#,
            r#""accessors":["#,
            r#"{{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":1,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":2,"componentType":5126,"count":4,"type":"VEC2"}},"#,
            r#"{{"bufferView":3,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":4,"componentType":5123,"count":6,"type":"SCALAR"}},"#,
            r#"{{"bufferView":5,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":6,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":7,"componentType":5126,"count":4,"type":"VEC2"}},"#,
            r#"{{"bufferView":8,"componentType":5126,"count":4,"type":"VEC3"}},"#,
            r#"{{"bufferView":9,"componentType":5123,"count":6,"type":"SCALAR"}},"#,
            r#"{{"bufferView":10,"componentType":5126,"count":3,"type":"VEC3"}},"#,
            r#"{{"bufferView":11,"componentType":5126,"count":3,"type":"VEC3"}},"#,
            r#"{{"bufferView":12,"componentType":5126,"count":3,"type":"VEC2"}},"#,
            r#"{{"bufferView":13,"componentType":5123,"count":3,"type":"SCALAR"}}"#,
            r#"],"#,
            r#""bufferViews":["#,
            r#"{{"buffer":0,"byteOffset":{p0_pos_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p0_nrm_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p0_uv_off},"byteLength":32}},"#,
            r#"{{"buffer":0,"byteOffset":{p0_morph_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p0_idx_off},"byteLength":12}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_pos_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_nrm_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_uv_off},"byteLength":32}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_morph_off},"byteLength":48}},"#,
            r#"{{"buffer":0,"byteOffset":{p1_idx_off},"byteLength":12}},"#,
            r#"{{"buffer":0,"byteOffset":{c_pos_off},"byteLength":36}},"#,
            r#"{{"buffer":0,"byteOffset":{c_nrm_off},"byteLength":36}},"#,
            r#"{{"buffer":0,"byteOffset":{c_uv_off},"byteLength":24}},"#,
            r#"{{"buffer":0,"byteOffset":{c_idx_off},"byteLength":6}}"#,
            r#"],"#,
            r#""buffers":[{{"byteLength":{total_len},"uri":"data:application/octet-stream;base64,{b64}"}}]}}"#
        ),
        p0_pos_off = p0_pos_off,
        p0_nrm_off = p0_nrm_off,
        p0_uv_off = p0_uv_off,
        p0_morph_off = p0_morph_off,
        p0_idx_off = p0_idx_off,
        p1_pos_off = p1_pos_off,
        p1_nrm_off = p1_nrm_off,
        p1_uv_off = p1_uv_off,
        p1_morph_off = p1_morph_off,
        p1_idx_off = p1_idx_off,
        c_pos_off = c_pos_off,
        c_nrm_off = c_nrm_off,
        c_uv_off = c_uv_off,
        c_idx_off = c_idx_off,
        total_len = total_len,
        b64 = b64,
    )
    .into_bytes()
}

#[test]
fn gltf_loads_multi_material_morph_and_submodel_into_meshtable() {
    let bytes = multi_material_hierarchy_gltf();
    let mut table = MeshTable::default();
    let loaded = table.load_gltf(&bytes, None, &[]).expect("valid glTF loads straight into MeshTable");

    assert_eq!(loaded.mesh_count(), 2, "root + 1 sub-model");
    assert_eq!(table.len(), 2);
    assert_eq!(loaded.root.name, b"root");
    assert_eq!(loaded.root.key.path, Vec::<u32>::new());
    assert_eq!(loaded.root.frame_count, 2);
    assert_eq!(loaded.root.vertex_count, 8);
    assert_eq!(loaded.root.lods, vec![0..12]);
    assert!(table.contains_key(&loaded.root.key));

    // Materials: 2 primitives, 2 triangles each
    assert_eq!(loaded.root.materials.len(), 2);
    assert_eq!(loaded.root.materials[0].name, b"mat_a");
    assert_eq!(loaded.root.materials[0].texture_filename, b"tex_a");
    assert_eq!(loaded.root.materials[0].texture_index, 3);
    assert_eq!(loaded.root.materials[0].lod_ranges, vec![(0, 2)]);
    assert_eq!((loaded.root.materials[0].vertex_start, loaded.root.materials[0].vertex_count), (0, 4));

    assert_eq!(loaded.root.materials[1].name, b"mat_b");
    assert_eq!(loaded.root.materials[1].texture_filename, b"tex_b");
    assert_eq!(loaded.root.materials[1].texture_index, 5);
    assert_eq!(loaded.root.materials[1].lod_ranges, vec![(2, 2)]);
    assert_eq!((loaded.root.materials[1].vertex_start, loaded.root.materials[1].vertex_count), (4, 4));

    // Sub-model hierarchy
    let child = loaded.node_at(&[0]).expect("sub-model at [0]");
    assert_eq!(child.name, b"child_part");
    assert_eq!(child.key.path, vec![0]);
    assert_eq!(child.vertex_count, 3);
    assert!(loaded.node_at(&[1]).is_none());

    // Re-loading the same glTF reuses cached MeshIds without duplicating entries
    let again = table.load_gltf(&bytes, None, &[]).expect("second load hits cache");
    assert_eq!(again.root.mesh, loaded.root.mesh);
    assert_eq!(again.node_at(&[0]).unwrap().mesh, child.mesh);
    assert_eq!(table.len(), 2);

    // Inspect decoded MeshData: frame 0 vs frame 1 morph target
    let data = table.take_data(loaded.root.mesh).expect("root data present");
    assert_eq!(data.vertices.len(), 16, "8 vertices x 2 frames");
    assert_eq!(data.vertices[0].position, [0.0, 0.0, 0.0]);
    assert_eq!(data.vertices[0].color, 0xffff_ffff);
    assert_eq!(data.vertices[0].normal, [0.0, 0.0, 1.0]);
    assert_eq!(data.vertices[1].uv, [1.0, 0.0]);
    // Frame 1 vertex 0 shifted by +0.5 along X
    assert_eq!(data.vertices[8].position, [0.5, 0.0, 0.0]);
    // Material 1 vertices (4..8) have zero morph delta
    assert_eq!(data.vertices[4].position, [0.5, 0.0, 0.0]);
    assert_eq!(data.vertices[12].position, [0.5, 0.0, 0.0]);

    // Malformed glTF is refused cleanly
    assert!(table.load_gltf(b"not a gltf", None, &[]).is_err());
}

#[test]
fn gltf_shared_frames_lods_and_engine_preload_behavior() {
    use super::gltf_mesh::cem_to_mesh;
    use super::Renderer;
    use crate::ge::model_store::{CemFrame, CemMaterial, CemModel, CemPolygons, Counts};
    use ee_base::math::types::{Ge3DPoint, GeVector};

    // Shared frame test: frame 0 aliases frame 1 (`shared = [(0, 1)]`)
    let bytes = multi_material_hierarchy_gltf();
    let mut table = MeshTable::default();
    let loaded = table.load_gltf(&bytes, None, &[(0, 1)]).expect("shared-frame glTF loads");
    let data = table.take_data(loaded.root.mesh).expect("data");
    // Frame 0 aliased to frame 1: both frame 0 and frame 1 have frame 1's morphed vertex 0 (x = 0.5)
    assert_eq!(data.vertices[0].position, [0.5, 0.0, 0.0]);
    assert_eq!(data.vertices[8].position, [0.5, 0.0, 0.0]);

    // Multi-LOD CemModel conversion
    let cem = CemModel {
        result: 0,
        counts: Some(Counts { polygon: 2, vertex: 4, tag_point: 0, material: 1, frame: 1, sub_model: 0, lod: 2 }),
        name: b"lod_test".to_vec(),
        center: vec![0.5, 0.5, 0.0],
        lods: vec![
            CemPolygons { created: None, indices: vec![0, 1, 2, 0, 2, 3] },
            CemPolygons { created: Some(1), indices: vec![0, 1, 3] },
        ],
        materials: vec![CemMaterial {
            name: b"m0".to_vec(),
            values: vec![1, 0, 2, 0, 1, 0, 4],
            texture_filename: b"t0".to_vec(),
        }],
        tag_point_names: vec![],
        frames: vec![CemFrame {
            radius: Some(1.0),
            target: 0,
            points: vec![
                Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 },
                Ge3DPoint { x: 1.0, y: 0.0, z: 0.0 },
                Ge3DPoint { x: 1.0, y: 1.0, z: 0.0 },
                Ge3DPoint { x: 0.0, y: 1.0, z: 0.0 },
            ],
            normals: vec![GeVector { x: 0.0, y: 0.0, z: 1.0 }; 4],
            uvs: vec![[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]],
            tag_points: vec![],
            transform: vec![],
            bbox: vec![],
        }],
        sub_models: vec![],
    };
    let (key, mesh_data) = cem_to_mesh(&cem, &[], &[]).expect("multi-LOD cem_to_mesh");
    assert_eq!(mesh_data.lods, vec![0..6, 6..9]);
    assert_eq!(mesh_data.indices, vec![0, 1, 2, 0, 2, 3, 0, 1, 3]);

    // Renderer::preload_cem_model preloads straight into MeshTable
    let mut wgpu_ren = Renderer::new();
    let preloaded = wgpu_ren.preload_cem_model(&cem, &[]).expect("Wgpu preloads straight into MeshTable");
    assert_eq!(preloaded.root.key, key);
    assert_eq!(preloaded.root.lods, vec![0..6, 6..9]);
    assert_eq!(preloaded.root.materials[0].lod_ranges, vec![(0, 2), (0, 1)]);
}

#[test]
fn gltf_loaded_directly_renders_on_gpu_with_frame_blending() {
    let Some(gpu) = test_gpu::fallback() else { return };
    let size = 16;
    let (color, depth) = test_gpu::target(&gpu, (size, size));
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (size, size),
        logical: (size, size),
    };

    // Load glTF directly into MeshTable (no model cache meshes)
    let bytes = multi_material_hierarchy_gltf();
    let mut meshes = MeshTable::default();
    let mut textures = Textures::default();
    let mut pass = ModelPass::default();
    let loaded = meshes.load_gltf(&bytes, None, &[]).expect("direct glTF load");
    let root = &loaded.root;
    let mat0 = &root.materials[0];
    let mat1 = &root.materials[1];

    let mut d = ModelDraws {
        camera_inverse: IDENTITY,
        camera_to_clip: [[2.0, 0.0, 0.0, -1.0], [0.0, 2.0, 0.0, -1.0], [0.0, 0.0, 0.0, 0.5], [0.0, 0.0, 0.0, 1.0]],
        viewport: [0, 0, size, size],
        ..ModelDraws::default()
    };
    let lit = d.state(ModelState {
        lighting: Some(Lighting { ambient: [1.0, 1.0, 1.0], lights: vec![] }),
        ..ModelState::default()
    });
    let make_piece = |mat: &super::gltf_mesh::LoadedMaterial, rgb: [f32; 3], frame: u32, next_frame: u32, frac: f32| {
        let (poly_start, poly_len) = mat.lod_ranges[0];
        let start = root.lods[0].start + poly_start * 3;
        let end = start + poly_len * 3;
        ModelPiece {
            mesh: root.mesh,
            indices: start..end,
            vertex_start: mat.vertex_start,
            frame,
            next_frame,
            fraction: frac,
            world: IDENTITY,
            texture: None,
            diffuse: [rgb[0], rgb[1], rgb[2], 1.0],
            ambient: rgb,
            specular: [0.0; 3],
            specular_power: 0.0,
            state: lit,
            mip_map_bias: 0.0,
            address_mode: AddressMode::Wrap,
            color_mode: StageOp::Diffuse,
            alpha_mode: StageOp::Diffuse,
        }
    };
    let sampler = TerrainSampler::default();

    // 1. Multi-material frame 0: mat0 (red) on left half, mat1 (green) on right half
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    d.pieces = vec![make_piece(mat0, [1.0, 0.0, 0.0], 0, 0, 0.0), make_piece(mat1, [0.0, 1.0, 0.0], 0, 0, 0.0)];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("read-back");
    assert_eq!(pixel(&px, size, 3, 8), [0, 0, 255, 255], "mat0 red on left half (BGRA)");
    assert_eq!(pixel(&px, size, 12, 8), [0, 255, 0, 255], "mat1 green on right half (BGRA)");

    // 2. Frame 1 morph target on mat0 alone: shifts +0.5 along X -> right half red, left half black
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    d.pieces = vec![make_piece(mat0, [1.0, 0.0, 0.0], 1, 1, 0.0)];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("read-back");
    assert_eq!(pixel(&px, size, 3, 8), [0, 0, 0, 255], "left half clear at frame 1");
    assert_eq!(pixel(&px, size, 12, 8), [0, 0, 255, 255], "right half red at frame 1");

    // 3. GPU frame blending (frame 0 -> 1, fraction = 0.5): spans x in [0.25, 0.75] -> center red, edges black
    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    d.pieces = vec![make_piece(mat0, [1.0, 0.0, 0.0], 0, 1, 0.5)];
    pass.draw(&d, sampler, &mut meshes, &mut textures, &targets);
    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("read-back");
    assert_eq!(pixel(&px, size, 1, 8), [0, 0, 0, 255], "far left clear at fraction 0.5");
    assert_eq!(pixel(&px, size, 8, 8), [0, 0, 255, 255], "center red at fraction 0.5");
    assert_eq!(pixel(&px, size, 14, 8), [0, 0, 0, 255], "far right clear at fraction 0.5");
}

fn unit_quad_mesh(
    table: &mut MeshTable,
    name: &[u8],
    lods_tris: &[u32],
) -> (MeshId, MeshKey, Vec<std::ops::Range<u32>>) {
    let vertices = vec![
        ModelVertex { position: [0.0, 0.0, 0.0], normal: [0.0, 0.0, 1.0], color: 0xffff_ffff, uv: [0.0, 0.0] },
        ModelVertex { position: [1.0, 0.0, 0.0], normal: [0.0, 0.0, 1.0], color: 0xffff_ffff, uv: [1.0, 0.0] },
        ModelVertex { position: [1.0, 1.0, 0.0], normal: [0.0, 0.0, 1.0], color: 0xffff_ffff, uv: [1.0, 1.0] },
        ModelVertex { position: [0.0, 1.0, 0.0], normal: [0.0, 0.0, 1.0], color: 0xffff_ffff, uv: [0.0, 1.0] },
    ];
    let mut indices = Vec::new();
    let mut lods = Vec::new();
    for &tris in lods_tris {
        let start = indices.len() as u32;
        for _ in 0..tris {
            indices.extend_from_slice(&[0, 1, 2]);
        }
        lods.push(start..indices.len() as u32);
    }
    let mut h = MeshHasher::default();
    for &b in name {
        h.write_u32(u32::from(b));
    }
    for &t in lods_tris {
        h.write_u32(t);
    }
    let key = MeshKey {
        name: name.to_vec(),
        path: vec![],
        vertices: 4,
        frames: 1,
        polygons: lods_tris.first().copied().unwrap_or(0),
        content_hash: h.finish(),
    };
    let data = MeshData { vertex_count: 4, frame_count: 1, vertices, indices, lods: lods.clone() };
    let id = table.id(key.clone(), || data);
    (id, key, lods)
}

#[test]
fn model_store_multi_node_hierarchy_walk_composes_transforms_and_culls_without_gemodel() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::model_store::{ModelDrawState, ModelStore, ModelView};

    let mut meshes = MeshTable::default();
    let (m_root, k_root, l_root) = unit_quad_mesh(&mut meshes, b"root", &[4]);
    let (m_hidden, k_hidden, l_hidden) = unit_quad_mesh(&mut meshes, b"hidden", &[2]);
    let (m_grand, k_grand, l_grand) = unit_quad_mesh(&mut meshes, b"grand", &[3]);
    let (m_sib, k_sib, l_sib) = unit_quad_mesh(&mut meshes, b"sib", &[1]);

    let make_node = |mesh, key, lods, center, radius, tx, mats, subs| LoadedNode {
        mesh,
        key,
        name: vec![],
        center,
        frame_radii: vec![radius],
        frame_boxes: vec![ModelBounds::UNIT],
        internal_transforms: vec![translate(tx)],
        lods,
        materials: mats,
        frame_count: 1,
        vertex_count: 4,
        sub_models: subs,
    };

    // Root at y=50 (visible), child 0 shifted behind camera (y=-1000 -> invisible) with grandchild shifted back into view,
    // child 1 visible. Root has 2 materials (second has 0 polygons -> skipped).
    let mut behind = translate(1.0);
    behind[1][3] = -1000.0;
    let mut back_in = translate(3.0);
    back_in[1][3] = 1000.0;

    let grandchild = make_node(
        m_grand,
        k_grand,
        l_grand,
        [0.0, 0.0, 0.0],
        2.0,
        3.0,
        vec![LoadedMaterial { lod_ranges: vec![(0, 3)], diffuse: [0.2, 0.4, 0.8], ..LoadedMaterial::default() }],
        vec![],
    );
    let mut hidden_child = make_node(
        m_hidden,
        k_hidden,
        l_hidden,
        [0.0, 0.0, 0.0],
        1.0,
        1.0,
        vec![LoadedMaterial { lod_ranges: vec![(0, 2)], ..LoadedMaterial::default() }],
        vec![grandchild],
    );
    hidden_child.internal_transforms[0] = behind;
    hidden_child.sub_models[0].internal_transforms[0] = back_in;

    let sibling = make_node(
        m_sib,
        k_sib,
        l_sib,
        [0.0, 0.0, 0.0],
        2.0,
        2.0,
        vec![LoadedMaterial { lod_ranges: vec![(0, 1)], diffuse: [0.0, 1.0, 0.0], ..LoadedMaterial::default() }],
        vec![],
    );

    let mut root_xf = translate(10.0);
    root_xf[1][3] = 50.0;
    let mut root = make_node(
        m_root,
        k_root,
        l_root,
        [0.0, 0.0, 0.0],
        5.0,
        10.0,
        vec![
            LoadedMaterial { lod_ranges: vec![(0, 4)], diffuse: [1.0, 0.0, 0.0], ..LoadedMaterial::default() },
            LoadedMaterial { lod_ranges: vec![(0, 0)], ..LoadedMaterial::default() },
        ],
        vec![hidden_child, sibling],
    );
    root.internal_transforms[0] = root_xf;

    let mut store = ModelStore::default();
    let model_id = store.insert(LoadedModel { root });
    let view = ModelView::default();
    let mut dest = ModelDraws::default();

    // Walk using internal_transforms directly (world_transform: None) — zero GEModel!
    let emitted = store
        .record_model(
            model_id,
            &ModelDrawState::default(),
            &view,
            1.0,
            ModelState::default(),
            &meshes,
            &AnimatedTextures::default(),
            &mut dest,
        )
        .expect("model registered");
    assert_eq!(emitted, 3, "root mat0, grandchild (through invisible child 0), sibling");
    assert_eq!(dest.pieces[0].mesh, m_root);
    assert_eq!(dest.pieces[0].world[0][3], 10.0);
    assert_eq!(dest.pieces[0].diffuse, [1.0, 0.0, 0.0, 1.0]);

    assert_eq!(dest.pieces[1].mesh, m_grand);
    assert_eq!(dest.pieces[1].world[0][3], 14.0, "10 + 1 + 3 composed through invisible parent");
    assert_eq!(dest.pieces[1].world[1][3], 50.0, "50 - 1000 + 1000");
    assert_eq!(dest.pieces[1].diffuse, [0.2, 0.4, 0.8, 1.0]);

    assert_eq!(dest.pieces[2].mesh, m_sib);
    assert_eq!(dest.pieces[2].world[0][3], 12.0, "10 + 2");
    assert_eq!(dest.pieces[2].diffuse, [0.0, 1.0, 0.0, 1.0]);
}

#[test]
fn model_store_lod_selection_and_orthographic_culling() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::model_store::{ModelDrawState, ModelStore, ModelView};

    let mut meshes = MeshTable::default();
    // 3 LODs on root (4, 2, 1 triangles) and 2 LODs on sub-model (3, 1 triangles)
    let (m_root, k_root, l_root) = unit_quad_mesh(&mut meshes, b"lod_root", &[4, 2, 1]);
    let (m_sub, k_sub, l_sub) = unit_quad_mesh(&mut meshes, b"lod_sub", &[3, 1]);

    let sub = LoadedNode {
        mesh: m_sub,
        key: k_sub,
        name: b"sub".to_vec(),
        center: [0.0; 3],
        frame_radii: vec![1.0],
        frame_boxes: vec![ModelBounds { min: [-1.0, -1.0, -1.0], max: [1.0, 1.0, 1.0] }],
        internal_transforms: vec![IDENTITY],
        lods: l_sub,
        materials: vec![LoadedMaterial { lod_ranges: vec![(0, 3), (0, 1)], ..LoadedMaterial::default() }],
        frame_count: 1,
        vertex_count: 4,
        sub_models: vec![],
    };
    let root = LoadedNode {
        mesh: m_root,
        key: k_root,
        name: b"root".to_vec(),
        center: [0.0; 3],
        frame_radii: vec![10.0],
        frame_boxes: vec![ModelBounds { min: [-1.0, -1.0, -1.0], max: [1.0, 1.0, 1.0] }],
        internal_transforms: vec![IDENTITY],
        lods: l_root.clone(),
        materials: vec![LoadedMaterial { lod_ranges: vec![(0, 4), (0, 2), (0, 1)], ..LoadedMaterial::default() }],
        frame_count: 1,
        vertex_count: 4,
        sub_models: vec![sub],
    };

    let mut store = ModelStore::default();
    let id = store.insert(LoadedModel { root });
    let view = ModelView::default();

    // Near camera (y=20 -> large pixel_size -> LOD 0: 4 tris = 12 indices)
    let mut near_xf = IDENTITY;
    near_xf[1][3] = 20.0;
    let mut draws = ModelDraws::default();
    let draw_near = ModelDrawState { world_transform: Some(near_xf), ..ModelDrawState::default() };
    store.record_model(
        id,
        &draw_near,
        &view,
        100.0,
        ModelState::default(),
        &meshes,
        &AnimatedTextures::default(),
        &mut draws,
    );
    assert_eq!(draws.pieces.len(), 2);
    assert_eq!(draws.pieces[0].indices, l_root[0].start..l_root[0].start + 12, "near root picks LOD 0");
    assert_eq!(draws.pieces[1].indices, 0..9, "sub-model always draws LOD 0");

    // Far camera (y=5000 -> tiny pixel_size -> coarsest LOD 2: 1 tri = 3 indices)
    let mut far_xf = IDENTITY;
    far_xf[1][3] = 5000.0;
    let mut far_draws = ModelDraws::default();
    let draw_far = ModelDrawState { world_transform: Some(far_xf), ..ModelDrawState::default() };
    store.record_model(
        id,
        &draw_far,
        &view,
        1000.0,
        ModelState::default(),
        &meshes,
        &AnimatedTextures::default(),
        &mut far_draws,
    );
    assert_eq!(far_draws.pieces.len(), 2);
    assert_eq!(far_draws.pieces[0].indices, l_root[2].start..l_root[2].start + 3, "far root picks LOD 2");
    assert_eq!(far_draws.pieces[1].indices, 0..9, "sub-model still draws LOD 0");

    // Orthographic culling: inside vs outside ortho_rect [-100..100]
    let ortho_view = ModelView { orthographic: true, ..ModelView::default() };
    let mut ortho_in = ModelDraws::default();
    store.record_model(
        id,
        &draw_near,
        &ortho_view,
        1.0,
        ModelState::default(),
        &meshes,
        &AnimatedTextures::default(),
        &mut ortho_in,
    );
    assert_eq!(ortho_in.pieces.len(), 2, "inside ortho rect is visible");

    let mut outside_xf = IDENTITY;
    outside_xf[0][3] = 500.0;
    outside_xf[1][3] = 20.0;
    let mut ortho_out = ModelDraws::default();
    let draw_out = ModelDrawState { world_transform: Some(outside_xf), ..ModelDrawState::default() };
    store.record_model(
        id,
        &draw_out,
        &ortho_view,
        1.0,
        ModelState::default(),
        &meshes,
        &AnimatedTextures::default(),
        &mut ortho_out,
    );
    assert_eq!(ortho_out.pieces.len(), 0, "outside ortho rect is culled");
}

#[test]
fn model_store_material_overrides_specular_and_handle_lifecycle() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::model_store::{MaterialDrawOverride, ModelDrawState, ModelStore, ModelView};

    let mut meshes = MeshTable::default();
    let mut textures = Textures::default();
    let tex_default = textures.insert(
        super::textures::Image { width: 1, height: 1, rgba: vec![255, 255, 255, 255] },
        super::textures::TextureLoad::default(),
    );
    let tex_override = textures.insert(
        super::textures::Image { width: 1, height: 1, rgba: vec![0, 255, 0, 255] },
        super::textures::TextureLoad::default(),
    );

    let mut animated = AnimatedTextures::default();
    let stage = TextureStage {
        mip_map_bias: -1.0,
        address_mode: AddressMode::Clamp,
        color_mode: StageOp::Modulate,
        alpha_mode: StageOp::Texture,
    };
    let anim_default = MaterialTexture::current(animated.insert(vec![Some(tex_default)], 0, stage));
    let mirror = TextureStage { address_mode: AddressMode::Mirror, ..TextureStage::default() };
    let anim_override = MaterialTexture::current(animated.insert(vec![Some(tex_override)], 0, mirror));

    let (mesh, key, lods) = unit_quad_mesh(&mut meshes, b"mat_test", &[2]);
    let root = LoadedNode {
        mesh,
        key,
        name: b"mat_test".to_vec(),
        center: [0.0; 3],
        frame_radii: vec![2.0],
        frame_boxes: vec![ModelBounds::UNIT],
        internal_transforms: vec![{
            let mut m = IDENTITY;
            m[1][3] = 10.0;
            m
        }],
        lods,
        materials: vec![LoadedMaterial {
            lod_ranges: vec![(0, 2)],
            texture: Some(anim_default),
            diffuse: [0.8, 0.6, 0.4],
            opacity: 0.5,
            specular: [0.9, 0.9, 1.0],
            specular_power: 16.0,
            ..LoadedMaterial::default()
        }],
        frame_count: 1,
        vertex_count: 4,
        sub_models: vec![],
    };

    let mut store = ModelStore::default();
    let id = store.insert(LoadedModel { root: root.clone() });
    assert!(store.is_static(id));
    assert!(!store.is_dynamic(id));

    let view = ModelView::default();
    let mut draws = ModelDraws::default();
    let draw = ModelDrawState { opacity: 0.5, ..ModelDrawState::default() };
    store.record_model(id, &draw, &view, 1.0, ModelState::default(), &meshes, &animated, &mut draws);
    let p = &draws.pieces[0];
    assert_eq!(p.texture, Some(tex_default));
    assert_eq!(p.diffuse, [0.8, 0.6, 0.4, 0.25], "material opacity * model opacity");
    assert_eq!(p.specular, [0.9, 0.9, 1.0]);
    assert_eq!(p.specular_power, 16.0);
    assert_eq!(p.mip_map_bias, -1.0);
    assert_eq!(p.address_mode, AddressMode::Clamp);
    assert_eq!(p.color_mode, StageOp::Modulate);
    assert_eq!(p.alpha_mode, StageOp::Texture);

    // Runtime MaterialDrawOverride overrides selected fields while keeping others
    let mut ov_draws = ModelDraws::default();
    let ov_draw = ModelDrawState {
        materials: vec![MaterialDrawOverride {
            texture: Some(Some(anim_override)),
            diffuse: Some([0.1, 0.2, 0.3]),
            specular: Some([1.0, 0.5, 0.0]),
            specular_power: Some(32.0),
            ..MaterialDrawOverride::default()
        }],
        ..ModelDrawState::default()
    };
    store.record_model(id, &ov_draw, &view, 1.0, ModelState::default(), &meshes, &animated, &mut ov_draws);
    let q = &ov_draws.pieces[0];
    assert_eq!(q.texture, Some(tex_override));
    assert_eq!(q.mip_map_bias, 0.0, "the override texture's own stage");
    assert_eq!(q.diffuse, [0.1, 0.2, 0.3, 0.5]);
    assert_eq!(q.specular, [1.0, 0.5, 0.0]);
    assert_eq!(q.specular_power, 32.0);
    assert_eq!(q.address_mode, AddressMode::Mirror);

    // Dynamic entry is NOT static; remove and clear invalidate generational ModelIds without aliasing
    let dyn_id = store.insert_dynamic(LoadedModel { root: root.clone() });
    assert!(store.is_dynamic(dyn_id));
    assert!(!store.is_static(dyn_id));
    assert!(store.remove(id).is_some());
    assert!(!store.is_static(id));
    assert!(store.get(id).is_none());
    assert!(store.remove(id).is_none());

    // After clear_dynamic(), previously issued dynamic ModelIds stay stale even when slots are reused
    store.clear_dynamic();
    assert!(store.get(dyn_id).is_none());
    assert!(!store.is_dynamic(dyn_id));
    let fresh_id = store.insert(LoadedModel { root });
    assert_ne!(fresh_id, id);
    assert_ne!(fresh_id, dyn_id);
    assert!(store.is_static(fresh_id));
    assert!(store.get(dyn_id).is_none());
}

#[test]
fn model_store_record_model_and_shadow_render_on_gpu() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::model_store::{MaterialDrawOverride, ModelDrawState, ModelView, NodeOverride};
    use super::shadows::{shadow_state, static_shadow_mesh};
    use super::{Pass, RecordTarget, Renderer};

    let Some(gpu) = test_gpu::fallback() else { return };
    let size = 16;
    let (color, depth) = test_gpu::target(&gpu, (size, size));
    let (color_view, depth_view) = (color.create_view(&Default::default()), depth.create_view(&Default::default()));
    let targets = FrameTargets {
        device: &gpu.device,
        queue: &gpu.queue,
        color: &color_view,
        color_format: color.format(),
        depth: Some(&depth_view),
        physical: (size, size),
        logical: (size, size),
    };

    let mut ren = Renderer::new();
    // Register multi-material glTF hierarchy in Renderer's ModelStore
    let loaded = ren.load_gltf(&multi_material_hierarchy_gltf(), None, &[]).expect("load glTF");
    let model_id = ren.model_store.insert(loaded);

    // Register procedural shadow quad in Renderer's ModelStore
    let shadow_data = static_shadow_mesh();
    let shadow_key =
        MeshKey { name: b"shadow_quad".to_vec(), vertices: 4, frames: 1, polygons: 2, ..MeshKey::default() };
    let (meshes, _, _) = ren.models_parts();
    let shadow_mesh = meshes.id(shadow_key.clone(), || shadow_data);
    let shadow_model = LoadedModel {
        root: LoadedNode {
            mesh: shadow_mesh,
            key: shadow_key,
            name: b"shadow_quad".to_vec(),
            center: [0.0; 3],
            frame_radii: vec![1.0],
            frame_boxes: vec![ModelBounds { min: [-0.5, -0.5, 0.0], max: [0.5, 0.5, 0.0] }],
            internal_transforms: vec![IDENTITY],
            lods: vec![0..6],
            materials: vec![LoadedMaterial { lod_ranges: vec![(0, 2)], ..LoadedMaterial::default() }],
            frame_count: 1,
            vertex_count: 4,
            sub_models: vec![],
        },
    };
    let shadow_id = ren.model_store.insert(shadow_model);

    let clip = [[2.0, 0.0, 0.0, -1.0], [0.0, 2.0, 0.0, -1.0], [0.0, 0.0, 0.0, 0.5], [0.0, 0.0, 0.0, 1.0]];
    let view = ModelView {
        orthographic: true,
        front_clip: -10.0,
        rear_clip: 10.0,
        ortho_rect: [-10.0, 10.0, 10.0, -10.0],
        ..ModelView::default()
    };

    test_gpu::fill(&gpu, &color, [0, 0, 0, 255]);
    clear_depth(&gpu, &depth_view, 1.0);
    {
        let frame = ren.begin_frame((size, size));
        frame.shadows.draws.camera_inverse = IDENTITY;
        frame.shadows.draws.camera_to_clip = clip;
        frame.shadows.draws.viewport = [0, 0, size, size];
        frame.models.camera_inverse = IDENTITY;
        frame.models.camera_to_clip = clip;
        frame.models.viewport = [0, 0, size, size];
    }

    // Record shadow via Renderer::record_model_for (centered at (0.5, 0.5) -> covers [0..1, 0..1], grey ambient)
    let mut shadow_xf = IDENTITY;
    shadow_xf[0][3] = 0.5;
    shadow_xf[1][3] = 0.5;
    let shadow_draw = ModelDrawState {
        world_transform: Some(shadow_xf),
        materials: vec![MaterialDrawOverride {
            diffuse: Some([0.5, 0.5, 0.5]),
            opacity: Some(1.0),
            ..Default::default()
        }],
        ..ModelDrawState::default()
    };
    assert_eq!(
        ren.record_model_for(RecordTarget::Shadows, shadow_id, &shadow_draw, &view, 1.0, shadow_state(None, 1.0)),
        1
    );
    assert!(ren.run_pass(Pass::Shadows, Some(&targets)));

    let px_shadow = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("shadow read-back");
    assert_eq!(pixel(&px_shadow, size, 8, 8), [128, 128, 128, 255], "shadow quad rendered via ModelStore");

    // Record glTF hierarchy via Renderer::record_model: root mat0 red, root mat1 blue, child_part green
    let lit =
        ModelState { lighting: Some(Lighting { ambient: [1.0, 1.0, 1.0], lights: vec![] }), ..ModelState::default() };
    let model_draw = ModelDrawState {
        materials: vec![
            MaterialDrawOverride { diffuse: Some([1.0, 0.0, 0.0]), ..Default::default() },
            MaterialDrawOverride { diffuse: Some([0.0, 0.0, 1.0]), ..Default::default() },
        ],
        node_overrides: vec![NodeOverride {
            path: vec![0],
            materials: vec![MaterialDrawOverride { diffuse: Some([0.0, 1.0, 0.0]), ..Default::default() }],
            ..NodeOverride::default()
        }],
        ..ModelDrawState::default()
    };
    assert_eq!(ren.record_model(model_id, &model_draw, &view, 1.0, lit), 3);
    assert!(ren.run_pass(Pass::Models, Some(&targets)));
    ren.end_frame();

    let px = capture::read_texture(&gpu.device, &gpu.queue, &color).expect("model read-back");
    assert_eq!(pixel(&px, size, 3, 2), [0, 0, 255, 255], "root mat0 red on upper-left (BGRA)");
    assert_eq!(pixel(&px, size, 12, 2), [255, 0, 0, 255], "root mat1 blue on upper-right (BGRA)");
    assert_eq!(pixel(&px, size, 2, 14), [0, 255, 0, 255], "child_part green on lower-left (BGRA)");
}

#[test]
fn dynamic_model_sync_reuses_cached_model_and_extracts_mesh_data_lazily() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::Renderer;

    let mut ren = Renderer::new();
    let key_a =
        MeshKey { name: b"sel_ring".to_vec(), path: vec![], vertices: 4, frames: 1, polygons: 2, content_hash: 0x1111 };
    let key_child = MeshKey {
        name: b"sel_ring_sub".to_vec(),
        path: vec![0],
        vertices: 4,
        frames: 1,
        polygons: 2,
        content_hash: 0x2222,
    };
    let key_b = MeshKey { content_hash: 0x3333, ..key_a.clone() };

    let mut build_calls = 0usize;
    let mut extract_calls = 0usize;

    let make_model = |meshes: &mut MeshTable, root_key: &MeshKey, sub_key: &MeshKey, extract_calls: &mut usize| {
        let root_mesh = meshes.id(root_key.clone(), || {
            *extract_calls += 1;
            square()
        });
        let sub_mesh = meshes.id(sub_key.clone(), || {
            *extract_calls += 1;
            square()
        });
        let node = |mesh, key: &MeshKey, sub_models| LoadedNode {
            mesh,
            key: key.clone(),
            name: key.name.clone(),
            center: [0.0; 3],
            frame_radii: vec![1.0],
            frame_boxes: vec![ModelBounds::UNIT],
            internal_transforms: vec![IDENTITY],
            lods: vec![0..6],
            materials: vec![LoadedMaterial { lod_ranges: vec![(0, 2)], ..LoadedMaterial::default() }],
            frame_count: 1,
            vertex_count: 4,
            sub_models,
        };
        let child = node(sub_mesh, sub_key, vec![]);
        Some(LoadedModel { root: node(root_mesh, root_key, vec![child]) })
    };

    // Frame 1 (cache miss): builds LoadedModel once and extracts both meshes once.
    let keys_a = [key_a.clone(), key_child.clone()];
    let id1 = ren
        .sync_dynamic_model(None, &keys_a, |meshes| {
            build_calls += 1;
            make_model(meshes, &key_a, &key_child, &mut extract_calls)
        })
        .expect("initial sync");
    assert_eq!(build_calls, 1);
    assert_eq!(extract_calls, 2);

    // Frames 2..=5 (unchanged keys): hits cached ModelId with zero rebuilds and zero extractions.
    for _ in 0..4 {
        let id_hit = ren
            .sync_dynamic_model(Some(id1), &keys_a, |_| {
                build_calls += 1;
                panic!("builder must not run on repeated draw with unchanged MeshKeys");
            })
            .expect("cached sync");
        assert_eq!(id_hit, id1);
    }
    assert_eq!(build_calls, 1);
    assert_eq!(extract_calls, 2);

    // Frame 6 (root geometry mutated, child unchanged): rebuilds LoadedModel once, extracts ONLY the new root mesh.
    let keys_b = [key_b.clone(), key_child.clone()];
    let id2 = ren
        .sync_dynamic_model(Some(id1), &keys_b, |meshes| {
            build_calls += 1;
            make_model(meshes, &key_b, &key_child, &mut extract_calls)
        })
        .expect("mutated sync");
    assert_eq!(id2, id1, "dynamic sync reuses its ModelId slot in-place");
    assert_eq!(build_calls, 2);
    assert_eq!(extract_calls, 3, "only the mutated root mesh is extracted; child hits MeshTable");

    // Frame 7 (reverts back to keys_a): updates LoadedModel once, extracts ZERO meshes (both already in MeshTable).
    let id3 = ren
        .sync_dynamic_model(Some(id2), &keys_a, |meshes| {
            build_calls += 1;
            make_model(meshes, &key_a, &key_child, &mut extract_calls)
        })
        .expect("reverted sync");
    assert_eq!(id3, id1);
    assert_eq!(build_calls, 3);
    assert_eq!(extract_calls, 3, "reverting to previously seen keys must not re-extract vertex data");
}

#[test]
fn model_draw_state_propagates_animation_and_composes_sparse_overrides() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::model_store::{
        compose_graphics_transform, MaterialDrawOverride, ModelDrawState, ModelStore, ModelView, NodeOverride,
    };
    use crate::ge::model_geom;
    use ee_base::math::types::GeTransformation;

    // 1. compose_graphics_transform matches GEModel::PrepareTransforms bit-for-bit
    let mut internal = translate(2.0);
    internal[1][3] = 3.0;
    let mut pre = IDENTITY;
    pre[0][0] = 0.0;
    pre[0][1] = -1.0;
    pre[1][0] = 1.0;
    pre[1][1] = 0.0;
    let mut post = translate(10.0);
    post[1][3] = 25.0;
    let scale = 2.5f32;
    let got = compose_graphics_transform(&internal, Some(&pre), Some(&post), scale);
    let want = model_geom::graphics_transform(
        &GeTransformation { m: internal },
        &GeTransformation { m: pre },
        &GeTransformation { m: post },
        scale,
    )
    .m;
    assert_eq!(got, want, "compose_graphics_transform matches model_geom::graphics_transform bit-for-bit");

    // 2. Multi-frame hierarchy: frame, next_frame, fraction, opacity propagate down without per-node state;
    //    sparse NodeOverride applies turret pre_transform + player-color override only to child [0].
    let mut meshes = MeshTable::default();
    let multi_frame_mesh = |meshes: &mut MeshTable, name: &[u8]| {
        let mut data = square();
        let frame0 = data.vertices.clone();
        data.vertices.extend_from_slice(&frame0);
        data.vertices.extend_from_slice(&frame0);
        data.frame_count = 3;
        let key = MeshKey { name: name.to_vec(), vertices: 4, frames: 3, polygons: 2, ..MeshKey::default() };
        let id = meshes.id(key.clone(), || data);
        let lods = meshes.get(id).unwrap().lods.clone();
        (id, key, lods)
    };
    let (m_root, k_root, l_root) = multi_frame_mesh(&mut meshes, b"hull");
    let (m_turret, k_turret, l_turret) = multi_frame_mesh(&mut meshes, b"turret");
    let (m_wheel, k_wheel, l_wheel) = multi_frame_mesh(&mut meshes, b"wheel");

    let node = |mesh, key, lods, xfs: Vec<[[f32; 4]; 4]>, subs| LoadedNode {
        mesh,
        key,
        name: vec![],
        center: [0.0; 3],
        frame_radii: vec![2.0; 3],
        frame_boxes: vec![ModelBounds::UNIT; 3],
        internal_transforms: xfs,
        lods,
        materials: vec![LoadedMaterial { lod_ranges: vec![(0, 2)], diffuse: [1.0, 1.0, 1.0], ..Default::default() }],
        frame_count: 3,
        vertex_count: 4,
        sub_models: subs,
    };

    let turret = node(m_turret, k_turret, l_turret, vec![translate(1.0), translate(4.0), translate(5.0)], vec![]);
    let wheel = node(m_wheel, k_wheel, l_wheel, vec![translate(2.0), translate(6.0), translate(7.0)], vec![]);
    let root = node(m_root, k_root, l_root, vec![IDENTITY, translate(0.5), IDENTITY], vec![turret, wheel]);

    let mut store = ModelStore::default();
    let id = store.insert(LoadedModel { root });
    let view = ModelView::default();
    let mut world = translate(10.0);
    world[1][3] = 40.0;

    let draw = ModelDrawState {
        world_transform: Some(world),
        scale: 2.0,
        opacity: 0.5,
        current_frame: 1,
        next_frame: 2,
        fraction: 0.25,
        materials: vec![],
        node_overrides: vec![NodeOverride {
            path: vec![0],
            pre_transform: Some(pre),
            materials: vec![MaterialDrawOverride { diffuse: Some([0.0, 0.2, 1.0]), ..Default::default() }],
            ..NodeOverride::default()
        }],
        ..ModelDrawState::default()
    };
    let mut draws = ModelDraws::default();
    assert_eq!(
        store.record_model(
            id,
            &draw,
            &view,
            1.0,
            ModelState::default(),
            &meshes,
            &AnimatedTextures::default(),
            &mut draws
        ),
        Some(3)
    );

    // All three nodes inherit current_frame=1, next_frame=2, fraction=0.25, opacity=0.5
    for p in &draws.pieces {
        assert_eq!((p.frame, p.next_frame, p.fraction), (1, 2, 0.25));
        assert_eq!(p.diffuse[3], 0.5);
    }
    // Root: world(10,40,0) * scale3x3(internal[1]=translate(0.5), 2.0) -> x = 10 + 0.5 = 10.5
    assert_eq!(draws.pieces[0].world[0][3], 10.5);
    // Turret [0]: parent(scale 2 at x=10.5) * (internal[1]=translate(4.0) * pre) -> x = 10.5 + 2*4 = 18.5, rotated, blue
    assert_eq!(draws.pieces[1].world[0][3], 18.5);
    assert_eq!(draws.pieces[1].world[0][1], -2.0, "turret pre rotation scaled by root scale 2.0");
    assert_eq!(draws.pieces[1].diffuse, [0.0, 0.2, 1.0, 0.5]);
    // Wheel [1]: untouched by sparse NodeOverride -> white, x = 10.5 + 2*6 = 22.5
    assert_eq!(draws.pieces[2].world[0][3], 22.5);
    assert_eq!(draws.pieces[2].diffuse, [1.0, 1.0, 1.0, 0.5]);
}

/// R4.5b step 1: the raster table's setters keep the original's semantics on [`ModelDrawState`]: values stay until
/// set again, the identity is stored as `None`, opacity/frames/fraction set on a node reach its sub-models (dropping
/// what was set below it before), and the beam's frame-0 internal transform override applies at frame 0 only.
#[test]
fn draw_state_setters_keep_the_originals_semantics_through_the_walk() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::model_store::{ModelDrawState, ModelStore, ModelView};

    let mut d = ModelDrawState::default();
    d.set_post(&[], IDENTITY);
    d.set_pre(&[0], IDENTITY);
    d.set_scale(&[0], 1.0);
    assert_eq!((d.world_transform, d.node(&[0]).and_then(|o| o.pre_transform)), (None, None));
    assert_eq!(d.node(&[0]).and_then(|o| o.scale), None);
    d.set_post(&[0], translate(3.0));
    assert_eq!(d.post(&[0]), Some(translate(3.0)));
    assert_eq!(d.post(&[1]), None);

    // a sub-model's own opacity and frame, then the root's: the root's recursion drops them
    d.set_opacity(&[0, 0], 0.75);
    d.set_frame(&[0, 0], 2);
    d.set_opacity(&[0], 0.25);
    assert_eq!(d.node(&[0, 0]).and_then(|o| o.opacity), None, "a set on [0] reaches [0, 0]");
    assert_eq!(d.node(&[0, 0]).and_then(|o| o.current_frame), Some(2), "frames untouched by opacity");
    d.set_frame(&[], 1);
    assert_eq!(d.node(&[0, 0]).and_then(|o| o.current_frame), None, "the root's frame reaches every node");
    d.set_tween(&[], 2, 0.5);
    assert_eq!((d.current_frame, d.next_frame, d.fraction), (1, 2, 0.5));
    d.set_internal_frame0(&[1], None);
    assert!(d.node(&[1]).is_none(), "giving back an override never set makes none");

    // the walk: root -> [0] -> [0, 0], and [1] with the stretched internal transform
    let mut meshes = MeshTable::default();
    let mut mesh = |name: &[u8]| {
        let mut data = square();
        let frame0 = data.vertices.clone();
        data.vertices.extend_from_slice(&frame0);
        data.vertices.extend_from_slice(&frame0);
        data.frame_count = 3;
        let key = MeshKey { name: name.to_vec(), vertices: 4, frames: 3, polygons: 2, ..MeshKey::default() };
        let id = meshes.id(key.clone(), || data);
        let lods = meshes.get(id).unwrap().lods.clone();
        (id, key, lods)
    };
    let node = |(mesh, key, lods): (MeshId, MeshKey, Vec<std::ops::Range<u32>>), subs| LoadedNode {
        mesh,
        key,
        name: vec![],
        center: [0.0; 3],
        frame_radii: vec![2.0; 3],
        frame_boxes: vec![ModelBounds::UNIT; 3],
        internal_transforms: vec![translate(1.0); 3],
        lods,
        materials: vec![LoadedMaterial { lod_ranges: vec![(0, 2)], diffuse: [1.0; 3], ..Default::default() }],
        frame_count: 3,
        vertex_count: 4,
        sub_models: subs,
    };
    let grandchild = node(mesh(b"c"), vec![]);
    let child = node(mesh(b"b"), vec![grandchild]);
    let beam = node(mesh(b"d"), vec![]);
    let root = node(mesh(b"a"), vec![child, beam]);
    let mut store = ModelStore::default();
    let id = store.insert(LoadedModel { root });
    let view = ModelView::default();
    let walk = |d: &ModelDrawState| {
        let mut draws = ModelDraws::default();
        store
            .record_model(id, d, &view, 1.0, ModelState::default(), &meshes, &AnimatedTextures::default(), &mut draws)
            .unwrap();
        draws.pieces
    };

    let mut d = ModelDrawState::default();
    d.set_opacity(&[0], 0.25);
    d.set_frame(&[0], 2);
    d.set_internal_frame0(&[1], Some(translate(0.5)));
    let pieces = walk(&d);
    let opacities: Vec<f32> = pieces.iter().map(|p| p.diffuse[3]).collect();
    let frames: Vec<u32> = pieces.iter().map(|p| p.frame).collect();
    assert_eq!(opacities, [1.0, 0.25, 0.25, 1.0], "[0, 0] takes [0]'s opacity, [1] the root's");
    assert_eq!(frames, [0, 2, 2, 0], "[0, 0] takes [0]'s frame");
    assert_eq!(pieces[3].world[0][3], 1.0 + 0.5, "frame 0 uses the stretched internal transform");

    d.set_frame(&[], 1);
    let pieces = walk(&d);
    assert_eq!(pieces.iter().map(|p| p.frame).collect::<Vec<_>>(), [1, 1, 1, 1]);
    assert_eq!(pieces[3].world[0][3], 1.0 + 1.0, "other frames keep the loaded internal transform");
    d.set_internal_frame0(&[1], None);
    d.set_frame(&[], 0);
    assert_eq!(walk(&d)[3].world[0][3], 1.0 + 1.0, "the stretch given back");
}

/// R4.5b step 2: the player colour, the material colours, opacities and textures the draws set are kept per material
/// (the earlier materials made when a later one is set) and lie over the loaded ones in the walk.
#[test]
fn draw_state_materials_are_kept_per_material() {
    use super::model_store::{MaterialDrawOverride, ModelDrawState};

    let mut animated = AnimatedTextures::default();
    let fire = MaterialTexture::current(animated.insert(vec![None], 0, TextureStage::default()));
    let mut d = ModelDrawState::default();
    d.set_material_color(&[], 2, [1.0, 0.0, 0.0]);
    d.set_material_opacity(&[], 0, 0.5);
    d.set_material_color(&[0, 1], 0, [0.0, 0.0, 1.0]);
    d.set_material_texture(&[0, 1], 1, Some(fire));
    d.set_material_texture(&[], 1, None);
    assert_eq!(d.materials.len(), 3);
    assert_eq!(d.materials[1], MaterialDrawOverride { texture: Some(None), ..MaterialDrawOverride::default() });
    let sub = &d.node(&[0, 1]).unwrap().materials;
    assert_eq!(sub[0].diffuse, Some([0.0, 0.0, 1.0]));
    assert_eq!(sub[1].texture, Some(Some(fire)));
}

#[test]
fn draw_state_vertex_edits_push_pop_and_drop_when_given_back() {
    use super::model_store::{EditedVertices, ModelDrawState};

    let mut d = ModelDrawState::default();
    // a pop with nothing pushed changes nothing
    d.pop_vertex_edit(&[]);
    assert!(d.vertex_edits.is_empty());
    // a scroll pushed and popped leaves the node as loaded (no edit left)
    d.push_vertex_edit(&[0], None, vec![[0.0, 0.5]]);
    assert_eq!(d.vertex_edit(&[0]).unwrap().shown, EditedVertices { points: None, uvs: Some(vec![[0.0, 0.5]]) });
    d.pop_vertex_edit(&[0]);
    assert!(d.vertex_edits.is_empty());
    // a kept shift stays; a stretch over it gives the shift back at its pop
    d.set_vertex_uvs(&[], vec![[0.0, 0.25]]);
    d.push_vertex_edit(&[], Some(vec![[1.0, 2.0, 3.0]]), vec![[4.0, 5.0]]);
    let stretched = EditedVertices { points: Some(vec![[1.0, 2.0, 3.0]]), uvs: Some(vec![[4.0, 5.0]]) };
    assert_eq!(d.vertex_edit(&[]).unwrap().shown, stretched);
    d.pop_vertex_edit(&[]);
    assert_eq!(d.vertex_edit(&[]).unwrap().shown, EditedVertices { points: None, uvs: Some(vec![[0.0, 0.25]]) });
    assert!(d.vertex_edit(&[0]).is_none());
}

#[test]
fn clear_dynamic_meshes_retains_static_models_and_drops_dynamic() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::model_store::{ModelDrawState, ModelView};
    use super::shadows::static_shadow_mesh;
    use super::Renderer;

    let mut ren = Renderer::new();
    let loaded = ren.load_gltf(&multi_material_hierarchy_gltf(), None, &[]).expect("load glTF");
    let static_id = ren.model_store.insert(loaded);
    assert!(ren.model_store().is_static(static_id));
    let (static_root_mesh, static_sub_mesh, static_root_key, static_sub_key) = {
        let loaded = ren.model_store().get(static_id).unwrap();
        (
            loaded.root.mesh,
            loaded.root.sub_models[0].mesh,
            loaded.root.key.clone(),
            loaded.root.sub_models[0].key.clone(),
        )
    };

    let dyn_key = MeshKey {
        name: b"sel_ring".to_vec(),
        vertices: 4,
        frames: 1,
        polygons: 2,
        content_hash: 0x1234,
        ..MeshKey::default()
    };
    ren.begin_frame((64, 64));
    let dyn_id = ren
        .sync_dynamic_model(None, std::slice::from_ref(&dyn_key), |meshes| {
            let mesh = meshes.id(dyn_key.clone(), static_shadow_mesh);
            let lods = meshes.get(mesh).unwrap().lods.clone();
            Some(LoadedModel {
                root: LoadedNode {
                    mesh,
                    key: dyn_key.clone(),
                    name: b"sel_ring".to_vec(),
                    center: [0.0; 3],
                    frame_radii: vec![2.0],
                    frame_boxes: vec![ModelBounds::UNIT],
                    internal_transforms: vec![super::gltf_mesh::IDENTITY_TRANSFORM],
                    lods,
                    materials: vec![LoadedMaterial { lod_ranges: vec![(0, 2)], ..Default::default() }],
                    frame_count: 1,
                    vertex_count: 4,
                    sub_models: vec![],
                },
            })
        })
        .expect("dynamic model synced");
    assert!(ren.model_store().is_dynamic(dyn_id));
    let dyn_mesh = ren.model_store().get(dyn_id).unwrap().root.mesh;

    let mut world = super::gltf_mesh::IDENTITY_TRANSFORM;
    world[1][3] = 20.0;
    let draw = ModelDrawState { world_transform: Some(world), ..ModelDrawState::default() };
    let view = ModelView::default();
    assert!(ren.record_model(static_id, &draw, &view, 1.0, ModelState::default()) > 0);
    assert!(ren.record_model(dyn_id, &draw, &view, 1.0, ModelState::default()) > 0);
    ren.end_frame();
    let game1_stats = ren.totals();
    assert_eq!(game1_stats.static_draws, 1);
    assert_eq!(game1_stats.dynamic_draws, 1);
    assert_eq!(game1_stats.dynamic_rebuilds, 1);

    // Map teardown between games: dynamic models/meshes are dropped, persistent static models survive.
    ren.clear_dynamic_meshes();
    assert!(ren.model_store().is_static(static_id), "persistent static model must survive map teardown");
    assert!(!ren.model_store().is_dynamic(dyn_id), "dynamic model must be cleared on map teardown");
    assert!(ren.model_store().get(dyn_id).is_none());
    {
        let (meshes, _, _) = ren.models_parts();
        assert!(meshes.get(static_root_mesh).is_some(), "static root mesh retained");
        assert!(meshes.get(static_sub_mesh).is_some(), "static sub-model mesh retained");
        assert!(meshes.contains_key(&static_root_key));
        assert!(meshes.contains_key(&static_sub_key));
        assert!(meshes.get(dyn_mesh).is_none(), "dynamic mesh dropped");
        assert!(!meshes.contains_key(&dyn_key));
    }

    // Second game in the same session draws the persistent static model with zero dynamic rebuilds.
    ren.set_stats_every(1);
    ren.begin_frame((64, 64));
    assert!(ren.record_model(static_id, &draw, &view, 1.0, ModelState::default()) > 0);
    let line = ren.end_frame().expect("stats line on frame 1");
    assert!(line.contains("2 static, 1 dynamic, 1 dynamic_rebuilds"), "unexpected stats line: {line}");
    // Reset stats by running one more clean Game 2 frame.
    ren.begin_frame((64, 64));
    assert!(ren.record_model(static_id, &draw, &view, 1.0, ModelState::default()) > 0);
    let line2 = ren.end_frame().expect("stats line on frame 2");
    assert!(line2.contains("1 static, 0 dynamic, 0 dynamic_rebuilds"), "unexpected stats line: {line2}");
}

#[test]
fn update_dynamic_never_overwrites_static_slot() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::shadows::static_shadow_mesh;
    use super::Renderer;

    let mut ren = Renderer::new();
    let loaded = ren.load_gltf(&multi_material_hierarchy_gltf(), None, &[]).expect("load glTF");
    let static_id = ren.model_store.insert(loaded);
    assert!(ren.model_store().is_static(static_id));
    let orig_root_mesh = ren.model_store().get(static_id).unwrap().root.mesh;
    let orig_sub_count = ren.model_store().get(static_id).unwrap().root.sub_models.len();

    // Passing a static ModelId to update_dynamic / sync_dynamic_model must leave the static slot intact
    // and allocate a distinct dynamic ModelId.
    let dyn_key = MeshKey {
        name: b"effect_uv_scroll".to_vec(),
        vertices: 4,
        frames: 1,
        polygons: 2,
        content_hash: 0xbeef,
        ..MeshKey::default()
    };
    let build_dyn = |meshes: &mut MeshTable| {
        let mesh = meshes.id(dyn_key.clone(), static_shadow_mesh);
        let lods = meshes.get(mesh).unwrap().lods.clone();
        Some(LoadedModel {
            root: LoadedNode {
                mesh,
                key: dyn_key.clone(),
                name: b"effect_uv_scroll".to_vec(),
                center: [0.0; 3],
                frame_radii: vec![2.0],
                frame_boxes: vec![ModelBounds::UNIT],
                internal_transforms: vec![super::gltf_mesh::IDENTITY_TRANSFORM],
                lods,
                materials: vec![LoadedMaterial { lod_ranges: vec![(0, 2)], ..Default::default() }],
                frame_count: 1,
                vertex_count: 4,
                sub_models: vec![],
            },
        })
    };

    let dyn_id =
        ren.sync_dynamic_model(Some(static_id), std::slice::from_ref(&dyn_key), build_dyn).expect("dynamic synced");
    assert_ne!(dyn_id, static_id, "must allocate a distinct dynamic ModelId instead of mutating static slot");
    assert!(ren.model_store().is_static(static_id), "static entry must remain static");
    assert!(ren.model_store().is_dynamic(dyn_id), "returned entry must be dynamic");
    assert_eq!(ren.model_store().get(static_id).unwrap().root.mesh, orig_root_mesh);
    assert_eq!(ren.model_store().get(static_id).unwrap().root.sub_models.len(), orig_sub_count);

    // Direct ModelStore::update_dynamic(Some(static_id), ...) must also leave static_id untouched.
    let direct_dyn_id = {
        let mut meshes = MeshTable::default();
        let dyn_model = build_dyn(&mut meshes).unwrap();
        ren.model_store.update_dynamic(Some(static_id), dyn_model)
    };
    assert_ne!(direct_dyn_id, static_id);
    assert!(ren.model_store().is_static(static_id));
    assert!(ren.model_store().is_dynamic(direct_dyn_id));

    // clear_dynamic_meshes drops the dynamic entries while retaining the static entry and its meshes.
    ren.clear_dynamic_meshes();
    assert!(ren.model_store().is_static(static_id), "static entry survives clear_dynamic_meshes");
    assert!(ren.model_store().get(static_id).is_some());
    assert!(ren.model_store().get(dyn_id).is_none(), "dynamic entry dropped");
    assert!(ren.model_store().get(direct_dyn_id).is_none(), "direct dynamic entry dropped");
}

#[test]
fn lazy_static_registration_and_unregister_lifecycle() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::shadows::static_shadow_mesh;
    use super::Renderer;

    let mut ren = Renderer::new();
    let key = MeshKey {
        name: b"early_preloaded_unit".to_vec(),
        vertices: 4,
        frames: 1,
        polygons: 2,
        content_hash: 0x4242,
        ..MeshKey::default()
    };

    // Simulate lazy static registration on first draw after an early preload before DirectDraw existed.
    let id = ren
        .register_static_loaded(|meshes| {
            let mesh = meshes.id(key.clone(), static_shadow_mesh);
            let lods = meshes.get(mesh).unwrap().lods.clone();
            Some(LoadedModel {
                root: LoadedNode {
                    mesh,
                    key: key.clone(),
                    name: b"early_preloaded_unit".to_vec(),
                    center: [0.0; 3],
                    frame_radii: vec![2.0],
                    frame_boxes: vec![ModelBounds::UNIT],
                    internal_transforms: vec![super::gltf_mesh::IDENTITY_TRANSFORM],
                    lods,
                    materials: vec![LoadedMaterial { lod_ranges: vec![(0, 2)], ..Default::default() }],
                    frame_count: 1,
                    vertex_count: 4,
                    sub_models: vec![],
                },
            })
        })
        .expect("lazy static registration succeeds");

    assert!(ren.model_store().is_static(id), "lazily registered model must be static");
    let mesh = ren.model_store().get(id).unwrap().root.mesh;

    // Static model survives map teardown (`clear_dynamic_meshes`).
    ren.clear_dynamic_meshes();
    assert!(ren.model_store().is_static(id));
    assert!(ren.models_parts().0.get(mesh).is_some());

    // Unregistering removes the ModelStore slot cleanly; next clear_dynamic_meshes reclaims its mesh.
    assert!(ren.unregister_model(id));
    assert!(!ren.unregister_model(id), "second unregister is a no-op");
    assert!(ren.model_store().get(id).is_none());
    ren.clear_dynamic_meshes();
    assert!(ren.models_parts().0.get(mesh).is_none(), "unregistered mesh reclaimed on next teardown");
}

#[test]
fn effects_draw_never_mutates_static_model_store_or_models_pass_pieces() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds};
    use super::model_store::{MaterialDrawOverride, ModelDrawState, ModelView};
    use super::shadows::static_shadow_mesh;
    use super::textures::{Image, TextureLoad};
    use super::{RecordTarget, Renderer};

    let mut ren = Renderer::new();
    let loaded = ren.load_gltf(&multi_material_hierarchy_gltf(), None, &[]).expect("load glTF");
    let static_id = ren.model_store.insert(loaded);
    assert!(ren.model_store().is_static(static_id));

    let tex_static = Some(
        ren.textures_mut()
            .insert(Image { width: 1, height: 1, rgba: vec![200, 180, 160, 255] }, TextureLoad::default()),
    );
    let tex_effect = Some(
        ren.textures_mut().insert(Image { width: 1, height: 1, rgba: vec![255, 64, 0, 255] }, TextureLoad::default()),
    );
    assert_ne!(tex_static, tex_effect);
    let held = |ren: &mut Renderer, tex| {
        Some(MaterialTexture::current(ren.animated_textures_mut().insert(vec![tex], 0, TextureStage::default())))
    };
    let (held_static, held_effect) = (held(&mut ren, tex_static), held(&mut ren, tex_effect));

    let snapshot_static = {
        let m = ren.model_store().get(static_id).unwrap();
        (m.root.mesh, m.root.sub_models.len(), m.root.materials.clone())
    };

    let mut world = super::gltf_mesh::IDENTITY_TRANSFORM;
    world[1][3] = 20.0;
    let view = ModelView::default();
    let baseline_draw = ModelDrawState {
        world_transform: Some(world),
        materials: vec![
            MaterialDrawOverride { diffuse: Some([0.8, 0.7, 0.6]), texture: Some(held_static), ..Default::default() },
            MaterialDrawOverride { diffuse: Some([0.4, 0.5, 0.6]), texture: Some(held_static), ..Default::default() },
        ],
        ..ModelDrawState::default()
    };

    // Frame 1: record the static model in RecordTarget::Models and capture its baseline pieces.
    ren.begin_frame((64, 64));
    assert!(
        ren.record_model_for(RecordTarget::Models, static_id, &baseline_draw, &view, 1.0, ModelState::default()) > 0
    );
    let baseline_pieces = ren.frame_mut().unwrap().models.pieces.clone();
    assert!(!baseline_pieces.is_empty());
    assert_eq!(baseline_pieces[0].texture, tex_static);
    assert_eq!(baseline_pieces[0].diffuse, [0.8, 0.7, 0.6, 1.0]);

    // Draw the same static model through RecordTarget::Effects with a dynamic mesh key and modified material overrides.
    let effect_key = MeshKey {
        name: b"volcano_effect_uv_scroll".to_vec(),
        vertices: 4,
        frames: 1,
        polygons: 2,
        content_hash: 0xcafe,
        ..MeshKey::default()
    };
    let effect_id = ren
        .sync_dynamic_model(Some(static_id), std::slice::from_ref(&effect_key), |meshes| {
            let mesh = meshes.id(effect_key.clone(), static_shadow_mesh);
            let lods = meshes.get(mesh).unwrap().lods.clone();
            Some(LoadedModel {
                root: LoadedNode {
                    mesh,
                    key: effect_key.clone(),
                    name: b"volcano_effect_uv_scroll".to_vec(),
                    center: [0.0; 3],
                    frame_radii: vec![2.0],
                    frame_boxes: vec![ModelBounds::UNIT],
                    internal_transforms: vec![super::gltf_mesh::IDENTITY_TRANSFORM],
                    lods,
                    materials: vec![LoadedMaterial {
                        lod_ranges: vec![(0, 2)],
                        diffuse: [1.0, 0.2, 0.0],
                        ..Default::default()
                    }],
                    frame_count: 1,
                    vertex_count: 4,
                    sub_models: vec![],
                },
            })
        })
        .expect("dynamic effect model synced");
    assert_ne!(effect_id, static_id);
    assert!(ren.model_store().is_dynamic(effect_id));

    let effect_draw = ModelDrawState {
        world_transform: Some(world),
        opacity: 0.5,
        materials: vec![MaterialDrawOverride {
            diffuse: Some([1.0, 0.1, 0.0]),
            texture: Some(held_effect),
            ..Default::default()
        }],
        ..ModelDrawState::default()
    };
    assert!(
        ren.record_model_for(RecordTarget::Effects, effect_id, &effect_draw, &view, 1.0, ModelState::default()) > 0
    );
    {
        let effect_pieces = &ren.frame_mut().unwrap().effects.models.pieces;
        assert_eq!(effect_pieces.len(), 1);
        assert_eq!(effect_pieces[0].texture, tex_effect);
        assert_eq!(effect_pieces[0].diffuse, [1.0, 0.1, 0.0, 0.5]);
    }
    ren.end_frame();

    // Verify static ModelStore entry was untouched by the Effects draw.
    assert!(ren.model_store().is_static(static_id));
    {
        let m = ren.model_store().get(static_id).unwrap();
        assert_eq!(m.root.mesh, snapshot_static.0);
        assert_eq!(m.root.sub_models.len(), snapshot_static.1);
        assert_eq!(m.root.materials, snapshot_static.2);
    }

    // Frame 2 (and after clear_dynamic_meshes): subsequent RecordTarget::Models pieces are identical to baseline.
    ren.clear_dynamic_meshes();
    ren.begin_frame((64, 64));
    assert!(
        ren.record_model_for(RecordTarget::Models, static_id, &baseline_draw, &view, 1.0, ModelState::default()) > 0
    );
    let after_pieces = ren.frame_mut().unwrap().models.pieces.clone();
    assert_eq!(after_pieces, baseline_pieces, "Effects draw must not alter subsequent Models-pass pieces");
    ren.end_frame();
}

/// Regression proof for the `two-games` static-draw-share invariant vs `0acc2ec91`:
/// - On `0acc2ec91`, `Renderer::clear_meshes()` called `self.model_store.clear()`, wiping persistent static
///   `ModelStore` entries between Game 1 and Game 2 so Game 2's `is_static(static_id)` dropped to `false` and
///   `static_draws` dropped to `0` (`SCENE assert_static_draws: expected static_draws > 0 in game 2`).
/// - With `clear_dynamic_meshes()`, Game 2 retains all persistent static entries with 0 steady-frame rebuilds.
#[test]
fn two_games_clear_dynamic_meshes_preserves_static_draw_share_unlike_0acc2ec91() {
    use super::gltf_mesh::{LoadedMaterial, LoadedModel, LoadedNode, ModelBounds, IDENTITY_TRANSFORM};
    use super::model_store::{ModelDrawState, ModelStore, ModelView};
    use super::shadows::static_shadow_mesh;
    use super::{RecordTarget, Renderer};

    let mut world = IDENTITY_TRANSFORM;
    world[1][3] = 20.0;
    let view = ModelView::default();
    let draw = ModelDrawState { world_transform: Some(world), ..ModelDrawState::default() };
    let make_loaded = |meshes: &mut MeshTable, name: &[u8], tag: u64| {
        let key = MeshKey {
            name: name.to_vec(),
            vertices: 4,
            frames: 1,
            polygons: 2,
            content_hash: tag,
            ..Default::default()
        };
        let mesh = meshes.id(key.clone(), static_shadow_mesh);
        let lods = meshes.get(mesh).unwrap().lods.clone();
        LoadedModel {
            root: LoadedNode {
                mesh,
                key,
                name: name.to_vec(),
                center: [0.0; 3],
                frame_radii: vec![1.0],
                frame_boxes: vec![ModelBounds::UNIT],
                internal_transforms: vec![IDENTITY_TRANSFORM],
                lods,
                materials: vec![LoadedMaterial { lod_ranges: vec![(0, 2)], ..Default::default() }],
                frame_count: 1,
                vertex_count: 4,
                sub_models: vec![],
            },
        }
    };

    // 1. Current behavior (`clear_dynamic_meshes` between Game 1 and Game 2): static entry survives and draws.
    let mut ren = Renderer::new();
    let static_id =
        ren.register_static_loaded(|meshes| Some(make_loaded(meshes, b"town_center", 0xA1))).expect("register static");
    assert!(ren.model_store().is_static(static_id));

    ren.begin_frame((64, 64));
    let g1_pieces = ren.record_model_for(RecordTarget::Models, static_id, &draw, &view, 1.0, ModelState::default());
    assert!(g1_pieces > 0, "Game 1 static draw produces pieces");
    ren.end_frame();

    // Map teardown between Game 1 and Game 2.
    ren.clear_dynamic_meshes();
    assert!(ren.model_store().is_static(static_id), "Game 2 retains persistent static ModelId");
    ren.begin_frame((64, 64));
    let g2_pieces = ren.record_model_for(RecordTarget::Models, static_id, &draw, &view, 1.0, ModelState::default());
    assert_eq!(g2_pieces, g1_pieces, "Game 2 retains 100% of Game 1 static draw pieces");
    ren.end_frame();

    // 2. Contrast with `0acc2ec91`'s `ModelStore::clear()` (which reset the whole store): clearing the whole store
    //    invalidates `static_id`, so Game 2's static check returns `false` and `static_draws` drops to 0.
    let mut legacy_meshes = MeshTable::default();
    let mut legacy_store = ModelStore::default();
    let legacy_static = legacy_store.insert(make_loaded(&mut legacy_meshes, b"town_center", 0xA1));
    assert!(legacy_store.is_static(legacy_static));
    legacy_store = ModelStore::default();
    assert!(!legacy_store.is_static(legacy_static), "0acc2ec91 ModelStore::clear drops static entry between games");
    assert!(legacy_store.get(legacy_static).is_none());
}
