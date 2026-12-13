//! A player's unit class copy's media (`EEUnitClassUpgrade`, EEUnitClassUpgrade.cpp 0x23b61a..0x23c332; the groups
//! lane, round 1): the media and button load counts, the loads and unloads of its sounds, model, button and
//! area-effect templates and of its class's media and buttons, the media setters, and the two sounds' round robins.
//! The game resolves the owning upgrade separately for each field access. No
//! world borrow crosses a database lock, sleep, or call into another host.

/// The media slots (the order of the C++ members).
pub const EE_UNITS_MEDIA_BUTTON: usize = 0;
pub const EE_UNITS_MEDIA_MODEL: usize = 1;
pub const EE_UNITS_MEDIA_CREATION: usize = 2;
pub const EE_UNITS_MEDIA_DEATH: usize = 3;
pub const EE_UNITS_MEDIA_ACKNOWLEDGE: usize = 4;
pub const EE_UNITS_MEDIA_SELECTION: usize = 6;

/// What a media's load or unload is (the object's kind).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Media {
    /// a sound (`EESoundObject::LoadMedia`, `UnloadMedia`)
    Sound,
    /// the model (`EEModel::LoadMedia`, `UnloadMedia`)
    Model,
    /// the button (`EEButtonObject::Acquire`, `Release`)
    Button,
}

/// The two locks (`sDatabaseLock`, the unit's own `sUnitClassUpgradeLock`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Lock {
    Database,
    Upgrade,
}

/// The C++ the media bodies call.
pub trait MediaHost {
    /// the media slot's pointer and its store
    fn slot(&mut self, slot: usize) -> u64;
    fn set_slot(&mut self, slot: usize, value: u64);
    /// `mMediaCount`, `mButtonLoadCount` and their stores
    fn counts(&mut self) -> (i32, i32);
    fn set_counts(&mut self, media: i32, buttons: i32);
    /// the volatile busy flags `mIsLoadingMedia` (0), `mIsLoadingButtons` (1) and their stores
    fn busy(&mut self, which: u32) -> bool;
    fn set_busy(&mut self, which: u32, value: bool);
    /// the object's load (the sound's result: nonzero failed) and unload
    fn load(&mut self, kind: Media, object: u64) -> i32;
    fn unload(&mut self, kind: Media, object: u64);
    /// `gAEManager.LoadTemplateMedia(t)` / `UnloadTemplateMedia(t)` of the four templates
    fn templates(&mut self, load: bool);
    /// the class's `LoadMedia(player)`, `UnloadMedia(player)`, `LoadButtons(player)`, `UnloadButtons(player)`
    fn class_media(&mut self, load: bool, buttons: bool);
    fn enter(&mut self, lock: Lock);
    fn leave(&mut self, lock: Lock);
    /// `PlatSleep(1)`
    fn sleep(&mut self);
}

/// `kMedia*` (ee/EEUnitClassIDs.h)
const ACKNOWLEDGE_1: i32 = 1;
const ACKNOWLEDGE_2: i32 = 2;
const CREATION: i32 = 4;
const DEATH: i32 = 8;
const SELECTION_1: i32 = 0x10;
const SELECTION_2: i32 = 0x20;
const MODEL: i32 = 0x40;

const BUSY_MEDIA: u32 = 0;
const BUSY_BUTTONS: u32 = 1;

fn kind_of(slot: usize) -> Media {
    match slot {
        EE_UNITS_MEDIA_BUTTON => Media::Button,
        EE_UNITS_MEDIA_MODEL => Media::Model,
        _ => Media::Sound,
    }
}

fn wait_while<H: MediaHost + ?Sized>(h: &mut H, which: u32) {
    while h.busy(which) {
        h.sleep();
    }
}

/// The setters (`SetButton`, `SetModel`, `SetCreationSound`, `SetDeathSound`, `SetAcknowledgeSound(s, i)`,
/// `SetSelectionSound(s, i)`: `slot` is the member): after the media load, under the database lock, while media is
/// loaded the old one unloaded and the new one loaded.
pub fn set<H: MediaHost + ?Sized>(h: &mut H, slot: usize, value: u64) {
    wait_while(h, BUSY_MEDIA);
    h.enter(Lock::Database);
    let kind = kind_of(slot);
    let old = h.slot(slot);
    if h.counts().0 > 0 && old != 0 {
        h.unload(kind, old);
    }
    h.set_slot(slot, value);
    if h.counts().0 > 0 && value != 0 {
        h.load(kind, value);
    }
    h.leave(Lock::Database);
}

