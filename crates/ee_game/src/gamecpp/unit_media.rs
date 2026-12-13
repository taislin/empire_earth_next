//! Sound, sound-manager, and graphic-effect helpers for the unit hosts (sim round 2).
//!
//! `ee_sim`'s unit hosts answer `EESoundObject`, `SESoundManager`, `SESMInstanceNode`, and `EEGraphicEffect`
//! operations through these exports instead of calling back into C++.

use std::ffi::c_void;

use ee_audio::sound::managerobj::{
    ee_sound_manager_node_instance_id, ee_sound_manager_node_is_looping, ee_sound_manager_node_sample_id,
    ee_sound_manager_node_set_parameters, ee_sound_manager_play, ee_sound_manager_play_node,
    ee_sound_manager_stop_node,
};
use ee_audio::sound::objects::{ee_sound_node_dereference, ee_sound_node_reference};

use crate::preload_media::{
    effect_load, effect_unload, media_load_inner, play_sound, sound_load_media, sound_obj, sound_unload_media,
};

fn sound_manager() -> usize {
    super::globals::get!(gSoundManager) as usize
}

/// `EESoundObject::Get(index)`.
pub fn ee_units_snd_get(index: u32) -> *mut c_void {
    crate::preload_media::sound_get(index) as *mut c_void
}

/// `EESoundObject::LoadMedia` (`load`) / `UnloadMedia` (`!load`).
pub fn ee_units_snd_media(sound: u64, load: bool) -> i32 {
    if load {
        sound_load_media(sound as usize)
    } else {
        sound_unload_media(sound as usize)
    }
}

/// `EESoundObject::Play(vol, pan, pitch)`.
pub fn ee_units_snd_play(sound: u64, vol: f32, pan: f32, pitch: f32) -> i32 {
    play_sound(sound as usize, vol, pan, pitch)
}

/// `EESoundObject::mVolume`.
pub fn ee_units_snd_volume(sound: u64) -> f32 {
    crate::preload_media::sound_fields(sound as usize).mVolume
}

/// `gSoundManager->Play(sound->mSampleID, vol, pan, pitch, looping, NULL)`.
/// If `use_sound_vol` is true, `vol` is replaced by `sound->mVolume`.
/// If `use_sound_looping` is true, `looping` is `sound->mLooping`, else `false`.
pub fn ee_units_snd_play_sample(
    sound: u64,
    vol: f32,
    pan: f32,
    pitch: f32,
    use_sound_vol: bool,
    use_sound_looping: bool,
) {
    let Some(s) = sound_obj(sound as usize) else { return };
    let fields = s.fields();
    let v = if use_sound_vol { fields.mVolume } else { vol };
    let l = use_sound_looping && fields.mLooping;
    ee_sound_manager_play(sound_manager(), s.sample(), v, pan, pitch, l);
}

/// `gSoundManager->PlayAndReturnReferencedNode(sound->mSampleID, vol, pan, pitch, sound->mLooping, name)`.
pub fn ee_units_snd_play_node(sound: u64, vol: f32, pan: f32, pitch: f32) -> u64 {
    let Some(s) = sound_obj(sound as usize) else { return 0 };
    ee_sound_manager_play_node(sound_manager(), s.sample(), vol, pan, pitch, s.fields().mLooping) as u64
}

/// `SESMInstanceNode` / `gSoundManager` node operations:
/// 0=Reference, 1=Dereference, 2=Stop(false), 3=Stop(!GetIsLooping), 4=GetIsLooping,
/// 5=UIsNone32(GetInstanceID), 6=GetSampleID, 7=SetSoundParameters(f0, f1, f2).
pub fn ee_units_snd_node_op(n: usize, op: i32, f0: f32, f1: f32, f2: f32) -> i64 {
    let m = sound_manager();
    match op {
        0 => {
            ee_sound_node_reference(n);
            0
        }
        1 => {
            ee_sound_node_dereference(n);
            0
        }
        2 => {
            ee_sound_manager_stop_node(m, n, false);
            0
        }
        3 => {
            let looping = ee_sound_manager_node_is_looping(m, n);
            ee_sound_manager_stop_node(m, n, !looping);
            0
        }
        4 => i64::from(ee_sound_manager_node_is_looping(m, n)),
        5 => i64::from(ee_sound_manager_node_instance_id(m, n) == u32::MAX),
        6 => {
            let id = ee_sound_manager_node_sample_id(m, n);
            let wide = if id >= 0xffff_fffe { id as i32 as i32 as u32 } else { id as u32 };
            wide as i64
        }
        7 => {
            ee_sound_manager_node_set_parameters(m, n, f0, f1, f2);
            0
        }
        _ => 0,
    }
}

/// `EEGraphicEffect::Load(false)` (`load`) / `Unload()` (`!load`).
pub fn ee_units_fx_media(effect: u64, load: bool) {
    if load {
        effect_load(effect as usize, false);
    } else {
        effect_unload(effect as usize);
    }
}

/// `EEMedia::Get(index)` (`ee_db_media`).
pub fn ee_units_media_get(index: u32) -> *mut c_void {
    ee_data::db_tables::media().at(index as usize)
}

/// `EEModel::LoadMedia()` (`load`) / `UnloadMedia()` (`!load`).
pub fn ee_units_media_load(media: u64, load: bool) -> i32 {
    media_load_inner(media as usize, load)
}

/// `EEButtonObject::Get(index)` (`ee_db_buttons`).
pub fn ee_units_btn_get(index: i32) -> *mut c_void {
    if index < 0 {
        return std::ptr::null_mut();
    }
    ee_data::db_tables::buttons().at(index as usize)
}

/// `ee_gamecpp_db_button_acquire(EEButtonObject::Get(index))` (`acquire`) / `release` (`!acquire`).
pub fn ee_units_btn_acquire(index: i32, acquire: bool) {
    let btn = ee_units_btn_get(index);
    if acquire {
        super::db_media::ee_gamecpp_db_button_acquire(btn);
    } else {
        super::db_media::ee_gamecpp_db_button_release(btn);
    }
}
