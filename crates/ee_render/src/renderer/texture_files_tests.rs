//! `texture_files.rs`'s tests: the cache name and the texture pack (moved with them from `ge/managers.rs`), and each
//! decision of a load pinned against the GE texture manager's (`ge/managers.rs`'s surface format, `ge/texobj.rs`'s
//! load order; the GE texture's own facts after a load are pinned in `ge/texobj_tex_tests.rs`).

use super::*;
use crate::ge::managers::{surface_format, test_globals};

#[test]
fn the_stem_drops_the_last_extension_only_of_sst_names() {
    assert_eq!(texture_stem(b"textures\\x"), 10);
    assert_eq!(texture_stem(b"textures\\x.sst"), 10);
    assert_eq!(texture_stem(b"textures\\x.tga"), 14);
    assert_eq!(texture_stem(b"textures\\a.b\\x.sst"), 14);
    assert_eq!(texture_stem(b"textures/x.sst.png"), 14); // the last extension goes, whatever it is
    assert_eq!(texture_stem(b"dir.sst\\name"), 12); // no dot in the file part: the name as given
    assert_eq!(texture_stem(b""), 0);
}

#[test]
fn set_clamps_and_turns_off() {
    let mut p = TexturePack::default();
    p.set(b"textures-4x", 2, 5);
    assert_eq!(p.directory, b"textures-4x\\");
    assert!(p.enabled);
    assert_eq!((p.scale_shift, p.mip_levels_to_drop), (2, 2));
    p.set(b"textures-4x", -1, -3);
    assert_eq!((p.scale_shift, p.mip_levels_to_drop), (0, 0));
    p.set(b"", 1, 0);
    assert!(!p.enabled);
    assert_eq!(p.directory, b"textures-4x\\"); // the directory stays
    p.set(&[b'd'; 63], 1, 0);
    assert!(!p.enabled); // too long for the original's buffer
    p.set(&[b'd'; 62], 1, 0);
    assert!(p.enabled);
}

#[test]
fn pack_names_replace_the_textures_directory() {
    let mut p = TexturePack::default();
    assert_eq!(p.pack_name(b"textures\\x"), None); // no directory yet
    p.set(b"textures-4x", 1, 1);
    assert_eq!(p.pack_name(b"textures\\x").unwrap(), b"textures-4x\\x");
    assert_eq!(p.pack_name(b"TEXTURES\\Ab.sst").unwrap(), b"textures-4x\\Ab.sst");
    assert_eq!(p.pack_name(b"textures\\"), None);
    assert_eq!(p.pack_name(b"models\\x"), None);
    assert_eq!(p.pack_name(b"textures/x"), None); // the separator is part of the prefix
    assert_eq!(p.pack_name(b"textures\\colorpalette"), None);
    assert_eq!(p.pack_name(b"textures\\WaterPalette.png"), None);
    assert_eq!(p.pack_name(b"textures\\volcano"), None);
    assert!(p.pack_name(b"textures\\volcanoes").is_some());
    assert!(p.pack_name(b"textures\\colorpalettes").is_some());
    p.set(b"", 0, 0);
    assert!(p.pack_name(b"textures\\x").is_some()); // off, but the directory is kept
    assert_eq!(p.enabled_pack_name(b"textures\\x"), None);
}

#[test]
fn the_load_plan_adds_the_packs_drop_and_mip_levels() {
    let mut p = TexturePack::default();
    p.set(b"textures-4x", 2, 1);
    assert_eq!(p.load_plan(false, 0, false), (0, 0, false));
    assert_eq!(p.load_plan(false, 1, false), (0, 1, false));
    assert_eq!(p.load_plan(false, 1, true), (1, 2, true)); // bigger than its logical size: MIP levels
    assert_eq!(p.load_plan(true, 0, true), (1, 1, true));
    p.set(b"textures-4x", 2, 2);
    assert_eq!(p.load_plan(false, 0, true), (2, 2, false)); // drawn at its pixel size: none
    assert_eq!(p.logical_shift(), 0);
    p.set(b"textures-4x", 2, 1);
    assert_eq!(p.logical_shift(), 1);
}

