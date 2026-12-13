//! TEST ONLY: the world views' check (the simulation capture's VWCK record). Every physics tick while the capture
//! runs, [`digest`] folds a fixed list of the world's, every player's, every listed unit's and every map tile's
//! fields, read through the views, into an FNV-1a 64 of 32-bit words, and `ee_world_view_check` writes it. The list
//! and its order are those of the C++ fold over the members that checked the views every tick until the game's
//! leaves round 1 (`EEWorldViewCheck.cpp`, deleted; it stopped EE-SIM when the two differed, and they never did): a
//! `long` as its low 32 bits, a `bool` as 0 or 1, a float as its bits, a missing object as 0xffffffff. The record
//! keeps the capture gate's baseline, so a view that changes what it reads still shows there.

// `c_ulong` and `c_long` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::world::view::{MapView, PlayerView, UnitView, WorldView, EE_WORLD_PLAYER_SLOTS};

/// The check's counts and digest.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeWorldViewDigest {
    pub players: u32,
    pub units: u32,
    pub tiles: u32,
    pub digest: u64,
}

/// FNV-1a 64 over little-endian 32-bit words.
struct Fold(u64);

impl Fold {
    fn word(&mut self, v: u32) {
        for b in v.to_le_bytes() {
            self.0 ^= u64::from(b);
            self.0 = self.0.wrapping_mul(0x100_0000_01b3);
        }
    }
    fn float(&mut self, v: f32) {
        self.word(v.to_bits());
    }
    fn flag(&mut self, v: bool) {
        self.word(u32::from(v));
    }
}

const NONE: u32 = 0xffff_ffff;

fn unit(f: &mut Fold, world: Option<&crate::World>, u: &UnitView) {
    f.word(u.id());
    let (x, y) = u.tile_xy();
    f.word(x as u32);
    f.word(y as u32);
    f.flag(u.valid());
    f.flag(u.queued_for_delete());
    f.flag(u.node_freed());
    f.word(u32::from(u.kind()));
    let tile = match world {
        Some(sw) => u.tile_in(sw),
        None => u.tile(),
    };
    f.flag(tile.is_some());
    f.word(tile.map_or(0, |t| t.terrain_type() as u32));
    let owner = match world {
        Some(sw) => u.player_in(sw),
        None => u.player(),
    };
    f.word(owner.map_or(NONE, |p| p.id()));
    if !u.is_unit() {
        return;
    }
    f.word(u.resource_type() as u32);
    f.word(u.hit_points() as u32);
    f.word(u.resource_amount() as u32);
    f.word(u32::from(u.hidden_flags()));
    let cls = match world {
        Some(sw) => u.class_in(sw),
        None => u.class(),
    };
    match cls {
        Some(c) => {
            f.word(c.category() as u32);
            f.word(c.unit_type() as u32);
            f.word(c.family() as u32);
            f.float(c.range());
        }
        None => f.word(NONE),
    }
    match u.stats() {
        Some(s) => {
            f.float(s.range());
            f.float(s.scale());
            f.word(s.max_hit_points() as u32);
        }
        None => f.word(NONE),
    }
    let complex = match world {
        Some(sw) => u.complex_unit_handle_in(sw),
        None => u.complex_unit_handle(),
    };
    f.word(if complex == 0 {
        0
    } else if complex == u.handle() {
        1
    } else {
        2
    });
    if !u.is_complex() {
        return;
    }
    f.float(u.height());
    f.float(u.sight());
    f.word(u.facing() as u32);
    f.flag(u.is_built());
    f.flag(u.commandable());
    f.flag(u.cloaked());
    f.word(u32::from(u.experience()));
    f.word(u.formation_slot() as u32);
    f.word(u.power() as u32);
    let loc = match world {
        Some(sw) => u.location_in(sw),
        None => u.location(),
    };
    for v in loc {
        f.float(v);
    }
    f.word(u.command_type());
    let g = match world {
        Some(sw) => u.goal_in(sw),
        None => u.goal(),
    };
    match g {
        Some((kind, id)) => {
            f.word(u32::from(kind));
            f.word(id);
        }
        None => f.word(NONE),
    }
    let ag = match world {
        Some(sw) => u.active_goal_in(sw),
        None => u.active_goal(),
    };
    f.word(ag.map_or(NONE, |(kind, _)| u32::from(kind)));
    let cargo = u.cargo_len();
    f.word(cargo as u32);
    for i in 0..cargo {
        let c = match world {
            Some(sw) => u.cargo_in(sw, i),
            None => u.cargo(i),
        };
        f.word(c.map_or(0, |c| c.id()));
    }
}

