//! The EE lobby's sounds as Rust objects (R6 WONLobby round 7; the original EELobbySound.cpp): EELobbyMusic (the
//! lobby music: "playing" it raises the game's music volume to the player's setting, stopping it sets 0, resuming
//! plays again), EELobbySound (a lobby sound effect: a sample of the engine's sound manager, played once at full
//! volume, centred, its playing instance remembered; stopping stops that instance; freeing unloads the sample) and
//! EELobbySoundDecoder's load (a sample of the path, or none without a sound manager).
//!
//! Since R6 WON GUI round 41 the C++ classes are gone: a lobby sound is ee_won_core's Sound with one of
//! these as its hook (the music made by `ee_won_eesound_music`, the effects by the decoder `install_decoder`
//! installs). Every call on the game's sound manager is one op of the host
//! registered by the game. A decoder passes the sample path as a borrowed byte slice.

use std::sync::atomic::{AtomicU32, Ordering};

/// The two kinds.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeSoundKind {
    Music = 0,
    Effect = 1,
}

/// The host's ops.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeSoundOp {
    /// Restore the configured music volume.
    MusicVolumeOn = 2,
    /// Silence menu music.
    MusicVolumeOff,
    /// `gSoundManager != NULL` (0 or 1).
    HasSoundManager,
    /// `gSoundManager->Unload(a)`.
    Unload,
    /// `gSoundManager->Play(a, 1.0f, 0.0f, 1.0f, false, NULL)`: the instance.
    Play,
    /// `gSoundManager->Stop(a, false)`.
    Stop,
    /// `gSoundManager->Load(path, 0, 1)` : the sample.
    Load,
}

/// The inward calls (the classes' virtuals).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonEeSoundCall {
    /// `PlayHook()`.
    Play = 1,
    /// `StopHook()`.
    Stop,
    /// `ResumeHook()` (the music's; an effect's is the base's empty one).
    Resume,
    /// a member: 0 `mSampleID`, 1 `mInstanceID`.
    Field,
}

/// The object identifies a recording fixture, zero in the live lobby.
/// Only Load uses a path. Playback operations take a numeric id.
pub type EeWonEeSoundHostFn = Option<fn(obj: isize, op: EeWonEeSoundOp, a: isize, path: &[u8]) -> isize>;

/// The original's "no instance" (`-1` in an `unsigned long`; `UIsNone32`).
const NONE: u32 = u32::MAX;

/// One lobby sound.
pub struct EeWonEeSound {
    obj: isize,
    kind: EeWonEeSoundKind,
    host: EeWonEeSoundHostFn,
    sample: u32,
    instance: AtomicU32,
}

fn call_host(host: EeWonEeSoundHostFn, obj: isize, op: EeWonEeSoundOp, a: isize) -> isize {
    match host {
        Some(h) => h(obj, op, a, &[]),
        None => 0,
    }
}

impl EeWonEeSound {
    pub fn new(obj: isize, kind: EeWonEeSoundKind, host: EeWonEeSoundHostFn, sample: u32) -> Self {
        EeWonEeSound { obj, kind, host, sample, instance: AtomicU32::new(NONE) }
    }

    fn op(&self, op: EeWonEeSoundOp, a: isize) -> isize {
        call_host(self.host, self.obj, op, a)
    }

    fn play(&self) {
        match self.kind {
            EeWonEeSoundKind::Music => {
                if self.op(EeWonEeSoundOp::HasSoundManager, 0) != 0 {
                    self.op(EeWonEeSoundOp::MusicVolumeOn, 0);
                }
            }
            EeWonEeSoundKind::Effect => {
                if self.op(EeWonEeSoundOp::HasSoundManager, 0) != 0 {
                    let i = self.op(EeWonEeSoundOp::Play, self.sample as isize);
                    self.instance.store(i as u32, Ordering::Relaxed);
                }
            }
        }
    }

