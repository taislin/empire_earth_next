//! Ghost construction, media lifetime, persistence and farm positions.
use super::obj_fields::{EeUnitsGhostFields, GhostObj};

impl GhostObj {
    /// Reset leaves orientation, the overlap set and the spare word intact.
    pub(crate) fn reset(&mut self) {
        let f = &mut self.fields;
        *f = EeUnitsGhostFields { mUnitSet: f.mUnitSet, mU332: f.mU332, mAnimation: 7, ..Default::default() };
        self.position([0.; 3]);
    }
}

#[derive(Debug, PartialEq)]
enum Media {
    Immediate,
    Queued,
    None,
}
impl Media {
    fn load(free: bool, no_media: bool) -> Self {
        if free {
            Self::Immediate
        } else if no_media {
            Self::None
        } else {
            Self::Queued
        }
    }
    fn unload(free: bool, no_media: bool, shutdown: bool) -> Self {
        if no_media {
            Self::None
        } else if free || shutdown {
            Self::Immediate
        } else {
            Self::Queued
        }
    }
}

#[cfg(not(test))]
pub(crate) fn construct(
    world: &dyn crate::world::game_hooks::GameWorld,
    class: super::ghost_body::Class,
    player: u64,
    no_media: bool,
) -> u64 {
    use super::{ghost_body::Placement, player_rest, upgrade_media};
    use crate::app::ghosts::{GhostMedia, MediaStep};
    if class.handle == 0 {
        return 0;
    }
    let GhostMedia { id, placement: initial, owner } = MediaStep::Create { kind: class.kind as u32 as usize, player }
        .begin(world)
        .expect("newly registered placement");
    let g = id.to_raw();
    match Media::load(initial.free_camera, no_media) {
        Media::Immediate => {
            player_rest::media_check(&mut player_rest::game::Game, player, class.kind as i32, false);
            if let Some(upgrade) = Placement::get(world, g).and_then(|p| p.upgrade) {
                upgrade_media::game::player_media(upgrade, player, upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD);
            }
        }
        Media::Queued => owner.preload.post_media(
            crate::world::preload::MediaPost::LoadClass,
            initial.player_id.unwrap_or(0) as i32,
            class.kind as i32,
        ),
        Media::None => {}
    }
    g
}

#[cfg(not(test))]
pub(crate) fn destroy(p: super::ghost_body::Placement, owner: &crate::world::game_hooks::SharedWorld) {
    use super::upgrade_media;
    let shutdown = owner.shutting_down();
    match Media::unload(p.free_camera, p.no_media, shutdown) {
        Media::Immediate => {
            if let Some(upgrade) = p.upgrade {
                upgrade_media::game::player_media(upgrade, p.player, upgrade_media::Request::Unload);
            }
        }
        Media::Queued => {
            owner.preload.post_media(
                crate::world::preload::MediaPost::UnloadClass,
                p.player_id.unwrap_or(0) as i32,
                p.class.kind as i32,
            );
        }
        Media::None => {}
    }
}

/// The two wire words saved before player/class repair. A successful first
/// read is retained even if the second word fails.
#[derive(Default, Debug, PartialEq)]
pub struct SavedGhost {
    pub class: u32,
    pub player: u32,
}

impl SavedGhost {
    pub fn load<E>(&mut self, mut read: impl FnMut(&mut u32) -> Result<(), E>) -> Result<(), E> {
        read(&mut self.class)?;
        read(&mut self.player)
    }

    pub fn save<E>(&self, mut write: impl FnMut(u32) -> Result<(), E>) -> Result<(), E> {
        write(self.class)?;
        write(self.player)
    }

    pub fn checksum_lines(&self, class_name: &str) -> [String; 2] {
        [
            format!("The Ghost Unit Player Number was: {}", self.player as i32),
            format!("The Object Type was {class_name}"),
        ]
    }
}

#[cfg(test)]
#[path = "ghost_more_tests.rs"]
mod tests;
