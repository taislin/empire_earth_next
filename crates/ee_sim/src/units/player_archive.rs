//! Access player-owned records without holding a borrow across a load or callback.
use super::*;
use crate::units::player::PlayerQuery;
#[cfg(not(test))]
use crate::units::player_native::PlayerMutation;

struct StandInUpgrade;
impl PlayerMutation for StandInUpgrade {
    type Output = u64;
    fn apply_in(self, w: &mut crate::World) -> u64 {
        let class = first_class(|index| {
            let slot = upgrades::SlotAt(index).read(w, 0);
            (index < slot.count).then_some(slot.handle)
        });
        let Some(id) = class.and_then(|h| w.unit_classes().id_of_handle(h)) else { return 0 };
        crate::units::uc_rest::create_upgrade(w, id)
    }
}
use crate::tech::tree_objects as tree;
use crate::units::{
    patrol_group, player_lists::*, player_save_members as members, player_upgrades as upgrades, upgrade_media,
};

/// Select the slot and apply its record together. A hole in the save
/// consumes one stand-in record to keep the following fields aligned.
struct UpgradeRecord {
    player: u64,
    index: usize,
    file: SaveFile,
    stand_in: Option<u64>,
}

impl PlayerMutation for UpgradeRecord {
    type Output = i32;
    fn apply_in(self, world: &mut crate::World) -> i32 {
        use crate::units::improvement;
        let slot = if self.stand_in.is_some() {
            upgrades::SlotAt(self.index).read(world, self.player).upgrade
        } else {
            world.player_by_handle(self.player).and_then(|p| p.objects.upgrades.get(self.index)).copied().unwrap_or(0)
        };
        let mut transfer = |id| {
            let Some((upgrade, table)) = world.upgrade_and_class_table_mut(id) else { return OK };
            let classes = upgrade.linked_classes(table);
            let mut record = improvement::Record { upgrade, file: SaveCtx(self.file.file), classes };
            if self.stand_in.is_some() {
                improvement::upgrade_load(&mut record, self.file.major, self.file.minor)
            } else {
                improvement::upgrade_save(&mut record)
            }
        };
        match self.stand_in {
            Some(dummy) => read_upgrade(slot, dummy, transfer),
            None => transfer(slot),
        }
    }
}