/// `LoadMedia(player, flags)`: the first request loads the chosen sounds and model (a sound that fails is dropped),
/// the button, the templates and the class's media; later requests are counted and wait for the first.
pub fn load_media<H: MediaHost + ?Sized>(h: &mut H, flags: i32) {
    h.enter(Lock::Database);
    let (media, buttons) = h.counts();
    if media == 0 {
        h.set_counts(1, buttons);
        h.set_busy(BUSY_MEDIA, true);
        h.leave(Lock::Database);
        let sounds = [
            (ACKNOWLEDGE_1, EE_UNITS_MEDIA_ACKNOWLEDGE),
            (ACKNOWLEDGE_2, EE_UNITS_MEDIA_ACKNOWLEDGE + 1),
            (SELECTION_1, EE_UNITS_MEDIA_SELECTION),
            (SELECTION_2, EE_UNITS_MEDIA_SELECTION + 1),
            (DEATH, EE_UNITS_MEDIA_DEATH),
            (CREATION, EE_UNITS_MEDIA_CREATION),
        ];
        for (flag, slot) in sounds {
            if flags & flag != 0 {
                let s = h.slot(slot);
                if s != 0 && h.load(Media::Sound, s) != 0 {
                    h.set_slot(slot, 0);
                }
            }
        }
        if flags & MODEL != 0 {
            let m = h.slot(EE_UNITS_MEDIA_MODEL);
            if m != 0 {
                h.load(Media::Model, m);
            }
        }
        let button = h.slot(EE_UNITS_MEDIA_BUTTON);
        h.load(Media::Button, button);
        h.templates(true);
        h.class_media(true, false);
        h.enter(Lock::Database);
        h.set_busy(BUSY_MEDIA, false);
    } else {
        h.set_counts(media + 1, buttons);
        h.leave(Lock::Database);
        wait_while(h, BUSY_MEDIA);
        h.enter(Lock::Database);
    }
    h.leave(Lock::Database);
}

/// The unloads of every media member (sounds, then the model), as the destructor and the last UnloadMedia make them.
fn unload_members<H: MediaHost + ?Sized>(h: &mut H) {
    for slot in [
        EE_UNITS_MEDIA_ACKNOWLEDGE,
        EE_UNITS_MEDIA_ACKNOWLEDGE + 1,
        EE_UNITS_MEDIA_SELECTION,
        EE_UNITS_MEDIA_SELECTION + 1,
        EE_UNITS_MEDIA_DEATH,
        EE_UNITS_MEDIA_CREATION,
        EE_UNITS_MEDIA_MODEL,
    ] {
        let s = h.slot(slot);
        if s != 0 {
            h.unload(kind_of(slot), s);
        }
    }
}

/// `UnloadMedia(player)`: the last request unloads the sounds, the model, the button, the templates and the class's
/// media; the others are counted down.
pub fn unload_media<H: MediaHost + ?Sized>(h: &mut H) {
    wait_while(h, BUSY_MEDIA);
    h.enter(Lock::Database);
    let (media, buttons) = h.counts();
    if media != 0 {
        if media == 1 {
            h.set_counts(0, buttons);
            unload_members(h);
            let button = h.slot(EE_UNITS_MEDIA_BUTTON);
            h.unload(Media::Button, button);
            h.templates(false);
            h.class_media(false, false);
        } else {
            h.set_counts(media - 1, buttons);
        }
    }
    h.leave(Lock::Database);
}

/// `~EEUnitClassUpgrade`'s: the sounds and model unloaded while media is loaded.
pub fn destroy<H: MediaHost + ?Sized>(h: &mut H) {
    if h.counts().0 > 0 {
        unload_members(h);
    }
}

