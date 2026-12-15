//! ag_sweep.rs: the sweep's host calls over a world with no player (the views need the game's objects; the sweep's
//! cases are the groups capture profile's golden).

use super::*;

#[derive(Debug, PartialEq)]
enum Capture {
    Move([f32; 3], f32),
    Together(u64, bool),
    Location(u64),
}
#[derive(Default)]
struct Calls(Vec<Capture>);

impl GroupCapture for Calls {
    fn move_goal(&mut self, point: [f32; 3], yaw: f32) -> u64 {
        self.0.push(Capture::Move(point, yaw));
        7
    }
    fn move_together(&mut self, goal: u64, together: bool) {
        self.0.push(Capture::Together(goal, together));
    }
    fn goal_sample(&mut self, goal: u64) -> (u8, u32, [f32; 3]) {
        self.0.push(Capture::Location(goal));
        (goal as u8, goal as u32, [3., 2., 1.])
    }
}
#[test]
fn a_record_draws_once_after_the_pending_groups() {
    let mut h = Calls::default();
    let mut world = crate::World::new();
    let id = crate::ids::PlayerId::new(2).unwrap();
    let mut player = Box::new(crate::world::Player::new());
    player.rts.mPlayerID = 2;
    player.group_lists =
        Some(crate::units::group_obj::EeUnitsPlayerGroups { pending: vec![1, 4, 9], ..Default::default() });
    world.set_player(id, player);
    let mut r = capture_record::Record::for_recording(TAG, world.shared.recording.clone());
    r.i32(5);
    record_group(&mut r, &world, world.player_handle(id), 11, &[]);
    assert_eq!(&r.data[4..8], &2u32.to_le_bytes());
    assert_eq!(&r.data[r.data.len() - 4..], &3u32.to_le_bytes());
    let pending_end = r.data.len();
    let expected = ee_base::random::RandomStream::default();
    world.shared.random.set_seed(37);
    expected.set_seed(37);
    let draw = expected.generate_int(0, 0x3fff_ffff);
    record_call(&mut h, &mut r, 11, &[], &world.shared.random);
    assert!(h.0.is_empty());
    assert_eq!(&r.data[pending_end..], &draw.to_le_bytes());
    assert_eq!(world.shared.random.seed(), expected.seed());
}

#[test]
fn a_record_goal_is_its_kind_id_and_location() {
    let mut h = Calls::default();
    let mut r = capture_record::Record::for_recording(TAG, Arc::default());
    record_goal(&mut h, &mut r, 0);
    assert_eq!(r.data, (-1i32).to_le_bytes());
    let mut r = capture_record::Record::for_recording(TAG, Arc::default());
    record_goal(&mut h, &mut r, 0x0102);
    assert_eq!(&r.data[8..], &[3.0f32, 2.0, 1.0].map(f32::to_le_bytes).concat());
    assert_eq!(r.data.len(), 4 * 5);
    assert_eq!(h.0, [Capture::Location(0x0102)]);
}

#[test]
fn a_move_carries_its_yaw_and_together_flag() {
    let mut h = Calls::default();
    assert_eq!(moving(&mut h, [1., 2., 3.], true, 0.5), 7);
    assert_eq!(moving(&mut h, [4., 5., 6.], false, 0.), 7);
    assert_eq!(
        h.0,
        [
            Capture::Move([1., 2., 3.], 0.5),
            Capture::Together(7, true),
            Capture::Move([4., 5., 6.], 0.),
            Capture::Together(7, false)
        ]
    );
}

#[test]
fn the_tag_is_agpl() {
    assert_eq!(TAG, (b'A' as u32) | (b'G' as u32) << 8 | (b'P' as u32) << 16 | (b'L' as u32) << 24);
}