impl PlayerFile<'_> {
    fn list_count(&self, list: PlayerList) -> u32 {
        self.owner.inspect(|w| {
            let lists =
                w.player_by_handle(self.player).and_then(|p| p.lists.as_deref()).expect("live player for mLists");
            lists[list].len() as u32
        })
    }
    fn listed_unit_id(&self, list: PlayerList, index: u32) -> u32 {
        self.owner.inspect(|w| {
            let lists =
                w.player_by_handle(self.player).and_then(|p| p.lists.as_deref()).expect("live player for mLists");
            lists[list].get(index as usize).and_then(|&h| w.units().get_by_handle(h)).map_or(0, |u| u.rts.mUnitID)
        })
    }
    fn queue(&mut self) -> &mut EeUnitsQueued {
        self.queued.as_deref_mut().expect("player save queue")
    }
    fn herd(&self, index: u32, save: bool) -> i32 {
        use crate::cp::herd_game;
        let index = index as usize;
        let capture = |w: &crate::World| {
            let lists =
                w.player_by_handle(self.player).and_then(|p| p.lists.as_deref()).expect("live player for mLists");
            let handle = lists[PlayerList::Herds].get(index).copied().unwrap_or(0);
            crate::astar::objects::HerdSnapshot::archive(w, handle)
        };
        let snapshot = if save {
            self.owner.inspect(capture)
        } else {
            let herd = herd_game::new_default(self.owner);
            self.owner.update(|w| {
                let lists = w
                    .player_by_handle_mut(self.player)
                    .and_then(|p| p.lists.as_deref_mut())
                    .expect("live player for mLists");
                if let Some(slot) = lists[PlayerList::Herds].get_mut(index) {
                    *slot = herd;
                }
                capture(w)
            })
        };
        herd_game::transfer(self.owner, snapshot, self.file.major, self.file.minor, SaveCtx(self.file.file), save)
    }
    fn load_off_map(&self, index: u32) -> i32 {
        self.owner.update(|w| {
            let lists = w
                .player_by_handle_mut(self.player)
                .and_then(|p| p.lists.as_deref_mut())
                .expect("live player for mLists");
            lists.off_map_file(
                OffMapFile::Load(index),
                SaveCtx(self.file.file).as_ptr(),
                &mut EeUnitsPlayerSaveIo::default(),
            )
        })
    }
    fn save_off_map(&self, index: u32) -> i32 {
        let record = self
            .owner
            .inspect(|w| w.player_by_handle(self.player)?.lists.as_ref()?.off_map.get(index as usize).copied());
        record.map_or(OK, |r| off_map_save_one(&r, SaveCtx(self.file.file).as_ptr()))
    }
    fn unit_file(&self, unit: u64, reading: bool) -> i32 {
        let kind = self.owner.inspect(|w| w.units().get_by_handle(unit).expect("unit file").rts.mObjectKind.mValue);
        crate::units::unit_file::transfer_unit(self.owner, reading, unit, kind, self.file)
    }
}
impl PlayerArchive for PlayerFile<'_> {
    fn load_saved_groups(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Statistics, false)
    }
    fn save_saved_groups(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Statistics, true)
    }
    fn load_rts(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Rts, false)
    }
    fn save_rts(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Rts, true)
    }
    fn load_air(&mut self, index: u32) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Air(index), false)
    }
    fn save_air(&mut self, index: u32) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Air(index), true)
    }
    fn load_active(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Active, false)
    }
    fn save_active(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Active, true)
    }
    fn load_civ(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Civilization, false)
    }
    fn save_civ(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Civilization, true)
    }
    fn load_group(&mut self, index: u32) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Group(index), false)
    }
    fn save_group(&mut self, index: u32) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Group(index), true)
    }
    fn load_civfile(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::CivilizationFile, false)
    }
    fn save_civfile(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::CivilizationFile, true)
    }
    fn load_events(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Events, false)
    }
    fn save_events(&mut self) -> i32 {
        members::transfer(self.owner, self.player, self.file, members::Section::Events, true)
    }
    fn load_herd(&mut self, index: u32) -> i32 {
        self.herd(index, false)
    }
    fn save_herd(&mut self, index: u32) -> i32 {
        self.herd(index, true)
    }
    fn load_offmap(&mut self, index: u32) -> i32 {
        self.load_off_map(index)
    }
    fn save_offmap(&mut self, index: u32) -> i32 {
        self.save_off_map(index)
    }
    fn begin_upgrades(&mut self, line: u32) {
        self.dummy = self.owner.update(|w| StandInUpgrade.apply_in(w));
        if self.dummy == 0 {
            verify(line);
        }
    }
    fn end_upgrades(&mut self) {
        if self.dummy != 0 {
            upgrade_media::game::destroy_upgrade(self.dummy);
        }
        self.dummy = 0;
    }
    fn load_upgrade(&mut self, index: u32) -> i32 {
        self.owner.update(|w| {
            UpgradeRecord { player: self.player, index: index as usize, file: self.file, stand_in: Some(self.dummy) }
                .apply_in(w)
        })
    }
    fn upgrade_slots(&mut self) -> usize {
        self.owner.inspect(|w| w.player_by_handle(self.player).map_or(0, |pl| pl.objects.upgrades.len()))
    }
    fn has_upgrade(&mut self, index: u32) -> bool {
        self.owner.inspect(|w| {
            w.player_by_handle(self.player)
                .and_then(|pl| pl.objects.upgrades.get(index as usize))
                .is_some_and(|&slot| slot != 0)
        })
    }
    fn save_upgrade(&mut self, index: u32) -> i32 {
        self.owner.update(|w| {
            UpgradeRecord { player: self.player, index: index as usize, file: self.file, stand_in: None }.apply_in(w)
        })
    }
    type Technology = crate::ids::TechTreeId;
    fn tech_header(&mut self) -> (u32, Option<Self::Technology>) {
        self.owner.inspect(|w| SavedTree.read(w, self.player))
    }
    fn reset_tech(&mut self, goal_counter: Option<u32>) {
        let old = self.owner.update(|w| ArchiveTree::BeforeDelete { player: self.player, goal_counter }.resolve(w));
        if let Some(id) = old {
            tree::delete_tree_in(self.owner, id);
        }
        self.owner.update(|w| {
            if let Some(pl) = w.player_by_handle_mut(self.player) {
                pl.objects.mTechnologies = None
            }
        });
    }
    type TreeGame = std::sync::Arc<dyn crate::tech::nodes::TechGame>;
    fn load_tech(&mut self, game: Self::TreeGame) -> i32 {
        let id = self.owner.update(|w| crate::units::player_body::game::CreateTechTree(self.player, game).apply_in(w));
        tree::copy_database_in(self.owner, id);
        let loaded = self.owner.update(|w| ArchiveTree::AfterCopy { player: self.player }.resolve(w));
        crate::tech::nodes::load_player_tree_in(
            self.owner,
            loaded.expect("loaded player tree"),
            SaveCtx(self.file.file),
            (self.file.major, self.file.minor),
        )
    }
    fn save_tech(&mut self, id: Self::Technology) -> i32 {
        crate::tech::nodes::save_player_tree_in(self.owner, id, SaveCtx(self.file.file))
    }
    fn store_player_table(&mut self, rec: &mut Rec<'_>, enemies: [u32; 17], send_chat: [bool; 17]) {
        debug_assert!(matches!(*rec, Rec::Player(_,p) if p == self.player));
        self.owner.update(|w| {
            crate::units::player_native::PlayerEdit::LoadStances { player: self.player, enemies, send_chat }.apply_in(w)
        });
    }
    fn clear_patrols(&mut self) {
        player_op(self.player, PlayerList::Patrols, ListOp::Clear(false));
    }
    fn load_patrol(&mut self) -> i32 {
        let (g, result) = patrol_group::game_load(self.file.major, self.file.minor, self.file.file as u64);
        finish_patrol(
            result,
            || {
                player_op(self.player, PlayerList::Patrols, ListOp::Add(g));
            },
            || patrol_group::game_dereference(g),
        )
    }
    fn patrols(&mut self) -> Vec<PatrolSave> {
        self.owner.inspect(|w| SavedPatrols.read(w, self.player))
    }
    fn save_patrol(&mut self, patrol: PatrolSave) -> i32 {
        patrol_group::game_save(patrol, self.file.major, self.file.minor, self.file.file as u64)
    }
    fn construction_count(&mut self) -> u32 {
        self.list_count(PlayerList::Sites)
    }
    fn wonder_count(&mut self) -> u32 {
        self.list_count(PlayerList::Wonders)
    }
    fn herd_count(&mut self) -> u32 {
        self.list_count(PlayerList::Herds)
    }
    fn construction_id(&mut self, index: u32) -> u32 {
        self.listed_unit_id(PlayerList::Sites, index)
    }
    fn push_construction(&mut self, value: i32) {
        self.owner.update(|w| {
            let lists = w
                .player_by_handle_mut(self.player)
                .and_then(|p| p.lists.as_deref_mut())
                .expect("live player for mLists");
            lists[PlayerList::SiteIds].push(value as u64);
        });
    }
    fn wonder_id(&mut self, index: u32) -> u32 {
        self.listed_unit_id(PlayerList::Wonders, index)
    }
    fn push_wonder(&mut self, value: i32) {
        self.owner.update(|w| {
            let lists = w
                .player_by_handle_mut(self.player)
                .and_then(|p| p.lists.as_deref_mut())
                .expect("live player for mLists");
            lists[PlayerList::WonderIds].push(value as u64);
        });
    }
    fn clear_wonders(&mut self) {
        player_op(self.player, PlayerList::Wonders, ListOp::Clear(true));
        player_op(self.player, PlayerList::Wonders, ListOp::Clear(false));
    }
    fn resize_herds(&mut self, value: u32) {
        self.owner.update(|w| {
            let lists = w
                .player_by_handle_mut(self.player)
                .and_then(|p| p.lists.as_deref_mut())
                .expect("live player for mLists");
            lists[PlayerList::Herds].resize(value as usize, 0);
        });
    }
    fn resize_off_map(&mut self, value: u32) {
        self.owner.update(|w| {
            let l = w
                .player_by_handle_mut(self.player)
                .and_then(|p| p.lists.as_deref_mut())
                .expect("live player for mLists");
            l.off_map.clear();
            l.off_map.resize_with(value as usize, Default::default);
        });
    }
    fn offmap_count(&mut self) -> u32 {
        self.owner.inspect(|w| {
            w.player_by_handle(self.player).and_then(|p| p.lists.as_ref()).map_or(0, |l| l.off_map.len() as u32)
        })
    }
    fn load_queue(&mut self, id: u32) -> i32 {
        let file = SaveCtx(self.file.file);
        let mut first = self.queue().entry(id).0;
        let status = self.read_float(&mut first);
        let entry = self.queue().entry(id);
        entry.0 = first;
        if status != OK {
            return status;
        }
        load_list(&mut entry.1, &mut SaveCtx(file.0))
    }
    fn queue_len(&mut self) -> u32 {
        self.queue().map.len() as u32
    }
    fn queue_entry(&mut self, index: u32) -> (u32, f32) {
        let (&id, entry) = self.queue().map.iter().nth(index as usize).expect("queued item");
        (id, entry.0)
    }
    fn save_queue_list(&mut self, index: u32) -> i32 {
        let file = SaveCtx(self.file.file);
        let (_, entry) = self.queue().map.iter().nth(index as usize).expect("queued item");
        save_list(&entry.1, &mut SaveCtx(file.0))
    }
}