/// `LoadButtons(player)`: the first request loads the class's buttons; later ones are counted and wait.
pub fn load_buttons<H: MediaHost + ?Sized>(h: &mut H) {
    h.enter(Lock::Upgrade);
    let (media, buttons) = h.counts();
    if buttons == 0 {
        h.set_counts(media, 1);
        h.set_busy(BUSY_BUTTONS, true);
        h.leave(Lock::Upgrade);
        h.class_media(true, true);
        h.enter(Lock::Upgrade);
        h.set_busy(BUSY_BUTTONS, false);
    } else {
        h.set_counts(media, buttons + 1);
        h.leave(Lock::Upgrade);
        wait_while(h, BUSY_BUTTONS);
        h.enter(Lock::Upgrade);
    }
    h.leave(Lock::Upgrade);
}

/// `UnloadButtons(player)`: the last request unloads the class's buttons.
pub fn unload_buttons<H: MediaHost + ?Sized>(h: &mut H) {
    wait_while(h, BUSY_BUTTONS);
    h.enter(Lock::Upgrade);
    let (media, buttons) = h.counts();
    if buttons == 1 {
        h.set_counts(media, 0);
        h.class_media(false, true);
    } else {
        h.set_counts(media, buttons - 1);
    }
    h.leave(Lock::Upgrade);
}

/// One turn per sound kind shared by all classes for this world's media lifetime.
#[derive(Debug, Default)]
pub(crate) struct SoundTurns {
    selection: usize,
    acknowledge: usize,
}

impl SoundTurns {
    pub(crate) fn slot(&mut self, selection: bool, index: i32) -> usize {
        let offset = if index == -1 {
            let turn = if selection { &mut self.selection } else { &mut self.acknowledge };
            let old = *turn;
            *turn ^= 1;
            old
        } else {
            index as usize
        };
        (if selection { EE_UNITS_MEDIA_SELECTION } else { EE_UNITS_MEDIA_ACKNOWLEDGE }) + offset
    }
}

impl crate::World {
    /// Resolve the sound while the upgrade is live, before invoking the audio host.
    pub fn upgrade_sound(&mut self, handle: u64, selection: bool, index: i32) -> u64 {
        let Some(links) = self.upgrade(handle).map(|u| u.links) else {
            return 0;
        };
        links.media_slot(self.sound_turns.slot(selection, index))
    }
}

// ---- the game's host (EEUnitClassUpgrade.cpp)

/// The entry point's operations.
pub const EE_UNITS_UPGRADE_MEDIA_SET: i32 = 0;
pub const EE_UNITS_UPGRADE_MEDIA_LOAD: i32 = 1;
pub const EE_UNITS_UPGRADE_MEDIA_UNLOAD: i32 = 2;
pub const EE_UNITS_UPGRADE_MEDIA_DESTROY: i32 = 3;
pub const EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS: i32 = 4;
pub const EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS: i32 = 5;
pub const EE_UNITS_UPGRADE_MEDIA_ACKNOWLEDGE_SOUND: i32 = 6;
pub const EE_UNITS_UPGRADE_MEDIA_SELECTION_SOUND: i32 = 7;

/// The host's operations (`ee_units_upgrade_host`).
pub const EE_UNITS_UPGRADE_OP_SOUND_LOAD: i32 = 1;
pub const EE_UNITS_UPGRADE_OP_SOUND_UNLOAD: i32 = 2;
pub const EE_UNITS_UPGRADE_OP_MODEL_LOAD: i32 = 3;
pub const EE_UNITS_UPGRADE_OP_MODEL_UNLOAD: i32 = 4;
pub const EE_UNITS_UPGRADE_OP_DATABASE_ENTER: i32 = 13;
pub const EE_UNITS_UPGRADE_OP_DATABASE_LEAVE: i32 = 14;
pub const EE_UNITS_UPGRADE_OP_UPGRADE_ENTER: i32 = 15;
pub const EE_UNITS_UPGRADE_OP_UPGRADE_LEAVE: i32 = 16;

#[cfg(not(test))]
pub mod game {
    use super::*;
    use std::ffi::c_void;
    use std::sync::atomic::Ordering;

    #[inline]
    fn ptr_mut(h: u64) -> *mut c_void {
        std::ptr::with_exposed_provenance_mut(h as usize)
    }

