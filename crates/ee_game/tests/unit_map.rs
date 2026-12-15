//! Random map generation owns a map before the RTS world starts the game.
use ee_game::{gamecpp::records::g_rts, sim_world};
use ee_sim::units::{uu::UuHost, uu_host::Game};
use ee_sim::world::Map;

#[test]
fn unit_creation_sees_only_the_map_published_to_rts() {
    let _session = ee_game::ee_rust_init(|_| {});
    sim_world::write_lock();
    assert!(g_rts().mMap.is_null());
    let first = sim_world::with_world_mut(|w| w.install_map(Box::new(Map::new(1.0))));
    // LevelGround must leave the terrain alone while the generator owns it.
    let generating = Game.map();
    g_rts().mMap = std::ptr::with_exposed_provenance_mut(first as usize);
    let playing = Game.map();

    // Installing the next map does not switch the running game to it.
    let second = sim_world::with_world_mut(|w| w.install_map(Box::new(Map::new(1.0))));
    let preparing_next = Game.map();
    g_rts().mMap = std::ptr::null_mut();
    sim_world::with_world_mut(|w| {
        w.remove_map(second).unwrap();
        w.remove_map(first).unwrap();
    });
    sim_world::write_unlock();

    assert_eq!(generating, 0);
    assert_eq!(playing, first);
    assert_eq!(preparing_next, first);
}
