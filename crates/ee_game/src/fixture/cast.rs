//! The calamity casts (TEST ONLY). "<seq> cast <form> <enum> <offset>": the local player casts the calamity class of
//! that EECalamityEnum (3 earthquake, 4 hurricane, 9 volcano, 24 meteor storm, ...) at the camera's focus tile moved
//! <offset> tiles east (a unit kind: at the other players' unit nearest it; a global kind: everywhere), straight into
//! the calamity manager under the world's write lock, as EE-SIM --calamities does, on a thread of its own. It prints
//! "TEST UI cast <enum> <result> at <x> <y>", then every second while a calamity of that class lives "TEST UI
//! calamity <enum> alive <ms>", and "TEST UI calamity <enum> ended" (or "... timeout" after 90 s).

use crate::gamecpp::records::{cal_fields, read_unit, ref_of, visit_player_units, UnitKey};
use ee_sim::tech::calamity_class::{target_kind, ClassKey, EE_CALAMITY_TARGET_LOCATION, EE_CALAMITY_TARGET_UNIT};
use ee_sim::tech::calamity_record::{CastOrder, CastTarget};
use ee_sim::world::WorldView;

use super::host::{self, Call, EeFixtureOp as Op};

/// The local player's first living unit, the caster.
fn caster(world: &WorldView) -> Option<usize> {
    let p = world.current_player()?;
    let mut first = None;
    visit_player_units(&p, |_, u| {
        if first.is_none() && u.complex_unit_handle() != 0 && u.hit_points() > 0 {
            first = Some(u.handle() as usize);
        }
    });
    first
}

/// The other players' living unit nearest a tile (a unit calamity's target).
fn target(world: &WorldView, x: i64, y: i64) -> Option<u32> {
    let current = world.current_player().map(|p| p.handle());
    let mut best: Option<(u32, i64)> = None;
    for k in 1..world.num_players() as usize {
        let Some(p) = world.player(k) else { continue };
        if Some(p.handle()) == current {
            continue;
        }
        visit_player_units(&p, |_, u| {
            let (ux, uy) = u.tile_xy();
            let (dx, dy) = (ux - x, uy - y);
            let d = dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy));
            if u.complex_unit_handle() != 0 && u.hit_points() > 0 && best.is_none_or(|(_, b)| d < b) {
                best = Some((u.id(), d));
            }
        });
    }
    best.map(|(id, _)| id)
}

pub fn run(class_enum: i64, offset: i64) {
    let mut result = "no-class";
    let (mut x, mut y) = (0i64, 0i64);
    host::with_write_lock(|scope| {
        let Some(world) = scope.view() else { return };
        let Some(env) = crate::gamecpp::persist_parts::calamity_owner(world.fields().get().mCalamityHelper as usize)
        else {
            return;
        };
        let db = &env.calamities;
        for row in 0..db.class_count() {
            let Some(class) = db.class(ClassKey::Index(row)) else { continue };
            if i64::from(class.kind as u32) != class_enum {
                continue;
            }
            let Some(caster) = caster(&world).filter(|_| world.map().is_some()) else {
                result = "no-caster";
                break;
            };
            let camera = Call::new(Op::Camera).run();
            x = camera.f(0) as i32 as i64 + offset;
            y = camera.f(1) as i32 as i64;
            let player = world.current_player().map_or(0, |p| p.id());
            let destination = match target_kind(class.kind) {
                EE_CALAMITY_TARGET_UNIT => target(&world, x, y).map(CastTarget::Unit),
                EE_CALAMITY_TARGET_LOCATION => Some(CastTarget::Location(x as i32, y as i32)),
                _ => Some(CastTarget::Global),
            };
            let pending = destination.and_then(|target| {
                read_unit(UnitKey::Handle(caster), |world, unit| {
                    CastOrder { class: row, caster: unit.rts.mUnitID, player, target }.prepare(world)
                })
            });
            let cast = pending.is_some_and(|cast| cast.execute());
            result = if cast { "cast" } else { "refused" };
            break;
        }
    });
    host::stderr(&format!("TEST UI cast {class_enum} {result} at {x} {y}\n"));
    if result != "cast" {
        return;
    }
    for _ in 0..90 {
        host::sleep_ms(1000);
        let alive = host::with_read_lock(|scope| {
            let world = scope.view()?;
            let env = crate::gamecpp::persist_parts::calamity_owner(world.fields().get().mCalamityHelper as usize)?;
            let handle = env.calamities.last_active(class_enum as i32)?;
            Some(ref_of(cal_fields(handle)).mTimeAlive as i32)
        })
        .flatten()
        .unwrap_or(-1);
        if alive < 0 {
            host::stderr(&format!("TEST UI calamity {class_enum} ended\n"));
            return;
        }
        host::stderr(&format!("TEST UI calamity {class_enum} alive {alive}\n"));
    }
    host::stderr(&format!("TEST UI calamity {class_enum} timeout\n"));
}
