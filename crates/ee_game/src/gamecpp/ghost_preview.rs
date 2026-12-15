//! Presentation inputs for placement. Screen queries use the position at
//! preview entry and only run when the simulation reaches the corresponding pick.

use ee_base::math::types::{Ge2DPoint, Ge3DPoint};
use ee_sim::units::ghost_body::{
    fill_square,
    game::{PlacementQueries, Preview},
};
#[cfg(not(test))]
use ee_sim::units::ghost_body::{preview_gate, preview_placement};

/// An editor action can run after its originating tab has gone away.
/// Keep its placement section paired with the arena that owns those ghosts.
#[derive(Clone)]
pub(crate) struct PlacementOwner {
    pub(crate) world: &'static crate::sim_world::WorldCell,
    pub(crate) preview: std::sync::Arc<ee_sim::app::ghosts::GhostPreview>,
}
impl PlacementOwner {
    pub(crate) fn new(
        world: &'static crate::sim_world::WorldCell,
        session: &ee_sim::world::game_hooks::SharedWorld,
    ) -> Self {
        Self { world, preview: session.ghost_units.clone() }
    }
}

struct Cursor(Ge2DPoint);

impl PlacementQueries for Cursor {
    fn in_view(&self) -> bool {
        let r = super::rast::game_viewport_ref().view_rectangle;
        let pt = self.0;
        pt.x >= r.left && pt.x <= r.right && pt.y >= r.top && pt.y <= r.bottom
    }

    fn ground(&self) -> (bool, [f32; 3]) {
        let mut tile = core::ptr::null_mut();
        let mut point = Ge3DPoint::default();
        let found = super::utilities::ee_gamecpp_point_unit_or_tile(
            core::ptr::from_ref(&self.0).cast(),
            &mut tile,
            core::ptr::from_mut(&mut point).cast(),
            true,
        );
        (found, [point.x, point.y, point.z])
    }

    fn pick_unit(&self) -> u64 {
        super::picker::pick_default_at([self.0.x, self.0.y], 0, true) as u64
    }

    fn tile(&self, [x, y]: &mut [i32; 2]) {
        let mut tile = core::ptr::null_mut();
        super::utilities::ee_gamecpp_point_tile_xy(core::ptr::from_ref(&self.0).cast(), &mut tile, x, y, true);
    }
}

#[cfg(not(test))]
pub(crate) fn preview_at(
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
    screen: Ge2DPoint,
) {
    preview_placement(&mut Preview::new(Cursor(screen), owner, &session.ghost_units));
}

#[cfg(not(test))]
pub(crate) fn preview_gate_at(
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
    screen: Ge2DPoint,
    direction: &mut i32,
) {
    let mut d = i64::from(*direction);
    preview_gate(&mut Preview::new(Cursor(screen), owner, &session.ghost_units), &mut d);
    *direction = d as i32;
}

/// Wall construction and the headless editor only require footprint queries.
/// Building this host must not read the viewport or the mouse.
pub(crate) fn footprint<'a>(
    owner: &'a crate::sim_world::WorldCell,
    preview: &'a ee_sim::app::ghosts::GhostPreview,
) -> impl ee_sim::units::ghost_body::GhostHost + 'a {
    Preview::new(Cursor(Ge2DPoint::default()), owner, preview)
}

pub(crate) fn fill_ghost_square(
    owner: &crate::sim_world::WorldCell,
    session: &ee_sim::world::game_hooks::SharedWorld,
    ghost: u64,
) {
    fill_square(&mut footprint(owner, &session.ghost_units), ghost);
}
