//! A player's unit class copy's media (`EEUnitClassUpgrade`, EEUnitClassUpgrade.cpp 0x23b61a..0x23c332; the groups
//! lane, round 1): the media and button load counts, the loads and unloads of its sounds, model, button and
//! area-effect templates and of its class's media and buttons, the media setters, and the two sounds' round robins.
//! The game resolves the owning upgrade again after host callbacks. No
//! world borrow crosses a database lock, loader wait, or call into another host.

#[cfg(not(test))]
use crate::world::game_hooks::SharedWorld;
use crate::world::unit_class_fields::{ButtonHandle, GraphicObjectHandle};

#[cfg(not(test))]
impl SharedWorld {
    pub(crate) fn object_media(&self, handle: usize, load: bool) -> i32 {
        load_object(&self.graphics, &self.graphic_effects, &self.sounds, handle, load)
    }
}

/// Resolve graphics, sound samples and graphic effects in the owning
/// catalogs. Release each library lock before I/O.
#[cfg(not(test))]
pub(crate) fn load_object(
    graphics: &crate::geom::graphic_store::GraphicLibrary,
    effects: &crate::world::graphic_effects::GraphicEffects,
    sounds: &crate::units::audio::Sounds,
    handle: usize,
    load: bool,
) -> i32 {
    if handle == 0 {
        return 0;
    }
    if let Some(graphic) = graphics.lookup(handle) {
        return graphic.load_media(load);
    }
    if let Some(result) = sounds.try_load(handle, load) {
        return result;
    }
    effects.load(graphics, handle, load, false);
    0
}

impl ButtonHandle {
    /// Missing button numbers in object records and commands are negative.
    pub fn from_index(index: i32) -> Self {
        usize::try_from(index).map_or(Self::NONE, |i| Self::from_raw(ee_data::db_tables::buttons().at(i)))
    }

    /// Retain the row across texture I/O without holding the table lock.
    pub fn load_media(self, load: bool) -> i32 {
        ee_data::db_tables::buttons().lookup(self.raw()).map_or(0, |button| button.load_media(load))
    }
}

impl GraphicObjectHandle {
    pub fn from_media_index(index: u32) -> Self {
        Self::from_ptr(ee_data::db_tables::media().at(index as usize).cast())
    }
}

/// Named fields of the upgrade. The declaration order follows the original media layout.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MediaSlot {
    Button,
    Model,
    Creation,
    Death,
    AcknowledgeFirst,
    AcknowledgeSecond,
    SelectionFirst,
    SelectionSecond,
}

impl MediaSlot {
    const ACKNOWLEDGE: [Self; 2] = [Self::AcknowledgeFirst, Self::AcknowledgeSecond];
    const SELECTION: [Self; 2] = [Self::SelectionFirst, Self::SelectionSecond];

    pub(crate) fn sound(selection: bool, index: usize) -> Option<Self> {
        let pair = if selection { Self::SELECTION } else { Self::ACKNOWLEDGE };
        pair.get(index).copied()
    }
}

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

/// One recursive section per lock domain. Allocate on first use, after
/// releasing the world borrow. Outstanding guards own their section.
pub(crate) struct UpgradeLocks {
    // Scheduling is owned by the host. A retry carries no clock or load result.
    retry: fn(),
    database: std::sync::OnceLock<std::sync::Arc<ee_base::ts::safe::OwnedSection>>,
    buttons: std::sync::OnceLock<std::sync::Arc<ee_base::ts::safe::OwnedSection>>,
}
impl std::fmt::Debug for UpgradeLocks {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UpgradeLocks")
            .field("database_initialized", &self.database.get().is_some())
            .field("buttons_initialized", &self.buttons.get().is_some())
            .finish()
    }
}
impl UpgradeLocks {
    pub(crate) fn new(retry: fn()) -> Self {
        Self { retry, database: Default::default(), buttons: Default::default() }
    }

