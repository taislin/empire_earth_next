//! The lobby's sounds (R6 WON GUI round 41): WONAPI's Sound, SoundDescriptor and SoundDecoder (Sound.cpp,
//! SoundDecoder.cpp) and the game's EELobbyMusic, EELobbySound and EELobbySoundDecoder (EELobbySound.cpp) as one
//! Rust object, [`Sound`]. The lobby's resource table owns these through [`crate::soundobj::SoundSlot`].
//!
//! A sound keeps the descriptor's flags ([`MUTED`]) and path and its looping flag; what playing it does is its
//! hook, the game's music or effect (ee_won_lobby eesound.rs); a sound without one (the window manager's without a
//! decoder) plays nothing. The decoder (`WindowManager::DecodeSound`'s `mSoundDecoder`, the game's
//! EELobbySoundDecoder) is the function [`set_decoder`] installs.

use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::Mutex;

/// The descriptor's muted flag (`Sound::SetMuted`, `GetMuted`).
pub const MUTED: i32 = 4;

/// What playing a sound does (the original's PlayHook, StopHook and ResumeHook virtuals; RewindHook was empty in
/// every class). Dropped with the sound (EELobbySound's destructor unloads its sample).
pub trait SoundHook: Send + Sync {
    fn play(&self);
    fn stop(&self);
    fn resume(&self) {}
}

/// A sound's methods ([`Sound::call`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SoundCall {
    /// `Play()`: the hook's play unless muted.
    Play,
    /// `Stop()`.
    Stop,
    /// `Resume()`.
    Resume,
    /// `Rewind()` (no hook rewinds).
    Rewind,
    /// `SetLooping(a != 0)`.
    SetLooping,
    /// `SetMuted(a != 0)`: muting stops it.
    SetMuted,
    /// `GetMuted()` (0 or 1).
    GetMuted,
    /// the looping flag (0 or 1).
    Looping,
    /// the descriptor's flags.
    Flags,
}

/// One sound.
pub struct Sound {
    flags: AtomicI32,
    looping: AtomicBool,
    path: Vec<u8>,
    hook: Option<Box<dyn SoundHook>>,
}

impl Sound {
    /// A sound of the flags `flags` and the path `path`, playing through `hook` (`new Sound`).
    pub fn new(flags: i32, path: &[u8], hook: Option<Box<dyn SoundHook>>) -> Self {
        Sound { flags: AtomicI32::new(flags), looping: AtomicBool::new(false), path: path.to_vec(), hook }
    }

    fn muted(&self) -> bool {
        self.flags.load(Ordering::Relaxed) & MUTED != 0
    }

    fn stop(&self) {
        if let Some(h) = &self.hook {
            h.stop();
        }
    }

    /// The path of the descriptor it was made from.
    pub fn path(&self) -> &[u8] {
        &self.path
    }

    /// One of the sound's methods: `a` its argument; answers its value (0 for the methods without one).
    pub fn call(&self, call: SoundCall, a: isize) -> isize {
        match call {
            SoundCall::Play => {
                if !self.muted() {
                    if let Some(h) = &self.hook {
                        h.play();
                    }
                }
            }
            SoundCall::Stop => self.stop(),
            SoundCall::Resume => {
                if let Some(h) = &self.hook {
                    h.resume();
                }
            }
            SoundCall::Rewind => {}
            SoundCall::SetLooping => self.looping.store(a != 0, Ordering::Relaxed),
            SoundCall::SetMuted => {
                if a == 0 {
                    self.flags.fetch_and(!MUTED, Ordering::Relaxed);
                } else if self.flags.fetch_or(MUTED, Ordering::Relaxed) & MUTED == 0 {
                    self.stop();
                }
            }
            SoundCall::GetMuted => return isize::from(self.muted()),
            SoundCall::Looping => return isize::from(self.looping.load(Ordering::Relaxed)),
            SoundCall::Flags => return self.flags.load(Ordering::Relaxed) as isize,
        }
        0
    }
}

/// The decoder: a hook for a path (`None`: no sound).
pub type SoundDecoder = fn(&[u8]) -> Option<Box<dyn SoundHook>>;

static DECODER: Mutex<Option<SoundDecoder>> = Mutex::new(None);

/// `WindowManager::SetSoundDecoder` (the game's EELobbySoundDecoder, or none).
pub fn set_decoder(d: Option<SoundDecoder>) {
    *DECODER.lock().unwrap_or_else(|e| e.into_inner()) = d;
}

/// `WindowManager::DecodeSound(desc)`: a plain sound without a decoder, else the decoder's (`None` when it has none).
pub fn decode(flags: i32, path: &[u8]) -> Option<Sound> {
    let d = *DECODER.lock().unwrap_or_else(|e| e.into_inner());
    match d {
        None => Some(Sound::new(flags, path, None)),
        Some(d) => d(path).map(|h| Sound::new(flags, path, Some(h))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;
    use std::sync::Mutex;

    struct Log(Arc<Mutex<Vec<&'static str>>>);
    impl SoundHook for Log {
        fn play(&self) {
            self.0.lock().unwrap().push("play");
        }
        fn stop(&self) {
            self.0.lock().unwrap().push("stop");
        }
        fn resume(&self) {
            self.0.lock().unwrap().push("resume");
        }
    }
    impl Drop for Log {
        fn drop(&mut self) {
            self.0.lock().unwrap().push("drop");
        }
    }

    #[test]
    fn muting_stops_and_silences() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let s = Sound::new(1, b"a.wav", Some(Box::new(Log(log.clone()))));
        s.call(SoundCall::Play, 0);
        s.call(SoundCall::SetMuted, 1);
        s.call(SoundCall::SetMuted, 1); // already muted: no stop
        assert_eq!(s.call(SoundCall::GetMuted, 0), 1);
        assert_eq!(s.call(SoundCall::Flags, 0), 5);
        s.call(SoundCall::Play, 0); // muted: nothing
        s.call(SoundCall::Resume, 0); // the hook's, muted or not
        s.call(SoundCall::SetMuted, 0);
        s.call(SoundCall::SetLooping, 1);
        assert_eq!(s.call(SoundCall::Looping, 0), 1);
        assert_eq!(s.path(), b"a.wav");
        drop(s);
        assert_eq!(*log.lock().unwrap(), ["play", "stop", "resume", "drop"]);
    }

    #[test]
    fn decoding() {
        fn none(_: &[u8]) -> Option<Box<dyn SoundHook>> {
            None
        }
        set_decoder(None);
        let s = decode(0, b"x").expect("a plain sound");
        s.call(SoundCall::Play, 0); // no hook: nothing
        set_decoder(Some(none));
        assert!(decode(0, b"x").is_none());
        set_decoder(None);
    }
}
