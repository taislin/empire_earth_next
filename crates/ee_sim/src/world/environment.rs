//! Simulation-owned weather and calamity state. A load can stage a new
//! environment while the previous one is still live. Only the installed
//! environment contributes storm bounds to unit movement.

use crate::app::storm::{EeAppStormFields, STORM_BLIZZARD, STORM_SNOW};
use crate::astar::storage::AStarRect;
use crate::tech::calamity_record::Calamities;
use std::collections::BTreeMap;
use std::sync::{Arc, RwLock};

#[derive(Debug, Default)]
pub struct Environment {
    pub random: Arc<ee_base::random::RandomStream>,
    /// Weather and calamity actions share area templates and their graphics.
    pub areas: Arc<crate::tech::area_records::AreaRecords>,
    pub calamities: Arc<Calamities>,
    storms: RwLock<Storms>,
}

#[derive(Debug, Default)]
struct Storms {
    current: usize,
    managers: BTreeMap<usize, Vec<StormEntry>>,
}

#[derive(Debug)]
struct StormEntry {
    handle: usize,
    snow: bool,
    area: StormArea,
}

/// Kept by both the storm's effect and the simulation. Neither holds a
/// rectangle lock over a route request, file operation or rendering call.
#[derive(Debug, Default, Clone)]
pub struct StormArea(Arc<RwLock<StormRect>>);

impl StormArea {
    pub fn bounds(&self) -> StormRect {
        *self.0.read().unwrap()
    }

    pub fn set(&self, bounds: StormRect) {
        *self.0.write().unwrap() = bounds;
    }
}

impl Environment {
    pub fn graphic_effects(&self) -> &Arc<super::graphic_effects::GraphicEffects> {
        &self.areas.graphic_effects
    }

    pub fn install_manager(&self, manager: usize) {
        self.storms.write().unwrap().current = manager;
    }

    /// Deleting a staged save or an old manager after replacement must
    /// leave the currently installed manager intact.
    pub fn uninstall_manager(&self, manager: usize) {
        let mut storms = self.storms.write().unwrap();
        if storms.current == manager {
            storms.current = 0;
        }
    }

    pub fn add_storm(&self, manager: usize, handle: usize, fields: &EeAppStormFields, area: StormArea) {
        let snow = matches!(fields.mType, STORM_SNOW | STORM_BLIZZARD);
        self.storms.write().unwrap().managers.entry(manager).or_default().push(StormEntry { handle, snow, area });
    }

    pub fn remove_storm(&self, manager: usize, index: usize) {
        let mut storms = self.storms.write().unwrap();
        let list = storms.managers.get_mut(&manager).expect("live environment");
        list.remove(index);
        if list.is_empty() {
            storms.managers.remove(&manager);
        }
    }

    /// Storms can be disabled without changing which manager is installed.
    pub fn clear_storms(&self, manager: usize) {
        self.storms.write().unwrap().managers.remove(&manager);
    }

    pub fn storm_handles(&self, manager: usize) -> Vec<usize> {
        let storms = self.storms.read().unwrap();
        storms.managers.get(&manager).into_iter().flatten().map(|s| s.handle).collect()
    }

    pub fn in_snow(&self, tile: [i32; 2]) -> bool {
        let storms = self.storms.read().unwrap();
        storms
            .managers
            .get(&storms.current)
            .is_some_and(|list| list.iter().rev().any(|storm| storm.snow && storm.area.bounds().contains(tile)))
    }
}

/// `U2DRectangle<long>` in its member order (bottom, left, right, top).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct StormRect {
    pub bottom: i32,
    pub left: i32,
    pub right: i32,
    pub top: i32,
}

impl StormRect {
    /// `Set(point)`
    pub fn at(p: [i32; 2]) -> StormRect {
        StormRect { bottom: p[1], left: p[0], right: p[0], top: p[1] }
    }

    /// the edges out by `by`, clamped to [0, size] (the C++'s `max(x - by, 0)` and `min(x + by, size)`)
    pub fn grown(self, by: i32, size: i32) -> StormRect {
        let lo = |v: i32| if v - by > 0 { v - by } else { 0 };
        let hi = |v: i32| if v + by < size { v + by } else { size };
        StormRect { top: lo(self.top), left: lo(self.left), right: hi(self.right), bottom: hi(self.bottom) }
    }

    /// `Contains(point)`
    pub fn contains(&self, p: [i32; 2]) -> bool {
        p[0] >= self.left && p[0] <= self.right && p[1] >= self.top && p[1] <= self.bottom
    }

    pub fn astar(self) -> AStarRect {
        AStarRect { bottom: self.bottom, left: self.left, right: self.right, top: self.top }
    }
}

#[test]
fn snow_tracks_only_installed_storms_as_they_move_and_load() {
    use crate::app::storm::{STORM_HURRICANE, STORM_RAIN};
    let fields = |storm_type| EeAppStormFields { mType: storm_type, ..Default::default() };
    let env = Environment::default();
    let area = StormArea::default();
    area.set(StormRect::at([5, 5]).grown(2, 10));
    env.install_manager(1);
    env.add_storm(1, 11, &fields(STORM_RAIN), area.clone());
    env.add_storm(1, 12, &fields(STORM_HURRICANE), area.clone());
    env.add_storm(2, 21, &fields(STORM_BLIZZARD), area.clone());
    assert!(!env.in_snow([5, 5]));
    assert_eq!(env.storm_handles(1), [11, 12]);
    env.install_manager(2);
    env.uninstall_manager(1);
    assert!(env.in_snow([5, 5]));
    env.uninstall_manager(2);
    assert!(!env.in_snow([5, 5]));
    env.install_manager(2);
    assert!(env.in_snow([3, 7]));
    assert!(!env.in_snow([2, 7]));
    area.set(StormRect::at([0, 1]));
    assert!(!env.in_snow([3, 7]));
    assert!(env.in_snow([0, 1]));
    env.remove_storm(2, 0);
    assert!(!env.in_snow([0, 1]));
    env.add_storm(2, 22, &fields(STORM_SNOW), area);
    assert!(env.in_snow([0, 1]));
    env.clear_storms(2);
    assert!(!env.in_snow([0, 1]));
}