    fn enter(&self, lock: Lock) -> ee_base::ts::safe::SectionGuard {
        match lock {
            Lock::Database => &self.database,
            Lock::Upgrade => &self.buttons,
        }
        .get_or_init(Default::default)
        .lock()
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoadKind {
    Media,
    Buttons,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LoadChange {
    Begin,
    Finish,
    Release,
}

impl LoadChange {
    fn update(self, kind: LoadKind, count: &mut i32, set_loading: impl FnOnce(bool)) -> bool {
        match self {
            Self::Begin => {
                let first = *count == 0;
                *count += 1;
                if first {
                    set_loading(true);
                }
                first
            }
            Self::Finish => {
                set_loading(false);
                false
            }
            // UnloadMedia ignores zero, but UnloadButtons always decrements.
            Self::Release if kind == LoadKind::Media && *count == 0 => false,
            Self::Release => {
                *count -= 1;
                *count == 0
            }
        }
    }
}

/// Media and buttons use different locks. Never write back the other
/// loader's count from a snapshot taken before acquiring the world.
struct ChangeRef {
    upgrade: crate::ids::StatsHandle,
    kind: LoadKind,
    change: LoadChange,
}
impl super::player::PlayerMutation for ChangeRef {
    type Output = bool;
    fn apply_in(self, world: &mut crate::World) -> bool {
        let Some(u) = world.upgrade_mut(self.upgrade.raw_u64()) else {
            // A missing upgrade read as zero counts, with stores ignored.
            return self.change == LoadChange::Begin;
        };
        let (count, loading) = match self.kind {
            LoadKind::Media => (&mut u.fields.mMediaCount, &u.is_loading_media),
            LoadKind::Buttons => (&mut u.fields.mButtonLoadCount, &u.is_loading_buttons),
        };
        self.change.update(self.kind, count, |value| loading.store(value, std::sync::atomic::Ordering::Release))
    }
}

/// The services the media bodies call.
pub trait MediaHost {
    /// Read selected slots together until a callback can change the next one.
    fn next_member(&mut self, members: &mut Members) -> Option<(MediaSlot, u64)>;
    /// Resolve the old slot and its loaded state together under the database lock.
    fn loaded_slot(&mut self, slot: MediaSlot) -> Option<u64>;
    /// Store the slot and report whether the new media should be loaded. An
    /// intervening unload callback can change the count or destroy the upgrade.
    fn set_slot(&mut self, slot: MediaSlot, value: u64) -> bool;
    /// Change one reference count and its loading flag together. A true
    /// result means this caller must load the first or unload the last reference.
    fn change_ref(&mut self, kind: LoadKind, change: LoadChange) -> bool;
    fn loading_media(&mut self) -> bool;
    fn loading_buttons(&mut self) -> bool;
    /// the object's load (the sound's result: nonzero failed) and unload
    fn load(&mut self, kind: Media, object: u64) -> i32;
    fn unload(&mut self, kind: Media, object: u64);
    /// `gAEManager.LoadTemplateMedia(t)` / `UnloadTemplateMedia(t)` of the four templates
    fn templates(&mut self, load: bool);
    /// the class's `LoadMedia(player)`, `UnloadMedia(player)`, `LoadButtons(player)`, `UnloadButtons(player)`
    fn class_media(&mut self, load: bool, buttons: bool);
    fn enter(&mut self, lock: Lock);
    fn leave(&mut self, lock: Lock);
    /// Pause between busy checks, with both loader locks released.
    fn wait_for_loader(&mut self);
}

/// `kMedia*` (ee/EEUnitClassIDs.h)
const ACKNOWLEDGE_1: i32 = 1;
const ACKNOWLEDGE_2: i32 = 2;
const CREATION: i32 = 4;
const DEATH: i32 = 8;
const SELECTION_1: i32 = 0x10;
const SELECTION_2: i32 = 0x20;
const MODEL: i32 = 0x40;

/// The original load and destruction order. A missing sound or model
/// consumes its slot, but the button is visited even when its handle is zero.
pub struct Members {
    next: usize,
    flags: i32,
    button: bool,
}
impl Members {
    const ORDER: [(i32, MediaSlot); 7] = [
        (ACKNOWLEDGE_1, MediaSlot::AcknowledgeFirst),
        (ACKNOWLEDGE_2, MediaSlot::AcknowledgeSecond),
        (SELECTION_1, MediaSlot::SelectionFirst),
        (SELECTION_2, MediaSlot::SelectionSecond),
        (DEATH, MediaSlot::Death),
        (CREATION, MediaSlot::Creation),
        (MODEL, MediaSlot::Model),
    ];
    fn pending(&self) -> bool {
        self.next < Self::ORDER.len() || self.button
    }
    pub fn advance(&mut self, read: impl Fn(MediaSlot) -> u64) -> Option<(MediaSlot, u64)> {
        while let Some(&(flag, slot)) = Self::ORDER.get(self.next) {
            self.next += 1;
            if self.flags & flag != 0 {
                let value = read(slot);
                if value != 0 {
                    return Some((slot, value));
                }
            }
        }
        if std::mem::take(&mut self.button) {
            return Some((MediaSlot::Button, read(MediaSlot::Button)));
        }
        None
    }
}

fn kind_of(slot: MediaSlot) -> Media {
    match slot {
        MediaSlot::Button => Media::Button,
        MediaSlot::Model => Media::Model,
        _ => Media::Sound,
    }
}

fn wait_for_media(h: &mut (impl MediaHost + ?Sized)) {
    while h.loading_media() {
        h.wait_for_loader();
    }
}
fn wait_for_buttons(h: &mut (impl MediaHost + ?Sized)) {
    while h.loading_buttons() {
        h.wait_for_loader();
    }
}

/// The setters (`SetButton`, `SetModel`, `SetCreationSound`, `SetDeathSound`, `SetAcknowledgeSound(s, i)`,
/// `SetSelectionSound(s, i)`: `slot` is the member): after the media load, under the database lock, while media is
/// loaded the old one unloaded and the new one loaded.
pub fn set<H: MediaHost + ?Sized>(h: &mut H, slot: MediaSlot, value: u64) {
    wait_for_media(h);
    h.enter(Lock::Database);
    let kind = kind_of(slot);
    if let Some(old) = h.loaded_slot(slot) {
        h.unload(kind, old);
    }
    if h.set_slot(slot, value) && value != 0 {
        h.load(kind, value);
    }
    h.leave(Lock::Database);
}

/// `LoadMedia(player, flags)`: the first request loads the chosen sounds and model (a sound that fails is dropped),
/// the button, the templates and the class's media; later requests are counted and wait for the first.
pub fn load_media<H: MediaHost + ?Sized>(h: &mut H, flags: i32) {
    h.enter(Lock::Database);
    if h.change_ref(LoadKind::Media, LoadChange::Begin) {
        h.leave(Lock::Database);
        let mut members = Members { next: 0, flags, button: true };
        while members.pending() {
            let Some((slot, value)) = h.next_member(&mut members) else { break };
            let kind = kind_of(slot);
            if h.load(kind, value) != 0 && kind == Media::Sound {
                h.set_slot(slot, 0);
            }
        }
        h.templates(true);
        h.class_media(true, false);
        h.enter(Lock::Database);
        h.change_ref(LoadKind::Media, LoadChange::Finish);
    } else {
        h.leave(Lock::Database);
        wait_for_media(h);
        h.enter(Lock::Database);
    }
    h.leave(Lock::Database);
}

/// The destructor skips the button. The last UnloadMedia always releases it.
fn unload_members<H: MediaHost + ?Sized>(h: &mut H, button: bool) {
    let mut members = Members { next: 0, flags: !0, button };
    while members.pending() {
        let Some((slot, value)) = h.next_member(&mut members) else { break };
        h.unload(kind_of(slot), value);
    }
}

/// `UnloadMedia(player)`: the last request unloads the sounds, the model, the button, the templates and the class's
/// media; the others are counted down.
pub fn unload_media<H: MediaHost + ?Sized>(h: &mut H) {
    wait_for_media(h);
    h.enter(Lock::Database);
    if h.change_ref(LoadKind::Media, LoadChange::Release) {
        unload_members(h, true);
        h.templates(false);
        h.class_media(false, false);
    }
    h.leave(Lock::Database);
}

/// An unloaded upgrade can leave the registry immediately. Loaded members
/// must remain reachable through the original handle during unload callbacks,
/// even if the player's slot changes during that work.
enum ReleaseUpgrade {
    PlayerSlot { player: u64, index: usize },
    Handle(crate::ids::StatsHandle),
    AfterUnload(crate::ids::StatsHandle),
}

enum ReleaseStep {
    Removed(Option<Box<crate::world::UnitClassUpgrade>>),
    Unload(crate::ids::StatsHandle),
}

impl ReleaseUpgrade {
    fn take(self, world: &mut crate::World) -> ReleaseStep {
        let handle = match self {
            Self::AfterUnload(handle) => return ReleaseStep::Removed(world.remove_upgrade(handle.raw_u64())),
            Self::Handle(handle) => handle,
            Self::PlayerSlot { player, index } => {
                let Some(handle) = world
                    .player_by_handle(player)
                    .and_then(|p| p.objects.upgrades.get(index))
                    .and_then(|&h| crate::ids::StatsHandle::from_u64(h))
                else {
                    return ReleaseStep::Removed(None);
                };
                handle
            }
        };
        if world.upgrade(handle.raw_u64()).is_some_and(|u| u.fields.mMediaCount > 0) {
            ReleaseStep::Unload(handle)
        } else {
            ReleaseStep::Removed(world.remove_upgrade(handle.raw_u64()))
        }
    }
}

/// `LoadButtons(player)`: the first request loads the class's buttons; later ones are counted and wait.
pub fn load_buttons<H: MediaHost + ?Sized>(h: &mut H) {
    h.enter(Lock::Upgrade);
    if h.change_ref(LoadKind::Buttons, LoadChange::Begin) {
        h.leave(Lock::Upgrade);
        h.class_media(true, true);
        h.enter(Lock::Upgrade);
        h.change_ref(LoadKind::Buttons, LoadChange::Finish);
    } else {
        h.leave(Lock::Upgrade);
        wait_for_buttons(h);
        h.enter(Lock::Upgrade);
    }
    h.leave(Lock::Upgrade);
}

/// `UnloadButtons(player)`: the last request unloads the class's buttons.
pub fn unload_buttons<H: MediaHost + ?Sized>(h: &mut H) {
    wait_for_buttons(h);
    h.enter(Lock::Upgrade);
    if h.change_ref(LoadKind::Buttons, LoadChange::Release) {
        h.class_media(false, true);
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
    pub(crate) fn next(&mut self, selection: bool) -> MediaSlot {
        let (turn, pair) = if selection {
            (&mut self.selection, MediaSlot::SELECTION)
        } else {
            (&mut self.acknowledge, MediaSlot::ACKNOWLEDGE)
        };
        let sound = pair[*turn];
        *turn ^= 1;
        sound
    }
    fn slot(&mut self, selection: bool, index: i32) -> Option<MediaSlot> {
        if index == -1 {
            Some(self.next(selection))
        } else {
            MediaSlot::sound(selection, index as usize)
        }
    }
}

impl crate::World {
    /// Resolve the sound while the upgrade is live, before invoking the audio host.
    pub fn upgrade_sound(&mut self, handle: u64, selection: bool, index: i32) -> u64 {
        let Some(links) = self.upgrade(handle).map(|u| u.links) else {
            return 0;
        };
        self.sound_turns.slot(selection, index).map_or(0, |slot| links.media_slot(slot))
    }
}

/// The source determines when a turn is consumed, including a silent or remote command.
pub enum GroupCue {
    Command { unit: u64, cue: super::selection::Sound },
    SavedSelection(u64),
    ScenarioOrder(u64),
}

impl GroupCue {
    /// Resolve the group, source and sound in one snapshot. The caller plays
    /// the resulting handle only once this world borrow has ended.
    fn resolve(self, world: &mut crate::World) -> Option<u64> {
        use super::selection::Sound;
        let (unit, selection) = match self {
            Self::Command { unit, cue } => {
                let selection = cue == Sound::Selection;
                if selection && !world.executing_local_selection {
                    return None;
                }
                // A command consumes its turn even for remote players or missing media.
                let slot = world.sound_turns.next(selection);
                let unit = world.units().get_by_handle(unit)?;
                let stats = crate::ids::StatsHandle::opt_u64(unit.unit.mStats);
                let sound = world.upgrade(stats)?.links.media_slot(slot);
                return Some(sound);
            }
            Self::SavedSelection(unit) => {
                if !world.executing_local_selection {
                    return None;
                }
                (unit, true)
            }
            Self::ScenarioOrder(group) => (*world.groups().get_raw(group)?.units.first()?, false),
        };
        // Missing upgrades in saved groups and scenario orders do not consume a turn.
        let stats = world.units().get_by_handle(unit)?.unit.mStats;
        Some(world.upgrade_sound(crate::ids::StatsHandle::opt_u64(stats), selection, -1))
    }
}

struct LocalCue {
    source: GroupCue,
    player: super::player_units::Roster,
}

type SelectedCue = (std::sync::Arc<crate::world::game_hooks::SharedWorld>, usize);

impl LocalCue {
    fn select(self, world: &mut crate::World, local: Option<u64>) -> Option<SelectedCue> {
        // Selection commands require a published local roster even to take
        // a turn. Other commands advance before checking who hears them.
        if local.is_none() && matches!(self.source, GroupCue::Command { cue: super::selection::Sound::Selection, .. }) {
            return None;
        }
        let sound = self.source.resolve(world)?;
        let local = local?;
        (sound != 0 && self.player.resolve(world) == local).then(|| (world.shared.clone(), sound as usize))
    }
}

impl super::player::PlayerMutation for LocalCue {
    type Output = Option<SelectedCue>;

    fn apply_in(self, world: &mut crate::World) -> Self::Output {
        let local =
            crate::world::WorldView::from_world(world).map(|view| view.current_player().map_or(0, |p| p.handle()));
        self.select(world, local)
    }
}

impl GroupCue {
    pub fn play(self, player: impl Into<super::player_units::Roster>) {
        use super::player::PlayerMutation;
        let request = LocalCue { source: self, player: player.into() };
        if let Some((shared, sound)) = request.apply() {
            shared.sounds.play(sound, super::audio::Playback::DefaultVolume);
        }
    }
}

// ---- the game's host (EEUnitClassUpgrade.cpp)

/// A full class load includes all six sounds and the model. On-demand
/// requests carry the player's chosen subset instead.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Request {
    Load(i32),
    Unload,
    LoadButtons,
    UnloadButtons,
}

pub const EE_UNITS_UPGRADE_MEDIA_LOAD: Request = Request::Load(0x7f);
pub const EE_UNITS_UPGRADE_MEDIA_UNLOAD: Request = Request::Unload;
pub const EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS: Request = Request::LoadButtons;
pub const EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS: Request = Request::UnloadButtons;

/// Open the player's upgrade and its lock owner from a single world.
/// After a callback, continue with the same upgrade even if the slot changed.
enum MediaSource {
    Handle(crate::ids::StatsHandle),
    Slot(usize),
    Unit(u64),
}

impl MediaSource {
    fn resolve(self, world: &crate::World, player: u64) -> Option<(u64, crate::ids::StatsHandle)> {
        let (owner, index) = match self {
            Self::Handle(handle) => return Some((player, handle)),
            Self::Slot(index) => (player, index),
            Self::Unit(handle) => {
                let (_, unit) = super::rec::UnitKey::Handle(handle).resolve(world)?;
                let owner = super::rec::player_handle_in(world, unit.rts.mPlayer);
                let index = unit
                    .unit
                    .mUnitClass
                    .and_then(|id| world.class(id))
                    .map_or(0, |class| class.fields.mUnitType as usize);
                (owner, index)
            }
        };
        let raw = *world.player_by_handle(owner)?.objects.upgrades.get(index)?;
        Some((owner, crate::ids::StatsHandle::from_u64(raw)?))
    }
}

#[cfg(not(test))]
pub mod game {
    use super::*;
    use std::sync::atomic::Ordering;

    impl Media {
        fn apply(self, assets: &SharedWorld, object: u64, load: bool) -> i32 {
            match self {
                Self::Model => assets.object_media(object as usize, load),
                Self::Sound => assets.sounds.load_media(object as usize, load),
                Self::Button => ButtonHandle::from_raw(object as usize).load_media(load),
            }
        }
    }

    use crate::ids::StatsHandle;
    use crate::units::player::{PlayerMutation, PlayerQuery};

    /// The parts of a live upgrade needed by the loader. Refresh after each callback or lock
    /// transition, since another loader may have replaced media or completed a pending load.
    struct MediaSnapshot {
        links: crate::world::stats_fields::EeUnitsUnitClassUpgradeLinks,
        loaded: bool,
        templates: [i32; 4],
        loading_media: bool,
        loading_buttons: bool,
    }

    struct SetSlot {
        upgrade: StatsHandle,
        slot: MediaSlot,
        value: u64,
    }
    impl PlayerMutation for SetSlot {
        type Output = bool;
        fn apply_in(self, world: &mut crate::World) -> bool {
            let Some(u) = world.upgrade_mut(self.upgrade.raw_u64()) else {
                return false;
            };
            u.links.set_media_slot(self.slot, self.value);
            u.fields.mMediaCount > 0
        }
    }

    pub(super) struct Game {
        assets: std::sync::Arc<SharedWorld>,
        upgrade: StatsHandle,
        player: u64,
        locks: std::sync::Arc<UpgradeLocks>,
        guard: Option<(Lock, ee_base::ts::safe::SectionGuard)>,
        opening: Option<MediaSnapshot>,
    }

    struct RefreshMedia(StatsHandle);

    impl PlayerQuery for RefreshMedia {
        type Output = Option<MediaSnapshot>;
        fn read(self, world: &crate::World, _player: u64) -> Self::Output {
            let u = world.upgrade(self.0.raw_u64())?;
            Some(MediaSnapshot {
                loading_media: u.is_loading_media.load(Ordering::Acquire),
                loading_buttons: u.is_loading_buttons.load(Ordering::Acquire),
                links: u.links,
                loaded: u.fields.mMediaCount > 0,
                templates: u.fields.mAreaEffectTemplates,
            })
        }
    }

    impl PlayerQuery for MediaSource {
        type Output = Option<Game>;
        fn read(self, world: &crate::World, player: u64) -> Self::Output {
            let (player, upgrade) = self.resolve(world, player)?;
            let opening = RefreshMedia(upgrade).read(world, player)?;
            Some(Game {
                assets: world.shared.clone(),
                upgrade,
                player,
                locks: world.upgrade_locks.clone(),
                guard: None,
                opening: Some(opening),
            })
        }
    }

    impl Game {
        // The first wait or destruction check can use the state observed when
        // resolving the handle. A lock acquisition always discards it.
        fn snapshot(&mut self) -> Option<MediaSnapshot> {
            self.opening.take().or_else(|| RefreshMedia(self.upgrade).query(self.player))
        }
    }

    impl MediaHost for Game {
        fn next_member(&mut self, members: &mut Members) -> Option<(MediaSlot, u64)> {
            let frame = self.snapshot();
            members.advance(|slot| frame.as_ref().map_or(0, |s| s.links.media_slot(slot)))
        }
        fn loaded_slot(&mut self, slot: MediaSlot) -> Option<u64> {
            self.snapshot().filter(|s| s.loaded).map(|s| s.links.media_slot(slot)).filter(|&v| v != 0)
        }
        fn set_slot(&mut self, slot: MediaSlot, value: u64) -> bool {
            self.opening = None;
            SetSlot { upgrade: self.upgrade, slot, value }.apply()
        }
        fn change_ref(&mut self, kind: LoadKind, change: LoadChange) -> bool {
            self.opening = None;
            ChangeRef { upgrade: self.upgrade, kind, change }.apply()
        }
        fn loading_media(&mut self) -> bool {
            self.snapshot().is_some_and(|s| s.loading_media)
        }
        fn loading_buttons(&mut self) -> bool {
            self.snapshot().is_some_and(|s| s.loading_buttons)
        }
        fn load(&mut self, kind: Media, object: u64) -> i32 {
            let result = kind.apply(&self.assets, object, true);
            if kind == Media::Sound {
                result
            } else {
                0
            }
        }
        fn unload(&mut self, kind: Media, object: u64) {
            kind.apply(&self.assets, object, false);
        }
        fn templates(&mut self, load: bool) {
            let Some(templates) = self.snapshot().map(|s| s.templates) else {
                return;
            };
            for t in templates {
                self.assets.areas.template_media(t as u32, load);
            }
        }
        fn class_media(&mut self, load: bool, buttons: bool) {
            let assets =
                crate::units::uc_media::ClassAssets::Upgrade { handle: self.upgrade, buttons }.query(self.player);
            if let Some(assets) = assets {
                assets.apply(&self.assets, self.player, load);
            }
        }
        fn enter(&mut self, lock: Lock) {
            self.opening = None;
            debug_assert!(self.guard.is_none());
            self.guard = Some((lock, self.locks.enter(lock)));
        }
        fn leave(&mut self, lock: Lock) {
            let (held, _guard) = self.guard.take().expect("upgrade lock held");
            debug_assert_eq!(held, lock);
        }
        fn wait_for_loader(&mut self) {
            debug_assert!(self.guard.is_none());
            (self.locks.retry)();
        }
    }

    impl crate::units::player_native::PlayerMutation for ReleaseUpgrade {
        type Output = ReleaseStep;
        fn apply_in(self, world: &mut crate::World) -> Self::Output {
            self.take(world)
        }
    }

    fn release_upgrade(request: ReleaseUpgrade) {
        match request.apply() {
            ReleaseStep::Removed(owner) => drop(owner),
            ReleaseStep::Unload(handle) => {
                if let Some(mut h) = MediaSource::Handle(handle).query(0) {
                    unload_members(&mut h, false);
                }
                // Drop the owner only after the registry borrow has ended.
                drop(ReleaseUpgrade::AfterUnload(handle).apply());
            }
        }
    }

    pub(crate) fn destroy_player_upgrade(player: u64, index: usize) {
        release_upgrade(ReleaseUpgrade::PlayerSlot { player, index });
    }

    pub fn destroy_upgrade(upgrade: u64) {
        if let Some(handle) = StatsHandle::from_u64(upgrade) {
            release_upgrade(ReleaseUpgrade::Handle(handle));
        }
    }

    pub(crate) fn set_slot(upgrade: StatsHandle, slot: MediaSlot, value: u64) {
        if let Some(mut h) = MediaSource::Handle(upgrade).query(0) {
            set(&mut h, slot, value);
        }
    }

    pub fn player_media(upgrade: u64, player: u64, request: Request) {
        if let Some(handle) = StatsHandle::from_u64(upgrade) {
            run(MediaSource::Handle(handle), player, request);
        }
    }

    pub fn player_slot(player: u64, index: usize, request: Request) {
        run(MediaSource::Slot(index), player, request);
    }

    pub(crate) fn unit_class_media(unit: u64, request: Request) {
        run(MediaSource::Unit(unit), 0, request);
    }

    fn run(source: MediaSource, player: u64, request: Request) {
        let Some(mut h) = source.query(player) else { return };
        match request {
            Request::Load(flags) => load_media(&mut h, flags),
            Request::Unload => unload_media(&mut h),
            Request::LoadButtons => load_buttons(&mut h),
            Request::UnloadButtons => unload_buttons(&mut h),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn releasing_a_loaded_slot_keeps_the_owner_through_callbacks_and_follows_the_original_handle() {
        let mut w = crate::World::new();
        let old = w.register_upgrade(crate::world::UnitClassUpgrade::new(None));
        w.upgrade_mut(old).unwrap().fields.mMediaCount = 2;
        let new = w.register_upgrade(crate::world::UnitClassUpgrade::new(None));
        let mut p = Box::new(crate::world::Player::new());
        p.objects.upgrades = vec![old];
        let player = w.register_unplaced_player(p);
        let slot = || ReleaseUpgrade::PlayerSlot { player, index: 0 };
        let ReleaseStep::Unload(handle) = slot().take(&mut w) else { panic!("expected an unload") };
        assert_eq!(w.upgrade(old).unwrap().fields.mMediaCount, 2);
        w.player_by_handle_mut(player).unwrap().objects.upgrades[0] = new;
        let ReleaseStep::Removed(Some(owner)) = ReleaseUpgrade::AfterUnload(handle).take(&mut w) else {
            panic!("expected original upgrade")
        };
        assert_eq!(owner.fields.mMediaCount, 2);
        assert!(!w.is_live_upgrade(old));
        assert!(w.is_live_upgrade(new));
        assert!(matches!(ReleaseUpgrade::Handle(handle).take(&mut w), ReleaseStep::Removed(None)));
        assert!(matches!(slot().take(&mut w), ReleaseStep::Removed(Some(_))));
        assert!(!w.is_live_upgrade(new));
    }

    #[test]
    fn upgrade_sections_are_recursive_and_survive_world_reset() {
        let mut world = crate::World::new();
        let locks = world.upgrade_locks.clone();
        let outer = locks.enter(Lock::Database);
        world.clear();
        assert!(std::sync::Arc::ptr_eq(&locks, &world.upgrade_locks));
        let inner = world.upgrade_locks.enter(Lock::Database);
        assert!(locks.buttons.get().is_none());
        let buttons = locks.enter(Lock::Upgrade);
        assert!(!std::sync::Arc::ptr_eq(locks.buttons.get().unwrap(), locks.database.get().unwrap()));
        drop(world);
        drop(locks);
        drop((buttons, inner, outer));
    }

    #[test]
    #[should_panic(expected = "host loader wait")]
    fn clearing_the_world_retains_its_loader_policy() {
        let mut world = crate::World::with_renderer(Default::default(), Default::default(), || {
            panic!("host loader wait");
        });
        world.clear();
        (world.upgrade_locks.retry)();
    }

    #[test]
    fn absent_database_records_are_null_handles() {
        assert_eq!(ButtonHandle::from_index(-1), ButtonHandle::NONE);
        assert_eq!(GraphicObjectHandle::from_media_index(u32::MAX), GraphicObjectHandle::NONE);
    }

    #[derive(Default)]
    struct Fake {
        slots: [u64; 8],
        counts: (i32, i32),
        loading_media: bool,
        loading_buttons: bool,
        sleeps: u32,
        log: Vec<String>,
        failing: u64,
        drop_last_on_unload: bool,
        held: Option<Lock>,
    }

    impl MediaHost for Fake {
        fn next_member(&mut self, members: &mut Members) -> Option<(MediaSlot, u64)> {
            members.advance(|slot| self.slots[slot as usize])
        }
        fn loaded_slot(&mut self, slot: MediaSlot) -> Option<u64> {
            assert_eq!(self.held, Some(Lock::Database));
            let value = self.slots[slot as usize];
            (self.counts.0 > 0 && value != 0).then_some(value)
        }
        fn set_slot(&mut self, slot: MediaSlot, value: u64) -> bool {
            self.slots[slot as usize] = value;
            self.counts.0 > 0
        }
        fn change_ref(&mut self, kind: LoadKind, change: LoadChange) -> bool {
            let (lock, count, loading) = match kind {
                LoadKind::Media => (Lock::Database, &mut self.counts.0, &mut self.loading_media),
                LoadKind::Buttons => (Lock::Upgrade, &mut self.counts.1, &mut self.loading_buttons),
            };
            assert_eq!(self.held, Some(lock));
            change.update(kind, count, |value| *loading = value)
        }
        fn loading_media(&mut self) -> bool {
            self.loading_media
        }
        fn loading_buttons(&mut self) -> bool {
            self.loading_buttons
        }
        fn load(&mut self, kind: Media, object: u64) -> i32 {
            self.log.push(format!("load {kind:?} {object}"));
            i32::from(object == self.failing)
        }
        fn unload(&mut self, kind: Media, object: u64) {
            self.log.push(format!("unload {kind:?} {object}"));
            if self.drop_last_on_unload {
                self.counts.0 = 0;
            }
        }
        fn templates(&mut self, load: bool) {
            self.log.push(format!("templates {load}"));
        }
        fn class_media(&mut self, load: bool, buttons: bool) {
            self.log.push(format!("class {load} {buttons}"));
        }
        fn enter(&mut self, lock: Lock) {
            assert!(self.held.replace(lock).is_none());
        }
        fn leave(&mut self, lock: Lock) {
            assert_eq!(self.held.take(), Some(lock));
        }
        fn wait_for_loader(&mut self) {
            assert_eq!(self.held, None);
            self.sleeps += 1;
            self.loading_buttons = false;
            self.loading_media = false;
        }
    }

    #[test]
    fn reference_changes_preserve_the_other_loaders_pending_work() {
        use crate::units::player::PlayerMutation;
        use std::sync::atomic::Ordering;
        use LoadChange::*;
        use LoadKind::*;
        let mut world = crate::World::new();
        let handle = world.register_upgrade(crate::world::UnitClassUpgrade::new(None));
        let upgrade = crate::ids::StatsHandle::from_u64(handle).unwrap();
        let update = |kind, change| ChangeRef { upgrade, kind, change };
        assert!(update(Media, Begin).apply_in(&mut world));
        assert!(update(Buttons, Begin).apply_in(&mut world));
        assert!(!update(Media, Begin).apply_in(&mut world));
        update(Buttons, Finish).apply_in(&mut world);
        let u = world.upgrade(handle).unwrap();
        assert!(u.is_loading_media.load(Ordering::Acquire));
        assert!(!u.is_loading_buttons.load(Ordering::Acquire));
        assert_eq!((u.fields.mMediaCount, u.fields.mButtonLoadCount), (2, 1));
        update(Media, Finish).apply_in(&mut world);
        assert!(!update(Media, Release).apply_in(&mut world));
        assert!(update(Buttons, Release).apply_in(&mut world));
        assert!(!update(Buttons, Release).apply_in(&mut world));
        assert!(update(Media, Release).apply_in(&mut world));
        assert!(!update(Media, Release).apply_in(&mut world));
        let u = world.upgrade(handle).unwrap();
        assert_eq!((u.fields.mMediaCount, u.fields.mButtonLoadCount), (0, -1));
    }

    #[test]
    fn a_slot_replacement_changes_new_loads_but_not_a_running_session() {
        use crate::world::{Player, Unit, UnitClassUpgrade};
        let mut w = crate::World::new();
        let old = w.register_upgrade(UnitClassUpgrade::new(None));
        let new = w.register_upgrade(UnitClassUpgrade::new(None));
        let mut player = Box::new(Player::new());
        player.objects.upgrades = vec![old];
        let owner = player.as_handle();
        let id = crate::ids::PlayerId::new(2).unwrap();
        w.set_player(id, player);
        let mut unit = Box::new(Unit::new(true));
        unit.rts.mPlayer = Some(id);
        let (_, handle) = w.units_mut().insert(unit, true);
        let (found, upgrade) = MediaSource::Unit(handle).resolve(&w, 0).unwrap();
        assert_eq!((found, upgrade.raw_u64()), (owner, old));
        w.player_by_handle_mut(owner).unwrap().objects.upgrades[0] = new;
        assert_eq!(MediaSource::Slot(0).resolve(&w, owner).unwrap().1.raw_u64(), new);
        assert_eq!(MediaSource::Handle(upgrade).resolve(&w, owner).unwrap().1.raw_u64(), old);
    }

    #[test]
    fn member_scan_skips_holes_and_reads_new_links_after_a_callback() {
        let mut members = Members { next: 0, flags: MODEL | DEATH, button: true };
        assert_eq!(members.advance(|_| 42), Some((MediaSlot::Death, 42)));
        assert_eq!(members.advance(|_| 17), Some((MediaSlot::Model, 17)));
        assert_eq!(members.advance(|_| 0), Some((MediaSlot::Button, 0)));
        assert!(!members.pending());
        let mut destruction = Members { next: 0, flags: !0, button: false };
        assert_eq!(destruction.advance(|_| 0), None);
    }

    #[test]
    fn media_and_button_loads_wait_independently() {
        let mut f = Fake { loading_buttons: true, ..Default::default() };
        wait_for_media(&mut f);
        assert_eq!(f.sleeps, 0);
        wait_for_buttons(&mut f);
        assert_eq!(f.sleeps, 1);
        f.loading_media = true;
        wait_for_buttons(&mut f);
        assert_eq!(f.sleeps, 1);
        wait_for_media(&mut f);
        assert_eq!(f.sleeps, 2);
    }

    #[test]
    fn joining_an_in_progress_load_waits_outside_the_lock_and_does_not_load_again() {
        let mut f = Fake { counts: (1, 1), loading_media: true, ..Default::default() };
        load_media(&mut f, !0);
        assert_eq!((f.counts, f.sleeps, f.held), ((2, 1), 1, None));
        f.loading_buttons = true;
        load_buttons(&mut f);
        assert_eq!((f.counts, f.sleeps, f.held), ((2, 2), 2, None));
        assert!(f.log.is_empty());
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
        set(&mut f, MediaSlot::Death, 9);
        assert!(f.log.is_empty());
        f.counts.0 = 1;
        set(&mut f, MediaSlot::Button, 10);
        assert_eq!(f.log, vec!["unload Button 1", "load Button 10"]);
    }

    #[test]
    fn replacement_rechecks_the_load_count_after_unloading_the_old_media() {
        let mut f = Fake { counts: (1, 0), drop_last_on_unload: true, ..Default::default() };
        f.slots[MediaSlot::Model as usize] = 44;
        set(&mut f, MediaSlot::Model, 45);
        assert_eq!(f.slots[MediaSlot::Model as usize], 45);
        assert_eq!(f.log, ["unload Model 44"]);
        assert_eq!(f.held, None);
    }

    #[test]
    fn group_cues_preserve_remote_and_missing_upgrade_turns() {
        use crate::world::{Group, Unit, UnitClassUpgrade};
        let mut world = crate::World::new();
        let (id, unit) = world.units_mut().insert(Box::new(Unit::new(true)), true);
        let group = world.groups_mut().alloc(Group { units: vec![unit], ..Default::default() });
        assert_eq!(GroupCue::ScenarioOrder(group.to_raw()).resolve(&mut world), Some(0));
        let upgrade = world.register_upgrade(UnitClassUpgrade::new(None));
        let links = &mut world.upgrade_mut(upgrade).unwrap().links;
        links.set_media_slot(MediaSlot::AcknowledgeFirst, 101);
        links.set_media_slot(MediaSlot::AcknowledgeSecond, 102);
        links.set_media_slot(MediaSlot::SelectionFirst, 103);
        world.units_mut().get_mut(id).unwrap().unit.mStats = crate::ids::StatsHandle::from_u64(upgrade);
        assert_eq!(GroupCue::ScenarioOrder(group.to_raw()).resolve(&mut world), Some(101));
        let remote = LocalCue {
            source: GroupCue::Command { unit, cue: crate::units::selection::Sound::Acknowledgement },
            player: 77_u64.into(),
        };
        assert!(remote.select(&mut world, Some(11)).is_none());
        assert_eq!(GroupCue::ScenarioOrder(group.to_raw()).resolve(&mut world), Some(101));
        world.executing_local_selection = false;
        assert_eq!(GroupCue::SavedSelection(unit).resolve(&mut world), None);
        world.executing_local_selection = true;
        assert_eq!(GroupCue::SavedSelection(unit).resolve(&mut world), Some(103));
        let order = || LocalCue { source: GroupCue::ScenarioOrder(group.to_raw()), player: 11u64.into() };
        assert!(order().select(&mut world, Some(77)).is_none());
        let (owner, sound) = order().select(&mut world, Some(11)).unwrap();
        assert!(std::sync::Arc::ptr_eq(&owner, &world.shared));
        assert_eq!(sound, 101);
        let selection = || LocalCue {
            source: GroupCue::Command { unit, cue: crate::units::selection::Sound::Selection },
            player: 11u64.into(),
        };
        // No published world means no selection turn. The second slot
        // is silent, but still advances the next local command to the first.
        assert!(selection().select(&mut world, None).is_none());
        assert!(selection().select(&mut world, Some(11)).is_none());
        assert_eq!(selection().select(&mut world, Some(11)).unwrap().1, 103);
        world.groups_mut().remove(group);
        assert_eq!(GroupCue::ScenarioOrder(group.to_raw()).resolve(&mut world), None);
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
        assert_eq!(turns.slot(false, 1), Some(MediaSlot::AcknowledgeSecond));
        assert_eq!(turns.slot(false, -1), Some(MediaSlot::AcknowledgeFirst));
        assert_eq!(turns.slot(true, -1), Some(MediaSlot::SelectionFirst));
        assert_eq!(turns.slot(true, -1), Some(MediaSlot::SelectionSecond));
        assert_eq!(turns.slot(false, -1), Some(MediaSlot::AcknowledgeSecond));
        assert_eq!(turns.slot(true, 2), None);
    }
}
