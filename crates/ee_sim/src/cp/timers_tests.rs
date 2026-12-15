use super::*;
use crate::cp::file::test_file::{file, Bytes};

fn sample() -> Timers {
    let mut t = Timers::ZERO;
    for i in 0..EE_CP_TIMER_PLAYERS {
        t.boats[i] = i as i32;
        t.boat_hold[i] = 1000 + i as u32;
        t.schedule_epoch[i] = -(i as i32);
        t.threat_until[i] = 7;
        t.claim_steps[i] = 3;
        t.claim_last[i] = 9;
    }
    t
}

#[test]
fn the_timers_block_is_ten_arrays_of_64_and_loads_back_without_the_claims() {
    let t = sample();
    let mut b = Bytes::default();
    assert_eq!(save_timers(&mut file(&mut b), &t), OK);
    assert_eq!(b.data.len(), 10 * (4 + 64 * 4));
    assert_eq!(&b.data[..8], &[64, 0, 0, 0, 0, 0, 0, 0]);
    let (r, back) = load_timers(&mut file(&mut b));
    assert_eq!(r, OK);
    let mut want = t;
    want.claim_steps = [0; EE_CP_TIMER_PLAYERS];
    want.claim_last = [0; EE_CP_TIMER_PLAYERS];
    assert_eq!(back, Some(want));
}

#[test]
fn a_shorter_or_longer_array_keeps_the_first_64_and_zero_after() {
    let mut b = Bytes::default();
    // boats: 2 values; boat hold: 66 values (the last two dropped); then eight empty arrays
    b.u32(2).u32(5).u32(6);
    b.u32(66);
    for i in 0..66 {
        b.u32(100 + i);
    }
    for _ in 0..8 {
        b.u32(0);
    }
    let (r, t) = load_timers(&mut file(&mut b));
    assert_eq!(r, OK);
    let t = t.unwrap();
    assert_eq!((t.boats[0], t.boats[1], t.boats[2]), (5, 6, 0));
    assert_eq!((t.boat_hold[0], t.boat_hold[63]), (100, 163));
    assert_eq!(b.at, b.data.len());
    // cut short: an error and no copy
    let mut b = Bytes { data: b.data[..20].to_vec(), at: 0 };
    assert_eq!(load_timers(&mut file(&mut b)).1, None);
}

#[test]
fn the_resource_state_holds_the_claims_and_every_player_s_zones() {
    let t = sample();
    let zones = [EeCpDangerZone { x: 3, y: -4, time: 500 }, EeCpDangerZone { x: 7, y: 8, time: 900 }];
    let mut bytes = Bytes::default();
    assert_eq!(save_resource_state(&mut file(&mut bytes), &t, 3, |p| if p == 1 { &zones } else { &[] }), OK);
    assert_eq!(bytes.data.len(), 2 * (4 + 64 * 4) + 4 + 4 + (4 + 2 * 12) + 4);
    let mut back = Bytes { data: bytes.data.clone(), at: 0 };
    let mut pushed = Vec::new();
    let (r, claims) = load_resource_state(&mut file(&mut back), &mut pushed);
    assert_eq!(r, OK);
    assert_eq!(claims, Some((t.claim_steps, t.claim_last)));
    assert_eq!(pushed, vec![vec![], zones.to_vec(), vec![]]);
    // Cut inside the second zone. Keep the fields read before the failure.
    let cut = 2 * (4 + 64 * 4) + 4 + 4 + 4 + 12 + 4;
    let mut short = Bytes { data: bytes.data[..cut + 2].to_vec(), at: 0 };
    pushed.clear();
    let (r, claims) = load_resource_state(&mut file(&mut short), &mut pushed);
    assert_ne!(r, OK);
    assert_eq!(claims, None);
    assert_eq!(pushed, vec![vec![], vec![zones[0], EeCpDangerZone { x: 7, y: 0, time: 0 }]]);
}
