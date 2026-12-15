//! A node's media and cost text (were EETechTreeNode.cpp's `LoadMedia`, `UnloadMedia` and `GetCostString` and
//! EETechTreeEpoch.cpp's `LoadMediaOfKind` and `UnloadMediaOfKind`).
//!
//! The media walk: a node that makes a unit loads (unloads) its unit class's media and buttons, then each effect of its
//! researched event the media that effect uses (a button, an area effect template, a media item, a sound, another
//! class's media), sleeping a millisecond after each effect while loading, then tells the player the node's media are
//! loaded (unloaded).
#![allow(clippy::unnecessary_cast)] // c_long is 32 bits on Windows, 64 on LP64

use ee_base::util::strings::resource_string;

use crate::ids::TechNodeId;
use crate::tech::nodes::TechHost;

#[derive(Debug, Copy, Clone, PartialEq, Eq)]
pub enum Media {
    Button,
    AreaEffect,
    Item,
    Sound,
    Class,
    ClassButtons,
    Epoch,
    Sleep,
}

/// The numeric effect kinds are part of the event format.
fn effect_media(e: &crate::scenario::event::EeScenarioEvEffect) -> Option<(Media, i32)> {
    Some(match e.mKind {
        1 => (Media::Button, e.mButton),
        2 if e.mAttribute == 0x28 => (Media::AreaEffect, e.mAreaEffect),
        6 => (Media::Item, e.mMediaIndex),
        0xf | 0x10 | 0x11 | 0x12 | 0x14 | 0x15 => (Media::Sound, e.mSoundID),
        0x13 => (Media::Class, e.mNewUnitClass),
        _ => return None,
    })
}

/// `EETechTreeNode::LoadMedia(player)` (`load`) or `UnloadMedia(player)`.
pub fn node_media<H: TechHost + ?Sized>(h: &mut H, n: TechNodeId, player: usize, load: bool) {
    // Keep the template table from this node's world, but release the world
    // borrow before media loading can call back into the simulation.
    let (d, areas) = h.read_store(|store, world| {
        (store.node_data(n).expect("a loaded tech node's data").fields, world.shared.areas.clone())
    });
    if d.mMakesUnit {
        h.media(&areas, player, Media::Class, d.mUnitClass as i32, load);
        h.media(&areas, player, Media::ClassButtons, d.mUnitClass as i32, load);
    }
    let effects = h.effect_count(n);
    for i in 0..effects {
        if let Some((kind, id)) = effect_media(&h.effect(n, i)) {
            h.media(&areas, player, kind, id, load);
        }
        if load {
            h.media(&areas, player, Media::Sleep, 0, true);
        }
    }
    h.media(&areas, player, Media::Epoch, d.mID as i32, load);
}

/// `EETechTreeEpoch::LoadMediaOfKind(kind)` (`load`) or `UnloadMediaOfKind`: the epoch's nodes of that kind, in id
/// order, for the tree's player.
pub fn epoch_media_of_kind<H: TechHost + ?Sized>(h: &mut H, e: TechNodeId, kind: i32, load: bool, player: usize) {
    for n in h.epoch_nodes(e) {
        if h.node_data(n).mKind as i32 == kind {
            node_media(h, n, player, load);
        }
    }
}

/// The resources of `GetCostString` in its order, with their names' string ids (`IDS_RESOURCE_NAME_*`).
const COST_RESOURCES: [(i32, u16); 5] = [(2, 30116), (5, 30119), (6, 30120), (4, 30118), (3, 30117)];
/// `IDS_CARBON`: wood's name while the game uses carbon
const IDS_CARBON: u16 = 30121;

/// `EETechTreeNode::GetCostString`: "Food: n Gold: n Iron: n Stone: n Wood: n " of the resources the node costs (at
/// 1.0, each shown at `scale`), wood named carbon when `carbon`. A missing string keeps the name before it, as the
/// C++'s failed `GetString` left it.
pub fn cost_string(cost: &mut dyn FnMut(i32, f32) -> i32, scale: f32, carbon: bool) -> String {
    let mut text = String::new();
    let mut name = String::new();
    for (resource, id) in COST_RESOURCES {
        if cost(resource, 1.0) <= 0 {
            continue;
        }
        let id = if resource == 3 && carbon { IDS_CARBON } else { id };
        if let Some(s) = resource_string(id) {
            name = s.to_string();
        }
        text.push_str(&name);
        text.push_str(": ");
        text.push_str(&cost(resource, scale).to_string());
        text.push(' ');
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tech::nodes::EeTechNodeDataFields;

    #[test]
    fn cost_text() {
        let costs = [0, 0, 50, 0, 20, 0, 7];
        let mut cost = |r: i32, s: f32| (costs[r as usize] as f32 * s) as i32;
        assert_eq!(cost_string(&mut cost, 2.0, false), "Food: 100 Iron: 14 Stone: 40 ");
        let mut wood = |r: i32, _s: f32| if r == 3 { 5 } else { 0 };
        assert_eq!(cost_string(&mut wood, 1.0, true), "Carbon: 5 ");
        assert_eq!(cost_string(&mut wood, 1.0, false), "Wood: 5 ");
        assert_eq!(cost_string(&mut |_, _| 0, 1.0, false), "");
    }

    #[test]
    fn the_media_walk() {
        let node = crate::tech::nodes::node_fields_new();
        let data = EeTechNodeDataFields { mID: 1074, mMakesUnit: true, mUnitClass: 9, mKind: 7, ..Default::default() };
        let n = crate::tech::store::test_node(node, Some(data), false);
        let mut h = crate::tech::nodes::tests::World::new(&[]);
        let epoch = crate::tech::store::test_node(Default::default(), None, true);
        crate::tech::store::with_mut(|s| {
            s.lists_mut(epoch).unwrap().nodes.insert(1074, n);
        });
        use crate::scenario::event::EeScenarioEvEffect as E;
        h.media_effects = vec![
            E { mKind: 1, mButton: 40, ..Default::default() },
            E { mKind: 2, mAreaEffect: 3, ..Default::default() },
            E { mKind: 2, mAreaEffect: 4, mAttribute: 0x28, ..Default::default() },
            E { mKind: 6, mMediaIndex: 5, ..Default::default() },
            E { mKind: 0x11, mSoundID: 6, ..Default::default() },
            E { mKind: 0x13, mNewUnitClass: 7, ..Default::default() },
            E { mKind: 9, ..Default::default() },
        ];
        node_media(&mut h, n, 0, true);
        let sleep = (Media::Sleep, 0, true);
        assert_eq!(
            h.media_log,
            vec![
                (Media::Class, 9, true),
                (Media::ClassButtons, 9, true),
                (Media::Button, 40, true),
                sleep,
                sleep,
                (Media::AreaEffect, 4, true),
                sleep,
                (Media::Item, 5, true),
                sleep,
                (Media::Sound, 6, true),
                sleep,
                (Media::Class, 7, true),
                sleep,
                sleep,
                (Media::Epoch, 1074, true),
            ]
        );
        h.media_log.clear();
        epoch_media_of_kind(&mut h, epoch, 7, false, 0);
        assert_eq!(h.media_log.len(), 8); // no sleeps while unloading
        assert_eq!(h.media_log[7], (Media::Epoch, 1074, false));
        h.media_log.clear();
        epoch_media_of_kind(&mut h, epoch, 3, false, 0);
        assert!(h.media_log.is_empty());
    }
}