impl UnitArchive for PlayerFile<'_> {
    fn read_unit(&mut self, ty: u32, complex: bool) -> i32 {
        use crate::units::{u12a_small, unit_calls};
        let slot = self.owner.inspect(|w| upgrades::SlotAt(ty as usize).read(w, 0));
        if class_fits(slot.details, complex) {
            let off = (-10000i32 as u32) as f32 + 0.5;
            let unit = crate::units::uc_create::create_at_point(
                &mut crate::units::uc_body::game::Game::default(),
                slot.handle,
                self.player,
                [off, off, 0.0],
                -10000,
                -10000,
                0,
                std::f32::consts::PI,
            );
            let result = self.unit_file(unit, true);
            if self.owner.inspect(|w| w.units().get_by_handle(unit).is_some_and(|u| u.rts.mIsQueuedForDelete)) {
                self.owner.update(|w| crate::units::player_units::queue_kill_in(w, self.player, unit, true));
            }
            return result;
        }
        // Missing class or incompatible record. Consume the original bytes, remember
        // its id and release the temporary object even if the read failed.
        let unit = if complex { u12a_small::game::create_unit() } else { crate::units::eu_more::game::new_unit() };
        let result = self.unit_file(unit, true);
        self.owner.update(|w| {
            let id = w.units().get_by_handle(unit).map_or(0, |u| u.rts.mUnitID);
            let lists = w
                .player_by_handle_mut(self.player)
                .and_then(|p| p.lists.as_deref_mut())
                .expect("live player for mLists");
            lists[PlayerList::LoadedIds].push(u64::from(id));
        });
        unit_calls::game::repair_pointers(unit, self.file.major, self.file.minor);
        unit_calls::game::clear(unit);
        unit_calls::shims::dereference(unit as usize);
        result
    }
    fn unit_kind(&self) -> (u32, bool, bool) {
        self.owner.inspect(|w| {
            let u = w.units().get_by_handle(self.unit).expect("saved unit");
            let ty = u.unit.mUnitClass.and_then(|id| w.class(id)).expect("saved unit class").fields.mUnitType;
            (ty, ty == TYPE_PATH_POINT, u.unit.mComplexUnit.is_some())
        })
    }
    fn write_unit(&mut self) -> i32 {
        self.unit_file(self.unit, false)
    }
}