fn player(f: &mut Fold, world: Option<&crate::World>, p: &PlayerView) -> u32 {
    let pl = p.player();
    f.word(p.id());
    f.word(pl.rts.mNextUniqueID as u32);
    f.word(pl.rts.mUnitCount as u32);
    f.word(u32::from(p.slot()));
    f.flag(p.sees_all());
    f.flag(p.save_vis_map());
    f.flag(p.observer());
    for v in p.color() {
        f.float(v);
    }
    f.flag(p.selected_group_handle() != 0);
    for i in 0..17 {
        f.word(p.enemy(i) as u32);
    }
    for v in pl.saved.mResourceCaps {
        f.word(v as u32);
    }
    f.word(pl.saved.mPopLimit as u32);
    f.word(pl.saved.mPopulationCount as u32);
    f.word(pl.saved.mGameResult as u32);
    f.flag(p.shared_los());
    f.float(pl.fields.mTributeFee);
    f.word(pl.fields.mHeroLimit as u32);
    f.word(pl.fields.mNumHeroes as u32);
    let mut units = 0u32;
    match world {
        Some(sw) => {
            for u in p.units_in(sw) {
                unit(f, Some(sw), &u);
                units += 1;
            }
        }
        None => {
            for u in p.units() {
                unit(f, None, &u);
                units += 1;
            }
        }
    }
    f.word(units);
    units
}

fn map(f: &mut Fold, world: Option<&crate::World>, m: &MapView) -> u32 {
    let size = m.size();
    let mp = m.as_map();
    f.word(size as u32);
    f.word(m.player_count() as u32);
    f.word(mp.rts.mL195610 as u32);
    f.word(mp.rts.mL195614 as u32);
    f.word(mp.fields.mMapCharacteristics as u32);
    let words = m.visibility_words();
    let mut tiles = 0u32;
    for y in 0..size {
        for x in 0..size {
            let Some(t) = m.tile(x, y) else {
                f.word(0);
                continue;
            };
            tiles += 1;
            f.word(1);
            f.word(t.terrain_type() as u32);
            f.float(t.height());
            f.word(i32::from(t.ai_value()) as u32);
            if t.has_visibility() {
                for w in 0..words {
                    f.word(t.visibility_word(w).unwrap_or(0));
                }
            }
            let mut count = 0u32;
            match world {
                Some(sw) => {
                    for u in t.units_in(sw) {
                        f.word(u.map_or(0, |u| u.id()));
                        count += 1;
                    }
                }
                None => {
                    for u in t.units() {
                        f.word(u.map_or(0, |u| u.id()));
                        count += 1;
                    }
                }
            }
            f.word(count);
        }
    }
    tiles
}

fn digest_opt(world: Option<&crate::World>, w: &WorldView) -> EeWorldViewDigest {
    let mut f = Fold(0xcbf2_9ce4_8422_2325);
    let mut out = EeWorldViewDigest::default();
    f.word(w.num_players() as u32);
    f.word(w.current_player_index() as u32);
    for i in 0..EE_WORLD_PLAYER_SLOTS {
        let p = match world {
            Some(sw) => w.player_in(sw, i),
            None => w.player(i),
        };
        f.flag(p.is_some());
        if let Some(p) = p {
            out.players += 1;
            out.units += player(&mut f, world, &p);
        }
    }
    let m = match world {
        Some(sw) => MapView::from_world(sw),
        None => w.map(),
    };
    f.flag(m.is_some());
    if let Some(m) = m {
        out.tiles = map(&mut f, world, &m);
    }
    out.digest = f.0;
    out
}

/// The VWCK digest of the world `w`, through the views.
pub fn digest(w: &WorldView) -> EeWorldViewDigest {
    digest_opt(None, w)
}

/// The record's tag ("VWCK").
const EE_WORLD_VIEW_CHECK_TAG: u32 = 0x4b43_5756;

/// TEST ONLY: the VWCK record of this tick (`ticks`: the physics' ticks done), a no-op unless the capture runs and
/// keeps VWCK: the tick, the players', units' and tiles' counts, the digest's low and high words.
pub fn ee_world_view_check(ticks: u32) {
    let Some((owner, d)) = crate::world::game_hooks::with_world(|sim_world| {
        let owner = &sim_world.recording;
        if !owner.keeps(EE_WORLD_VIEW_CHECK_TAG) {
            return None;
        }
        let digest = WorldView::from_world(sim_world)
            .map_or_else(EeWorldViewDigest::default, |w| digest_opt(Some(sim_world), &w));
        Some((owner.clone(), digest))
    }) else {
        return;
    };
    let mut rec = crate::app::capture_record::Record::for_recording(EE_WORLD_VIEW_CHECK_TAG, owner);
    for v in [ticks, d.players, d.units, d.tiles, d.digest as u32, (d.digest >> 32) as u32] {
        rec.u32(v);
    }
    rec.commit();
}