    /// `ee_gamecpp_db_button_acquire(button)` or its release (the host's answer: 0)
    fn button(object: u64, acquire: bool) -> i32 {
        let b = ptr_mut(object);
        {
            if acquire {
                (crate::host::game().ee_gamecpp_db_button_acquire)(b);
            } else {
                (crate::host::game().ee_gamecpp_db_button_release)(b);
            }
        }
        0
    }

    use crate::ids::StatsHandle;
    use crate::world::unit_class_upgrade::{upgrade_class_handle, with_upgrade, with_upgrade_mut};

    /// The parts of a live upgrade needed by the loader. Refresh after each callback or lock
    /// transition, since another loader may have replaced media or completed a pending load.
    struct MediaSnapshot {
        links: crate::world::stats_fields::EeUnitsUnitClassUpgradeLinks,
        counts: (i32, i32),
        templates: [i32; 4],
        loading_media: bool,
        loading_buttons: bool,
    }

    enum MediaChange {
        Slot(usize, u64),
        Counts(i32, i32),
        Loading(u32, bool),
    }

    struct Game {
        upgrade: StatsHandle,
        player: u64,
    }

    impl Game {
        fn snapshot(&self) -> Option<MediaSnapshot> {
            with_upgrade(self.upgrade.raw_u64(), |u| MediaSnapshot {
                loading_media: u.is_loading_media.load(Ordering::Acquire),
                loading_buttons: u.is_loading_buttons.load(Ordering::Acquire),
                links: u.links,
                counts: (u.fields.mMediaCount, u.fields.mButtonLoadCount),
                templates: u.fields.mAreaEffectTemplates,
            })
        }

        fn apply(&self, change: MediaChange) {
            with_upgrade_mut(self.upgrade.raw_u64(), |u| match change {
                MediaChange::Slot(slot, value) => u.links.set_media_slot(slot, value),
                MediaChange::Counts(media, buttons) => {
                    u.fields.mMediaCount = media;
                    u.fields.mButtonLoadCount = buttons;
                }
                MediaChange::Loading(which, value) => {
                    let flag = if which == BUSY_MEDIA { &u.is_loading_media } else { &u.is_loading_buttons };
                    flag.store(value, Ordering::Release);
                }
            });
        }

        fn op(&mut self, op: i32, object: u64) -> i32 {
            match op {
                EE_UNITS_UPGRADE_OP_SOUND_LOAD => (crate::host::game().ee_units_snd_media)(object, true),
                EE_UNITS_UPGRADE_OP_SOUND_UNLOAD => {
                    (crate::host::game().ee_units_snd_media)(object, false);
                    0
                }
                EE_UNITS_UPGRADE_OP_MODEL_LOAD => {
                    (crate::host::game().ee_units_media_load)(object, true);
                    0
                }
                EE_UNITS_UPGRADE_OP_MODEL_UNLOAD => {
                    (crate::host::game().ee_units_media_load)(object, false);
                    0
                }
                _ => (crate::host::game().ee_units_upgrade_host)(op),
            }
        }
    }

