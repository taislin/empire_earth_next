//! Owned simulation group storage (`Group`, `GroupKind`, `Groups` arena; Phase 3 WP-D).
//!
//! Replaces the heap-allocated `EeUnitsGroup` + `GroupData` (`Alloc`) boxes with a single
//! `Arena<GroupId, Group>` addressed by generational [`GroupId`] keys.

use std::collections::BTreeMap;

use crate::arena::Arena;
use crate::ids::GroupId;
use crate::units::ag_fields::EeUnitsActiveGroupFields;
use crate::units::group_obj::{
    PathRequest, EE_UNITS_GROUP_KIND_ACTIVE, EE_UNITS_GROUP_KIND_SAVED, EE_UNITS_GROUP_KIND_SELECTED,
};

/// The kind of a unit group (`EESavedGroup`, `EESelectedGroup`, or `EEActiveGroup`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GroupKind {
    #[default]
    Saved,
    Selected,
    Active,
}

impl GroupKind {
    /// Converts the legacy `EE_UNITS_GROUP_KIND_*` byte tag to a [`GroupKind`].
    pub const fn from_raw(kind: u8) -> Self {
        match kind {
            EE_UNITS_GROUP_KIND_SAVED => Self::Saved,
            EE_UNITS_GROUP_KIND_SELECTED => Self::Selected,
            _ => Self::Active,
        }
    }

    /// Converts this [`GroupKind`] back to its legacy `EE_UNITS_GROUP_KIND_*` byte tag.
    pub const fn to_raw(self) -> u8 {
        match self {
            Self::Saved => EE_UNITS_GROUP_KIND_SAVED,
            Self::Selected => EE_UNITS_GROUP_KIND_SELECTED,
            Self::Active => EE_UNITS_GROUP_KIND_ACTIVE,
        }
    }
}

/// Owned unit group stored in [`Groups`].
#[derive(Debug, Default)]
pub struct Group {
    /// Owning player handle (`EEPlayer*` during transition).
    pub player: u64,
    /// Referenced formation handle (`EEFormation*`).
    pub formation: u64,
    /// Or'ed kind flags of the group's units' classes.
    pub kind_flags: i32,
    /// A selection's hot-key group handle (`usize::MAX` / index during load before `RepairPointers`).
    pub saved_group: u64,
    /// A selection's last change timestamp (`TMGetTime()`).
    pub change_time: i32,
    /// Whether a selection needs sorting (`mNeedsSort`).
    pub needs_sort: bool,
    /// Group kind (`Saved`, `Selected`, or `Active`).
    pub kind: GroupKind,
    /// A hot-key group's index (`1..=20`, posted to the UI).
    pub index: i32,
    /// An active group's owned goal handle (`GoalId::to_raw()`, 0 for none).
    pub goal: u64,
    /// An active group's plain fields (action, speeds, flags).
    pub fields: EeUnitsActiveGroupFields,
    /// Reference count (`UReferenceCounter`, starts at 1).
    pub references: u32,
    /// Member unit handles (in group order).
    pub units: Vec<u64>,
    /// Per-unit-type member counts.
    pub type_counts: BTreeMap<i64, i64>,
    /// Pending group path requests keyed by path id.
    pub requests: BTreeMap<i64, PathRequest>,
    /// Reserved per-unit destinations keyed by unit id.
    pub destinations: BTreeMap<u32, [f32; 3]>,
    pub u48: Vec<[f32; 3]>,
    pub u58: Vec<[f32; 3]>,
}

/// Arena of live simulation unit groups.
#[derive(Debug, Default)]
pub struct Groups {
    pub(crate) areas_shown: bool,
    arena: Arena<GroupId, Group>,
}

impl Groups {
    /// Creates an empty group arena.
    pub fn new() -> Self {
        Self { arena: Arena::new(), areas_shown: false }
    }

    /// Inserts `group` into the arena and returns its generational [`GroupId`].
    pub fn alloc(&mut self, group: Group) -> GroupId {
        self.arena.insert(group)
    }

    /// Returns a shared reference to the live group for `id`, if present.
    pub fn get(&self, id: GroupId) -> Option<&Group> {
        self.arena.get(id)
    }

    /// Returns a mutable reference to the live group for `id`, if present.
    pub fn get_mut(&mut self, id: GroupId) -> Option<&mut Group> {
        self.arena.get_mut(id)
    }

    /// Looks up a live group by its transitional `u64` handle.
    pub fn get_raw(&self, raw: u64) -> Option<&Group> {
        self.arena.get(GroupId::from_raw(raw)?)
    }

    /// Mutably looks up a live group by its transitional `u64` handle.
    pub fn get_raw_mut(&mut self, raw: u64) -> Option<&mut Group> {
        self.arena.get_mut(GroupId::from_raw(raw)?)
    }

    /// Removes and returns the group for `id`, if present.
    pub fn remove(&mut self, id: GroupId) -> Option<Group> {
        self.arena.remove(id)
    }

    /// Removes a group by its transitional `u64` handle.
    pub fn remove_raw(&mut self, raw: u64) -> Option<Group> {
        self.arena.remove(GroupId::from_raw(raw)?)
    }

    /// Returns the number of live groups in the arena.
    pub fn len(&self) -> usize {
        self.arena.len()
    }

    /// Returns `true` if no groups are currently live.
    pub fn is_empty(&self) -> bool {
        self.arena.is_empty()
    }

    /// Clears all groups.
    pub fn clear(&mut self) {
        self.arena.clear();
        self.areas_shown = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn groups_arena_alloc_lookup_and_stale_key() {
        let mut groups = Groups::new();
        assert!(groups.is_empty());
        let id =
            groups.alloc(Group { kind: GroupKind::Active, references: 1, units: vec![10, 20], ..Default::default() });
        assert_eq!(groups.len(), 1);
        let raw = id.to_raw();
        assert_ne!(raw, 0);
        assert_eq!(groups.get_raw(raw).unwrap().units, vec![10, 20]);
        assert_eq!(groups.get(id).unwrap().kind, GroupKind::Active);
        assert!(groups.remove(id).is_some());
        assert!(groups.get(id).is_none());
        assert!(groups.get_raw(raw).is_none());
    }
}