    fn stop(&self) {
        match self.kind {
            EeWonEeSoundKind::Music => {
                if self.op(EeWonEeSoundOp::HasSoundManager, 0) != 0 {
                    self.op(EeWonEeSoundOp::MusicVolumeOff, 0);
                }
            }
            EeWonEeSoundKind::Effect => {
                let instance = self.instance.swap(NONE, Ordering::Relaxed);
                if self.op(EeWonEeSoundOp::HasSoundManager, 0) != 0 && instance != NONE {
                    self.op(EeWonEeSoundOp::Stop, instance as isize);
                }
            }
        }
    }

    pub fn call(&self, call: EeWonEeSoundCall, a: isize) -> isize {
        match call {
            EeWonEeSoundCall::Play => self.play(),
            EeWonEeSoundCall::Stop => self.stop(),
            EeWonEeSoundCall::Resume => {
                if self.kind == EeWonEeSoundKind::Music {
                    self.play();
                }
            }
            EeWonEeSoundCall::Field => {
                return match a {
                    0 => self.sample as isize,
                    1 => self.instance.load(Ordering::Relaxed) as isize,
                    _ => 0,
                }
            }
        }
        0
    }

    /// The effect's destructor: its sample unloaded.
    fn release(&self) {
        if self.kind == EeWonEeSoundKind::Effect && self.op(EeWonEeSoundOp::HasSoundManager, 0) != 0 {
            self.op(EeWonEeSoundOp::Unload, self.sample as isize);
        }
    }
}

impl Drop for EeWonEeSound {
    fn drop(&mut self) {
        self.release();
    }
}

/// Preserve the original C string boundary and unsigned sample id.
pub(crate) fn ee_won_eesound_load(host: EeWonEeSoundHostFn, path: &[u8]) -> i64 {
    let Some(host) = host else {
        return -1;
    };
    if host(0, EeWonEeSoundOp::HasSoundManager, 0, &[]) == 0 {
        return -1;
    }
    let path = path.split(|&b| b == 0).next().unwrap_or_default();
    host(0, EeWonEeSoundOp::Load, 0, path) as u32 as i64
}

static HOST: std::sync::Mutex<EeWonEeSoundHostFn> = std::sync::Mutex::new(None);

fn game_host() -> EeWonEeSoundHostFn {
    *HOST.lock().unwrap()
}

pub fn ee_won_eesound_register(host: EeWonEeSoundHostFn) {
    *HOST.lock().unwrap() = host;
}

/// A sound's hook: the game's music or effect (an effect's sample unloaded when its sound goes).
struct Hook(EeWonEeSound);

impl ee_won_core::sound::SoundHook for Hook {
    fn play(&self) {
        self.0.call(EeWonEeSoundCall::Play, 0);
    }
    fn stop(&self) {
        self.0.call(EeWonEeSoundCall::Stop, 0);
    }
    fn resume(&self) {
        self.0.call(EeWonEeSoundCall::Resume, 0);
    }
}

/// `new EELobbyMusic(SoundDescriptor("", 2))`: the lobby music.
pub(crate) fn ee_won_eesound_music() -> ee_won_core::sound::Sound {
    let hook = Hook(EeWonEeSound::new(0, EeWonEeSoundKind::Music, game_host(), 0));
    ee_won_core::sound::Sound::new(2, b"", Some(Box::new(hook)))
}

/// EELobbySoundDecoder::Decode: an effect of the path's sample, none without a sound manager.
fn decode_effect(path: &[u8]) -> Option<Box<dyn ee_won_core::sound::SoundHook>> {
    let host = game_host();
    let sample = ee_won_eesound_load(host, path);
    if sample < 0 {
        return None;
    }
    Some(Box::new(Hook(EeWonEeSound::new(0, EeWonEeSoundKind::Effect, host, sample as u32))))
}

/// `LOBBY_SOUND(row)->call(a)`: a call on one of the lobby's resource sounds (nothing when it has none).
pub(crate) fn res_sound(row: crate::resource::EeWonLobbyRes, call: ee_won_core::sound::SoundCall, a: isize) -> isize {
    crate::resource::sound_call(row as usize, call, a)
}

/// `gEELobbyRootWindow->SetSoundDecoder(new EELobbySoundDecoder)`.
pub(crate) fn install_decoder() {
    ee_won_core::sound::set_decoder(Some(decode_effect));
}

#[cfg(test)]
#[path = "eesound_tests.rs"]
mod tests;