    impl MediaHost for Game {
        fn slot(&mut self, slot: usize) -> u64 {
            self.snapshot().map_or(0, |s| s.links.media_slot(slot))
        }
        fn set_slot(&mut self, slot: usize, value: u64) {
            self.apply(MediaChange::Slot(slot, value));
        }
        fn counts(&mut self) -> (i32, i32) {
            self.snapshot().map(|s| s.counts).unwrap_or_default()
        }
        fn set_counts(&mut self, media: i32, buttons: i32) {
            self.apply(MediaChange::Counts(media, buttons));
        }
        fn busy(&mut self, which: u32) -> bool {
            self.snapshot().is_some_and(|s| if which == BUSY_MEDIA { s.loading_media } else { s.loading_buttons })
        }
        fn set_busy(&mut self, which: u32, value: bool) {
            self.apply(MediaChange::Loading(which, value));
        }
        fn load(&mut self, kind: Media, object: u64) -> i32 {
            match kind {
                Media::Sound => self.op(EE_UNITS_UPGRADE_OP_SOUND_LOAD, object),
                Media::Model => self.op(EE_UNITS_UPGRADE_OP_MODEL_LOAD, object),
                Media::Button => button(object, true),
            }
        }
        fn unload(&mut self, kind: Media, object: u64) {
            match kind {
                Media::Sound => self.op(EE_UNITS_UPGRADE_OP_SOUND_UNLOAD, object),
                Media::Model => self.op(EE_UNITS_UPGRADE_OP_MODEL_UNLOAD, object),
                Media::Button => button(object, false),
            };
        }
        fn templates(&mut self, load: bool) {
            // `ee_screens_aem_template_media(&gAEManager, t, load)` (units round 21: was the host's case)
            let manager = (crate::host::game().g_ae_manager)() as usize;
            let Some(templates) = self.snapshot().map(|s| s.templates) else {
                return;
            };
            for t in templates {
                (crate::host::game().ee_screens_aem_template_media)(manager, t as u32 as u64, load);
            }
        }
        fn class_media(&mut self, load: bool, buttons: bool) {
            // the class's LoadMedia/UnloadMedia (the kinds' dispatcher) or LoadButtons/UnloadButtons for the call's
            // player (units round 21: were the host's cases)
            use crate::units::cls_dispatch::{EE_UNITS_BODY_LOAD_MEDIA, EE_UNITS_BODY_UNLOAD_MEDIA};
            use crate::units::uc_media::{EE_UNITS_UC_DO_LOAD_BUTTONS, EE_UNITS_UC_DO_UNLOAD_BUTTONS};
            let Some(class) = upgrade_class_handle(self.upgrade.raw_u64()) else { return };
            let player = self.player;
            if buttons {
                let what = if load { EE_UNITS_UC_DO_LOAD_BUTTONS } else { EE_UNITS_UC_DO_UNLOAD_BUTTONS };
                crate::units::uc_create::game::call(what, [class, 0, player], [0, 0], None, None);
            } else {
                let row = if load { EE_UNITS_BODY_LOAD_MEDIA } else { EE_UNITS_BODY_UNLOAD_MEDIA };
                crate::units::uck_dispatch::game::call(row, [class, 0, player], [0, 0], None);
            }
        }
        fn enter(&mut self, lock: Lock) {
            let op = if lock == Lock::Database {
                EE_UNITS_UPGRADE_OP_DATABASE_ENTER
            } else {
                EE_UNITS_UPGRADE_OP_UPGRADE_ENTER
            };
            self.op(op, 0);
        }
        fn leave(&mut self, lock: Lock) {
            let op = if lock == Lock::Database {
                EE_UNITS_UPGRADE_OP_DATABASE_LEAVE
            } else {
                EE_UNITS_UPGRADE_OP_UPGRADE_LEAVE
            };
            self.op(op, 0);
        }
        fn sleep(&mut self) {
            ee_base::plat_core::time::PlatSleep(1);
        }
    }

    /// Choose a sound for a live upgrade, releasing the world before audio playback.
    pub fn sound(upgrade: u64, selection: bool, index: i32) -> u64 {
        crate::world::game_hooks::with_world_mut(|w| w.upgrade_sound(upgrade, selection, index))
    }