#[test]
fn pack_sizes_give_the_callers_drop_back_and_the_logical_shift() {
    let mut p = TexturePack::default();
    p.set(b"textures-4x", 2, 1);
    assert_eq!(p.pack_sizes(1, 1), (0, 1));
    assert_eq!(p.pack_sizes(3, 1), (2, 1));
    assert_eq!(p.pack_sizes(0, 1), (0, 1));
    assert_eq!(p.pack_sizes(2, 2), (0, 0));
    assert_eq!(p.pack_sizes(2, 3), (0, 0)); // a shift below zero is zero
}

#[test]
fn the_global_pack_is_shared() {
    let _globals = test_globals();
    with_pack(|p| p.set(b"packdir", 3, 1));
    assert_eq!(with_pack(|p| p.logical_shift()), 2);
    with_pack(|p| p.set(b"", 0, 0));
}

fn request(pixel_depth: u32, has_alpha: bool, mip_maps: bool, drop_levels: i32) -> TextureRequest {
    TextureRequest { pixel_depth, has_alpha, mip_maps, drop_levels, frame_format: 0, use_pack: true }
}

fn load(drop_levels: u32, mip_maps: bool, opaque: bool) -> TextureLoad {
    TextureLoad { drop_levels, mip_maps, opaque }
}

/// The pack GE's game sets for resolution 4 (`EESetTextureResolution`: "textures-4x", shift 2, no extra drop) or 2
/// (one extra drop).
fn pack(extra_drop: i32) -> TexturePack {
    let mut p = TexturePack::default();
    p.set(b"textures-4x", 2, extra_drop);
    p
}

#[test]
fn no_alpha_is_the_surface_descriptions() {
    for depth in [0, 8, 16, 24, 32] {
        for alpha in [false, true] {
            assert_eq!(no_alpha(depth, alpha), surface_format(depth, alpha).2, "{depth} bits, alpha {alpha}");
        }
    }
}

#[test]
fn a_still_texture_is_its_cache_name_with_the_callers_load() {
    let files = texture_files("textures\\x.sst", &request(32, false, true, 1), &TexturePack::default(), |f| {
        (f == "textures\\x").then_some(1)
    });
    assert_eq!(
        files,
        Some(TextureFiles {
            name: "textures\\x".into(),
            from_pack: false,
            frames: vec![("textures\\x".into(), load(1, true, true))],
            decode: vec![("textures\\x".into(), load(1, true, true))],
        })
    );
    let missing = texture_files("textures\\x", &request(16, true, false, 0), &TexturePack::default(), |_| None);
    assert_eq!(missing, None);
}

#[test]
fn one_texture_per_frame_names_the_frames_and_loads_them_bare() {
    let files = texture_files("textures\\fire", &request(16, false, true, 2), &TexturePack::default(), |_| Some(3));
    assert_eq!(
        files.unwrap().frames,
        vec![
            ("textures\\fire".into(), load(2, true, false)),
            ("textures\\fire@1".into(), load(0, false, false)),
            ("textures\\fire@2".into(), load(0, false, false)),
        ]
    );
    // a 32-bit surface without alpha: every frame ignores its file's alpha
    let files = texture_files("textures\\fire", &request(32, false, false, 0), &TexturePack::default(), |_| Some(2));
    assert_eq!(files.unwrap().frames[1], ("textures\\fire@1".into(), load(0, false, true)));
    // a grid of frames is one surface: one file
    let grid = TextureRequest { frame_format: 1, ..request(32, true, false, 0) };
    let files = texture_files("textures\\grid", &grid, &TexturePack::default(), |_| Some(4));
    assert_eq!(files.unwrap().frames, vec![("textures\\grid".into(), load(0, false, false))]);
}

