//! Load class assets in dependency order. Snapshot object identifiers before
//! I/O and resolve technology nodes and related classes only as needed.

use crate::world::unit_class_fields::{
    ButtonHandle, EeUnitsUnitClassLinks, GraphicObjectHandle, SoundObjectHandle, EE_UNIT_CLASS_EFFECTS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Asset {
    Sound(SoundObjectHandle),
    Model(GraphicObjectHandle),
    Button(ButtonHandle),
}

fn assets(links: &EeUnitsUnitClassLinks, load: bool, mut visit: impl FnMut(Asset, bool)) {
    for sound in links
        .mAcknowledgeSounds
        .into_iter()
        .chain(links.mSelectionSounds)
        .chain([links.mDeathSound, links.mCreationSound])
    {
        if !sound.is_null() {
            visit(Asset::Sound(sound), load);
        }
    }
    if !links.mModel.is_null() {
        visit(Asset::Model(links.mModel), load);
    }
    if !links.mButton.is_null() {
        visit(Asset::Button(links.mButton), load);
    }
}

/// Read the owner and the links as a single snapshot before starting any
/// I/O. Unloading resolves the current class in the saved table slot.
pub(super) enum ClassSource {
    Handle(u64),
    Slot(usize),
}

impl super::player::PlayerQuery for ClassSource {
    type Output = Option<(std::sync::Arc<crate::world::game_hooks::SharedWorld>, EeUnitsUnitClassLinks)>;
    fn read(self, world: &crate::World, _: u64) -> Self::Output {
        let classes = world.unit_classes();
        let class = match self {
            Self::Handle(class) => classes.by_handle(class)?,
            Self::Slot(index) => classes.get(crate::ids::ClassId::new(u16::try_from(index).ok()?))?,
        };
        Some((world.shared.clone(), class.links))
    }
}

#[cfg(not(test))]
pub(super) fn class_media(source: ClassSource, load: bool) {
    use super::player::PlayerQuery;
    let Some((shared, links)) = source.query(0) else { return };
    assets(&links, load, |asset, load| {
        match asset {
            Asset::Sound(sound) => shared.sounds.load_media(sound.raw(), load),
            Asset::Model(model) => shared.object_media(model.raw(), load),
            Asset::Button(button) => button.load_media(load),
        };
    })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ResearchAsset {
    Button(ButtonHandle),
    Calamity(u32),
}

fn research_assets(
    research: &[i32],
    commands: [u32; 9],
    mut lookup: impl FnMut(i32) -> Option<(ButtonHandle, Option<u32>)>,
    mut human: impl FnMut() -> bool,
    mut apply: impl FnMut(ResearchAsset),
    mut command: impl FnMut(i32),
) {
    for &technology in research {
        let Some((button, calamity)) = lookup(technology) else { continue };
        if human() {
            apply(ResearchAsset::Button(button));
        }
        if let Some(id) = calamity {
            apply(ResearchAsset::Calamity(id));
        }
    }
    for id in commands {
        if (2..0x32).contains(&id) && human() {
            command(id as i32);
        }
    }
}

/// Copy only dependency identities. Resolve each related class at the time
/// it is used, since processing an earlier dependency can replace a later one.
pub(super) struct BaseMedia {
    unit_type: i64,
    related: [Option<crate::ids::ClassId>; 6],
    effects: Vec<usize>,
}

impl BaseMedia {
    fn of(class: &crate::world::UnitClass) -> Self {
        Self {
            unit_type: i64::from(class.fields.mUnitType),
            related: std::array::from_fn(|i| class.links.related_class(i)),
            effects: (0..EE_UNIT_CLASS_EFFECTS)
                .map(|i| class.links.effect_member(i).raw())
                .filter(|&effect| effect != 0)
                .collect(),
        }
    }
}

pub(super) enum ClassAssets {
    Upgrade { handle: crate::ids::StatsHandle, buttons: bool },
    AfterPriest { class: u64 },
}

impl super::player::PlayerQuery for ClassAssets {
    type Output = Option<ClassMedia>;
    fn read(self, world: &crate::World, player: u64) -> Self::Output {
        match self {
            Self::Upgrade { handle, buttons } => {
                ClassMedia::resolve(world, world.upgrade(handle.raw_u64())?, player, buttons)
            }
            Self::AfterPriest { class } => {
                Some(ClassMedia::Base(BaseMedia::of(world.unit_classes().by_handle(class)?)))
            }
        }
    }
}

/// Priest graphics can replace their class dependencies, and earlier buttons
/// can modify later nodes. Both lookups must wait for the intervening callback.
pub(super) enum ClassMedia {
    Priest { class: u64 },
    Base(BaseMedia),
    Buttons { tree: Option<crate::ids::TechTreeId>, research: Vec<i32>, commands: [u32; 9] },
}

impl ClassMedia {
    pub(super) fn resolve(
        world: &crate::World,
        upgrade: &crate::world::UnitClassUpgrade,
        player: u64,
        buttons: bool,
    ) -> Option<Self> {
        let class = world.class(upgrade.class_id()?)?;
        if !buttons {
            let kinds = super::kinds::class_kinds_of(class.fields.mCategory);
            return Some(if super::uck_dispatch::priest_media(kinds) {
                Self::Priest { class: class.as_handle() }
            } else {
                Self::Base(BaseMedia::of(class))
            });
        }
        let tree = world.player_id_of_addr(player as usize).and_then(|id| world.player(id)?.objects.mTechnologies);
        let research = if tree.is_some() { class.research_technologies().to_vec() } else { Vec::new() };
        Some(Self::Buttons { tree, research, commands: class.fields.mCommands })
    }

    #[cfg(not(test))]
    pub(super) fn apply(self, shared: &crate::world::game_hooks::SharedWorld, player: u64, load: bool) {
        use crate::units::player_kind::{kind_of, EeUnitsPlayerKindTag};
        let (tree, research, commands) = match self {
            Self::Priest { class } => {
                use super::player::PlayerQuery;
                let fx = shared
                    .graphic_effects
                    .get(crate::game_ids::EEGraphicEffectID::kGraphicEffectPriestConversionIndiator as u32);
                shared.graphic_effects.load(&shared.graphics, fx, load, false);
                if let Some(Self::Base(base)) = (ClassAssets::AfterPriest { class }).query(player) {
                    base_media(shared, base, player, load);
                }
                return;
            }
            Self::Base(base) => return base_media(shared, base, player, load),
            Self::Buttons { tree, research, commands } => (tree, research, commands),
        };
        #[cfg(not(test))]
        struct ResearchButton {
            tree: Option<crate::ids::TechTreeId>,
            technology: i32,
        }
        #[cfg(not(test))]
        impl super::player::PlayerQuery for ResearchButton {
            type Output = Option<(ButtonHandle, Option<u32>)>;
            fn read(self, world: &crate::World, _: u64) -> Self::Output {
                let store = world.tech();
                let node = store.tree_get(self.tree?, self.technology)?;
                let button = store.fields(node).mButton;
                let calamity = store.node_data(node).filter(|d| d.fields.mKind == 5).map(|d| d.fields.mCalamity);
                Some((button, calamity))
            }
        }
        research_assets(
            &research,
            commands,
            |technology| {
                use super::player::PlayerQuery;
                ResearchButton { tree, technology }.query(player)
            },
            || kind_of(player) == EeUnitsPlayerKindTag::Human,
            |asset| match asset {
                ResearchAsset::Button(button) => {
                    button.load_media(load);
                }
                ResearchAsset::Calamity(id) => {
                    calamity_media(shared, player, id, load);
                }
            },
            |command| {
                ButtonHandle::from_index(command).load_media(load);
            },
        )
    }
}

#[cfg(not(test))]
fn calamity_media(shared: &crate::world::game_hooks::SharedWorld, player: u64, id: u32, load: bool) {
    use crate::tech::calamity_class::{ClassAsset, ClassKey};
    use crate::units::host_fwd::player_class_media;
    use crate::units::upgrade_media::{
        EE_UNITS_UPGRADE_MEDIA_LOAD, EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS, EE_UNITS_UPGRADE_MEDIA_UNLOAD,
        EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS,
    };

    if let Some(class) = shared.environment.calamities.class(ClassKey::Index(id)) {
        for asset in class.assets() {
            match asset {
                ClassAsset::Effect(effect) => {
                    shared.graphic_effects.load(&shared.graphics, effect as usize, load, false);
                }
                ClassAsset::Sound(sound) => {
                    shared.object_media(sound as usize, load);
                }
                ClassAsset::Unit(index) => player_class_media(
                    player,
                    index,
                    if load { EE_UNITS_UPGRADE_MEDIA_LOAD } else { EE_UNITS_UPGRADE_MEDIA_UNLOAD },
                ),
                ClassAsset::Buttons(index) => player_class_media(
                    player,
                    index,
                    if load { EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS } else { EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS },
                ),
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Dependency {
    Unit(i32),
    Graphic(u32),
    Effect(usize),
}

fn dependencies(
    unit_type: i64,
    load: bool,
    mut related: impl FnMut(usize) -> Option<i32>,
    effects: impl IntoIterator<Item = usize>,
    mut apply: impl FnMut(Dependency, bool),
) {
    match unit_type {
        0x42 => {
            // Airport runway and rally flags.
            apply(Dependency::Unit(0xf0), load);
            for id in [0xd4, 0xd5, 0xd6, 0xf5] {
                apply(Dependency::Graphic(id), load);
            }
        }
        0x34 | 0x2ba => apply(Dependency::Unit(0x2a), load), // Granaries load farm media.
        _ => {}
    }
    // Projectile, scaffolding, death, death spawn and remains. Packed
    // classes have their own media lifetime.
    for index in [0, 1, 2, 3, 5] {
        if let Some(kind) = related(index) {
            apply(Dependency::Unit(kind), load);
        }
    }
    for handle in effects {
        if handle != 0 {
            apply(Dependency::Effect(handle), load);
        }
    }
}

#[cfg(not(test))]
fn base_media(shared: &crate::world::game_hooks::SharedWorld, base: BaseMedia, player: u64, load: bool) {
    use crate::units::uc_create::ClassProfile;
    use crate::units::upgrade_media::{EE_UNITS_UPGRADE_MEDIA_LOAD, EE_UNITS_UPGRADE_MEDIA_UNLOAD};
    let graphic = |id| {
        let fx = shared.graphic_effects.get(id);
        shared.graphic_effects.load(&shared.graphics, fx, load, false);
    };
    dependencies(
        base.unit_type,
        load,
        |index| {
            let slot = super::rec::ClassRef::Slot(base.related[index]?);
            ClassProfile::read(slot).map(|k| k.unit_type as i32)
        },
        base.effects,
        |dep, load| match dep {
            Dependency::Unit(kind) => crate::units::host_fwd::player_class_media(
                player,
                kind,
                if load { EE_UNITS_UPGRADE_MEDIA_LOAD } else { EE_UNITS_UPGRADE_MEDIA_UNLOAD },
            ),
            Dependency::Graphic(id) => graphic(id),
            Dependency::Effect(effect) => shared.graphic_effects.load(&shared.graphics, effect, load, false),
        },
    );
}

#[cfg(test)]
#[path = "uc_media_tests.rs"]
mod tests;