    /// `EEUnitClassUpgrade`'s media members (`op` an `EE_UNITS_UPGRADE_MEDIA_*`; `arg` the slot, the flags or the
    /// sound's index; `value` the setter's object): the sounds' getters answer the sound.
    pub fn ee_units_upgrade_media(upgrade: u64, op: i32, arg: i32, player: u64, value: u64) -> u64 {
        let Some(upgrade) = StatsHandle::from_u64(upgrade) else {
            return 0;
        };
        if matches!(op, EE_UNITS_UPGRADE_MEDIA_ACKNOWLEDGE_SOUND | EE_UNITS_UPGRADE_MEDIA_SELECTION_SOUND) {
            return sound(upgrade.raw_u64(), op == EE_UNITS_UPGRADE_MEDIA_SELECTION_SOUND, arg);
        }
        let mut h = Game { upgrade, player };
        if h.snapshot().is_none() {
            return 0;
        };
        match op {
            EE_UNITS_UPGRADE_MEDIA_SET => set(&mut h, arg as usize, value),
            EE_UNITS_UPGRADE_MEDIA_LOAD => load_media(&mut h, arg),
            EE_UNITS_UPGRADE_MEDIA_UNLOAD => unload_media(&mut h),
            EE_UNITS_UPGRADE_MEDIA_DESTROY => destroy(&mut h),
            EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS => load_buttons(&mut h),
            EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS => unload_buttons(&mut h),
            _ => {}
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[derive(Default)]
    struct Fake {
        slots: [u64; 8],
        counts: (i32, i32),
        busy: [bool; 2],
        log: Vec<String>,
        failing: u64,
    }

    impl MediaHost for Fake {
        fn slot(&mut self, slot: usize) -> u64 {
            self.slots[slot]
        }
        fn set_slot(&mut self, slot: usize, value: u64) {
            self.slots[slot] = value;
        }
        fn counts(&mut self) -> (i32, i32) {
            self.counts
        }
        fn set_counts(&mut self, media: i32, buttons: i32) {
            self.counts = (media, buttons);
        }
        fn busy(&mut self, which: u32) -> bool {
            self.busy[which as usize]
        }
        fn set_busy(&mut self, which: u32, value: bool) {
            self.busy[which as usize] = value;
        }
        fn load(&mut self, kind: Media, object: u64) -> i32 {
            self.log.push(format!("load {kind:?} {object}"));
            i32::from(object == self.failing)
        }
        fn unload(&mut self, kind: Media, object: u64) {
            self.log.push(format!("unload {kind:?} {object}"));
        }
        fn templates(&mut self, load: bool) {
            self.log.push(format!("templates {load}"));
        }
        fn class_media(&mut self, load: bool, buttons: bool) {
            self.log.push(format!("class {load} {buttons}"));
        }
        fn enter(&mut self, _lock: Lock) {}
        fn leave(&mut self, _lock: Lock) {}
        fn sleep(&mut self) {
            self.busy = [false; 2];
        }
    }

    #[test]
    fn the_first_load_loads_and_the_last_unload_unloads() {
        let mut f = Fake { slots: [1, 2, 3, 4, 5, 6, 7, 8], failing: 5, ..Default::default() };
        load_media(&mut f, 0x7f);
        assert_eq!(f.counts.0, 1);
        assert_eq!(f.slots[4], 0, "the failed acknowledge sound dropped");
        assert_eq!(
            f.log,
            vec![
                "load Sound 5",
                "load Sound 6",
                "load Sound 7",
                "load Sound 8",
                "load Sound 4",
                "load Sound 3",
                "load Model 2",
                "load Button 1",
                "templates true",
                "class true false"
            ]
        );
        load_media(&mut f, 0x7f);
        assert_eq!(f.counts.0, 2);
        f.log.clear();
        unload_media(&mut f);
        assert!(f.log.is_empty());
        unload_media(&mut f);
        assert_eq!(f.counts.0, 0);
        assert_eq!(f.log[0], "unload Sound 6", "the dropped sound is not unloaded");
        assert_eq!(f.log.last().unwrap(), "class false false");
        // a setter swaps the loads only while media is loaded
        f.log.clear();
        set(&mut f, EE_UNITS_MEDIA_DEATH, 9);
        assert!(f.log.is_empty());
        f.counts.0 = 1;
        set(&mut f, EE_UNITS_MEDIA_BUTTON, 10);
        assert_eq!(f.log, vec!["unload Button 1", "load Button 10"]);
    }

    #[test]
    fn buttons_count_and_sounds_alternate() {
        let mut f = Fake::default();
        load_buttons(&mut f);
        load_buttons(&mut f);
        assert_eq!(f.counts.1, 2);
        unload_buttons(&mut f);
        unload_buttons(&mut f);
        assert_eq!(f.counts.1, 0);
        assert_eq!(f.log, vec!["class true true", "class false true"]);
        let mut turns = SoundTurns::default();
        assert_eq!(turns.slot(false, 1), 5);
        assert_eq!(turns.slot(false, -1), 4);
        let a = turns.slot(true, -1);
        let b = turns.slot(true, -1);
        assert_ne!(a, b);
        assert!((6..8).contains(&a) && (6..8).contains(&b));
    }
}