#[test]
fn a_pack_file_decides_the_frames_and_the_mip_chain_and_gives_the_callers_drop_back() {
    let mut asked = Vec::new();
    let files = texture_files("textures\\x", &request(16, true, false, 1), &pack(1), |f| {
        asked.push(f.to_owned());
        match f {
            "textures-4x\\x" => Some(2),
            _ => Some(1),
        }
    })
    .unwrap();
    assert_eq!(asked, ["textures-4x\\x"], "the pack's file first, found");
    assert!(files.from_pack);
    // GE: load_plan (1 + 1 dropped, MIP levels: the file is bigger than its logical size), then SetTexturePackSizes
    let (pack_drop, drop, mips) = pack(1).load_plan(false, 1, true);
    assert_eq!((pack_drop, drop, mips), (1, 2, true));
    assert_eq!(pack(1).pack_sizes(drop as u32, pack_drop).0, 1);
    assert_eq!(
        files.frames,
        vec![("textures\\x".into(), load(1, true, false)), ("textures\\x@1".into(), load(0, false, false))],
        "GE's facts: the cache name's files at the original's size, the pack's frame count"
    );
    assert_eq!(
        files.decode,
        vec![("textures-4x\\x".into(), load(2, true, false)), ("textures-4x\\x@1".into(), load(0, false, false))],
        "drawn from the pack's files with every level GE's load dropped from them (approved 2026-12-10)"
    );
    // at the pack's pixel size (resolution 4: no extra drop) the file is still bigger than its logical size
    let files = texture_files("textures\\x", &request(16, true, false, 0), &pack(0), |_| Some(1)).unwrap();
    assert_eq!(files.frames, vec![("textures\\x".into(), load(0, true, false))]);
    assert_eq!(files.decode, vec![("textures-4x\\x".into(), load(0, true, false))]);
}

#[test]
fn without_the_pack_file_the_original_loads_as_without_a_pack() {
    let mut asked = Vec::new();
    let files = texture_files("textures\\x", &request(32, true, false, 1), &pack(1), |f| {
        asked.push(f.to_owned());
        (f == "textures\\x").then_some(1)
    })
    .unwrap();
    assert_eq!(asked, ["textures-4x\\x", "textures\\x"]);
    assert!(!files.from_pack);
    assert_eq!(files.frames, vec![("textures\\x".into(), load(1, false, false))]);
    assert_eq!(files.decode, files.frames, "the original's files decoded");
}

#[test]
fn the_pack_is_not_asked_when_off_refused_or_for_a_data_picture() {
    let mut off = pack(0);
    off.set(b"", 0, 0);
    let no_pack = TextureRequest { use_pack: false, ..request(32, true, false, 0) };
    for (name, request, pack) in [
        ("textures\\x", request(32, true, false, 0), off),
        ("textures\\x", no_pack, pack(0)),
        ("textures\\ColorPalette", request(32, true, false, 0), pack(0)),
        ("models\\x", request(32, true, false, 0), pack(0)),
    ] {
        let mut asked = Vec::new();
        texture_files(name, &request, &pack, |f| {
            asked.push(f.to_owned());
            Some(1)
        });
        assert_eq!(asked, [name], "{name}");
    }
}

#[test]
fn the_model_pack_names_replace_the_models_directory() {
    let off = ModelPack::default();
    assert_eq!(off.pack_name(b"models\\x"), None); // off
    let on = ModelPack { enabled: true };
    assert_eq!(on.pack_name(b"models\\x").unwrap(), b"models-goliath\\x");
    assert_eq!(on.pack_name(b"MODELS\\Ab.gltf").unwrap(), b"models-goliath\\Ab.gltf");
    assert_eq!(on.pack_name(b"models\\"), None);
    assert_eq!(on.pack_name(b"textures\\x"), None);
    assert_eq!(on.pack_name(b"models/x"), None); // the separator is part of the prefix
}
