//! A lobby sound resource. A call owns the sound until the callback returns,
//! even when the resource is replaced or cleared during playback.

use crate::sound::{Sound, SoundCall};
use std::sync::{Arc, Mutex};

#[derive(Default)]
pub struct SoundSlot(Mutex<Option<Arc<Sound>>>);

impl SoundSlot {
    pub const fn new() -> Self {
        Self(Mutex::new(None))
    }

    pub fn replace(&self, sound: Option<Sound>) {
        let next = sound.map(Arc::new);
        // Unloading an effect calls the game. Do it outside the resource lock.
        let previous = std::mem::replace(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()), next);
        drop(previous);
    }

    pub fn call(&self, call: SoundCall, arg: isize) -> isize {
        let sound = self.0.lock().unwrap_or_else(|e| e.into_inner()).clone();
        sound.map_or(0, |s| s.call(call, arg))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sound::SoundHook;
    use std::sync::Weak;

    struct Hook(Weak<SoundSlot>, Arc<Mutex<Vec<&'static str>>>);

    impl SoundHook for Hook {
        fn play(&self) {
            self.0.upgrade().unwrap().replace(None);
            self.1.lock().unwrap().push("played");
        }
        fn stop(&self) {}
    }

    impl Drop for Hook {
        fn drop(&mut self) {
            self.1.lock().unwrap().push("unloaded");
        }
    }

    #[test]
    fn clearing_during_play_keeps_the_sample_until_the_callback_returns() {
        let slot = Arc::new(SoundSlot::new());
        let log = Arc::new(Mutex::new(Vec::new()));
        let hook = Hook(Arc::downgrade(&slot), Arc::clone(&log));
        slot.replace(Some(Sound::new(2, b"click.wav", Some(Box::new(hook)))));
        assert_eq!(slot.call(SoundCall::Flags, 0), 2);
        slot.call(SoundCall::Play, 0);
        assert_eq!(slot.call(SoundCall::Flags, 0), 0);
        slot.call(SoundCall::Play, 0);
        assert_eq!(*log.lock().unwrap(), ["played", "unloaded"]);
    }
}
