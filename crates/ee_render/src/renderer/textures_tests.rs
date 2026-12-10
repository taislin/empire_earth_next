//! The animated textures materials hold (R4.5b step 2).

use super::*;

fn image(v: u8) -> Image {
    Image { width: 1, height: 1, rgba: vec![v, v, v, 255] }
}

/// A material holding an animated texture draws the frame the texture shows when the material is drawn (set after
/// the material took it), or the fixed frame it holds; a still texture shows its one frame whatever is asked.
#[test]
fn a_material_draws_the_frame_its_texture_shows_when_drawn() {
    let mut textures = Textures::default();
    let frames: Vec<_> = (0..3).map(|i| Some(textures.insert(image(i), TextureLoad::default()))).collect();
    let still = textures.insert(image(9), TextureLoad::default());
    let mut animated = AnimatedTextures::default();
    let stage = TextureStage { mip_map_bias: -1.0, address_mode: AddressMode::Clamp, ..TextureStage::default() };
    let fire = animated.insert(frames.clone(), 0, stage);
    let held = MaterialTexture::current(fire);

    assert_eq!(animated.resolve(held), Some((frames[0], stage)));
    animated.set_frame(fire, 2);
    assert_eq!(animated.resolve(held), Some((frames[2], stage)), "the frame set after the material took it");
    assert_eq!(animated.resolve(MaterialTexture { texture: fire, frame: Some(1) }), Some((frames[1], stage)));
    assert_eq!(animated.resolve(MaterialTexture { texture: fire, frame: Some(7) }), Some((None, stage)), "past");

    let one = animated.insert(vec![Some(still)], 0, TextureStage::default());
    animated.set_frame(one, 5);
    assert_eq!(animated.resolve(MaterialTexture::current(one)).unwrap().0, Some(still), "a still texture's frame");

    let wrap = TextureStage::default();
    animated.set_stage(fire, wrap);
    assert_eq!(animated.resolve(held), Some((frames[2], wrap)), "the stage follows the texture");
}

/// A reloaded texture's frames are made again into the id its materials hold, its frame and stage kept; a stale id
/// resolves to nothing.
#[test]
fn a_refill_keeps_the_id_and_a_stale_id_finds_nothing() {
    let mut textures = Textures::default();
    let (a, b) = (textures.insert(image(1), TextureLoad::default()), textures.insert(image(2), TextureLoad::default()));
    let mut animated = AnimatedTextures::default();
    let id = animated.insert(vec![Some(a), Some(a)], 0, TextureStage::default());
    animated.set_frame(id, 1);
    animated.set_address_mode(id, AddressMode::Clamp);
    assert_eq!(animated.frame_count(id), 2);
    assert!(animated.refill(id, vec![Some(a), Some(b)]));
    let (shown, stage) = animated.resolve(MaterialTexture::current(id)).unwrap();
    assert_eq!((shown, stage.address_mode), (Some(b), AddressMode::Clamp), "the frame and stage are kept");

    let mut other = AnimatedTextures::default();
    let gone = other.insert(vec![Some(a)], 0, TextureStage::default());
    let _ = other.table.remove(gone);
    assert_eq!(other.resolve(MaterialTexture::current(gone)), None);
    assert!(!other.refill(gone, vec![Some(b)]));
    assert_eq!(other.frame_count(gone), 0);
    assert_eq!(animated.len(), 1);
}

/// A texture the renderer loaded is found again by its cache name while one of its loads is not released (GE's
/// cache: the first load decides); after the last release the next load makes a new one. Its name and load stay
/// known for the session.
#[test]
fn a_loaded_texture_is_found_by_name_until_its_last_release() {
    let mut animated = AnimatedTextures::default();
    let load = TextureLoad { drop_levels: 1, mip_maps: true, opaque: false };
    assert_eq!(animated.use_loaded("t"), None);
    let id = animated.insert_loaded("t", load, vec![None], TextureStage::default());
    assert_eq!(animated.use_loaded("t"), Some(id), "a second use");
    animated.release_loaded(id);
    assert_eq!(animated.use_loaded("t"), Some(id), "one use left, then a third");
    animated.release_loaded(id);
    animated.release_loaded(id);
    assert_eq!(animated.use_loaded("t"), None, "every use released");
    assert_eq!(animated.loaded_as(id), Some(("t", load)));
    let again = animated.insert_loaded("t", TextureLoad::default(), vec![None], TextureStage::default());
    assert_ne!(again, id);
    animated.release_loaded(id);
    assert_eq!(animated.use_loaded("t"), Some(again), "a released id's release leaves the new load alone");
    let other = animated.insert(vec![None], 0, TextureStage::default());
    assert_eq!(animated.loaded_as(other), None);
    animated.release_loaded(other);
}
