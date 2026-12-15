use super::*;
use crate::cp::file::test_file::Bytes;

/// The host of the tests: a byte file, the placement's block as one marker word, a list of centre "records" (one
/// word each; the record's own lists hold as many centres).
#[derive(Default)]
struct Host {
    file: Bytes,
    sections: TestSections,
}
#[derive(Default)]
struct TestSections {
    tile: [i32; 2],
    centers: Vec<u32>,
    log: Vec<Section>,
}
#[derive(Debug, PartialEq)]
enum Section {
    PlacementSave,
    PlacementLoad,
    CenterSave(usize),
    CenterLoad,
    SetTile,
}
const PLACEMENT: u32 = 0x9191_9191;
impl Sections for TestSections {
    fn load_placement(&mut self, file: &mut SaveFile) -> i32 {
        self.log.push(Section::PlacementLoad);
        let (r, w) = file.read_ulong(0);
        assert_eq!(w, PLACEMENT);
        r
    }
    fn save_placement(&mut self, file: &mut SaveFile) -> i32 {
        self.log.push(Section::PlacementSave);
        file.write_ulong(PLACEMENT)
    }
    fn town_tile(&self) -> [i32; 2] {
        self.tile
    }
    fn set_town_tile(&mut self, tile: [i32; 2]) {
        self.log.push(Section::SetTile);
        self.tile = tile
    }
    fn load_center(&mut self, file: &mut SaveFile) -> i32 {
        self.log.push(Section::CenterLoad);
        let (r, w) = file.read_ulong(0);
        self.centers.push(w);
        r
    }
    fn save_center(&mut self, file: &mut SaveFile, index: usize) -> i32 {
        self.log.push(Section::CenterSave(index));
        file.write_ulong(self.centers[index])
    }
}

/// A record whose every field has its own value (the k-th field: k + 1, as a word, a float k + 0.5, or a bool of
/// k's parity).
macro_rules! set_distinct {
    ($f:ident, $k:ident; $($n:ident),* $(,)?) => {
        $( $f.$n = distinct_of(&$f.$n, $k); $k += 1; )*
    };
}

fn save_of(f: &EeCpFields, h: &mut Host, minor: u32, time: u32) -> i32 {
    save(&mut h.sections, &mut SaveFile::new(&mut h.file), f, 0, minor, time, OK)
}

/// A record with lists: `centers` centres and the history.
fn with_lists(mut f: EeCpFields, centers: usize, history: &[(u32, i32)]) -> EeCpFields {
    let l = crate::cp::lists::EeCpLists {
        centers: (0..centers).map(|_| Box::default()).collect(),
        history: history.iter().map(|&(a, b)| (a as u32, b as i32)).collect(),
        ..Default::default()
    };
    f.mLists = Some(Box::new(l));
    f
}

fn history_of(f: &EeCpFields) -> Vec<(u32, i32)> {
    f.lists().history.iter().map(|&(a, b)| (a as u32, b as i32)).collect()
}

fn fresh() -> EeCpFields {
    with_lists(EeCpFields::default(), 0, &[])
}

fn distinct() -> EeCpFields {
    let mut f = EeCpFields::default();
    let mut k = 0u32;
    // through the save's field lists: every saved field (the unsaved ones keep 0)
    seg_a!(set_distinct, f, k);
    seg_b!(set_distinct, f, k);
    seg_c!(set_distinct, f, k);
    seg_d!(set_distinct, f, k);
    seg_e!(set_distinct, f, k);
    seg_f!(set_distinct, f, k);
    seg_g!(set_distinct, f, k);
    seg_h!(set_distinct, f, k);
    seg_i!(set_distinct, f, k);
    set_distinct!(f, k; mIsEnableTimeSet, mNextAttackTime, mNextExpansionTime, mPopulationCap, mRegroupPending,
        mNextPopulationTime, mLastDamagedTime);
    f
}

/// The bytes a field takes in the file (a `long` is 4 bytes on every data model).
trait FileSize {
    const SIZE: usize;
}
impl FileSize for i32 {
    const SIZE: usize = 4;
}
impl FileSize for u32 {
    const SIZE: usize = 4;
}
impl FileSize for f32 {
    const SIZE: usize = 4;
}
impl FileSize for bool {
    const SIZE: usize = 1;
}
fn size_of_field<T: FileSize>(_: &T) -> usize {
    T::SIZE
}
macro_rules! add_size {
    ($f:expr, $n_bytes:ident; $($n:ident),* $(,)?) => {
        $( $n_bytes += size_of_field(&$f.$n); )*
    };
}

trait Distinct {
    fn distinct(k: u32) -> Self;
}
impl Distinct for i32 {
    fn distinct(k: u32) -> Self {
        (k + 1) as i32
    }
}
impl Distinct for u32 {
    fn distinct(k: u32) -> Self {
        (k + 1) as u32
    }
}
impl Distinct for f32 {
    fn distinct(k: u32) -> Self {
        k as f32 + 0.5
    }
}
impl Distinct for bool {
    fn distinct(k: u32) -> Self {
        k % 2 == 1
    }
}
fn distinct_of<T: Distinct>(_: &T, k: u32) -> T {
    T::distinct(k)
}

fn load_into(f: &mut EeCpFields, h: &mut Host, minor: u32, out: &mut EeCpLoaded) -> i32 {
    load(&mut h.sections, &mut SaveFile::new(&mut h.file), f, 0, minor, OK, out)
}

#[test]
fn a_save_loads_back_to_the_same_record_with_the_kept_differences() {
    let mut f = with_lists(distinct(), 3, &[(20, -1), (242, 7)]);
    f.mNextAttackTime = 70_000;
    f.mNextExpansionTime = 5_000; // before the clock: saved wrapped
    f.mIsEnableTimeSet = true;
    let mut h =
        Host { sections: TestSections { centers: vec![11, 12, 13], ..Default::default() }, ..Default::default() };
    assert_eq!(save_of(&f, &mut h, 283, 60_000), OK);
    // the words: the two markers, 197 shared fields (some bools), the four specials, 3 centres, the history, the
    // running state
    let mut back = Host { file: Bytes { data: h.file.data.clone(), at: 0 }, ..Default::default() };
    let mut g = fresh();
    let mut out = EeCpLoaded::default();
    assert_eq!(load_into(&mut g, &mut back, 283, &mut out), OK);
    assert_eq!(back.file.at, back.file.data.len(), "read to the end");
    assert_eq!(back.sections.centers, vec![11, 12, 13]);
    assert_eq!(history_of(&g), vec![(20, -1), (242, 7)]);
    // the enable-time flag is saved as false, the times relative to the clock (RestoreManagers rebases them)
    assert!(!g.mIsEnableTimeSet);
    assert_eq!(g.mNextAttackTime, 10_000);
    assert_eq!(g.mNextExpansionTime as u32, 5_000u32.wrapping_sub(60_000));
    // the running state goes to `out`, not the record
    assert_eq!(
        out,
        EeCpLoaded {
            favorites_ok: true,
            running: true,
            population_cap: f.mPopulationCap,
            enable_time_set: true,
            regroup_pending: f.mRegroupPending,
            next_population_time: f.mNextPopulationTime,
            last_damaged_time: f.mLastDamagedTime,
        }
    );
    let mut want = f;
    want.mLists = g.mLists.clone();
    want.mIsEnableTimeSet = false;
    want.mNextAttackTime = 10_000;
    want.mNextExpansionTime = g.mNextExpansionTime;
    want.mPopulationCap = 0;
    want.mRegroupPending = false;
    want.mNextPopulationTime = 0;
    want.mLastDamagedTime = 0;
    assert_eq!(g, want);
    assert_eq!(h.sections.log[0], Section::PlacementSave);
}

#[test]
fn the_block_starts_with_the_original_s_fields_in_order() {
    let f = with_lists(distinct(), 0, &[]);
    let mut h = Host::default();
    assert_eq!(save_of(&f, &mut h, 283, 0), OK);
    let d = &h.file.data;
    let w = |at: usize| u32::from_le_bytes([d[at], d[at + 1], d[at + 2], d[at + 3]]);
    assert_eq!(w(0), PLACEMENT);
    // mLBD4, mFavoriteLandType, mNextEnableTime, then false, then three bools
    assert_eq!((w(4), w(8), w(12)), (f.mLBD4 as u32, f.mFavoriteLandType as u32, f.mNextEnableTime as u32));
    assert_eq!(&d[16..20], &[0, u8::from(f.mBuildingDamaged), u8::from(f.mCitizenDamaged), u8::from(f.mIsStarted)]);
    assert_eq!(w(20), f.mNextAttackTime as u32);
    assert_eq!(d[24], u8::from(f.mActive));
    assert_eq!(w(25), 0, "no centres");
    assert_eq!(d[29], u8::from(f.mUsesFishing));
    assert_eq!(f32::from_le_bytes([d[30], d[31], d[32], d[33]]), f.mUnitCostMedium);
    // the whole block: the placement's marker, the shared fields by their file sizes, the enable flag, the two times,
    // the two counts, the running state's 3 words and 2 bools
    let mut n = 4 + 1 + 2 * 4 + 2 * 4 + 3 * 4 + 2;
    seg_a!(add_size, f, n);
    seg_b!(add_size, f, n);
    seg_c!(add_size, f, n);
    seg_d!(add_size, f, n);
    seg_e!(add_size, f, n);
    seg_f!(add_size, f, n);
    seg_g!(add_size, f, n);
    seg_h!(add_size, f, n);
    seg_i!(add_size, f, n);
    assert_eq!(d.len(), n);
}

#[test]
fn a_refused_version_reads_nothing_and_every_lua_only_version_has_the_running_state() {
    let f = with_lists(distinct(), 0, &[]);
    let mut h = Host::default();
    assert_eq!(save_of(&f, &mut h, 283, 0), OK);
    // 0.251-0.280 (the C++ managers' blocks with the port's additions) and before 0.229 fail at once
    for minor in [255, 280, 0xe4] {
        let mut back = Host { file: Bytes { data: h.file.data.clone(), at: 0 }, ..Default::default() };
        let mut g = fresh();
        let mut out = EeCpLoaded { favorites_ok: true, ..Default::default() };
        assert_eq!(load_into(&mut g, &mut back, minor, &mut out), FAILED, "minor {minor}");
        assert_eq!((back.file.at, back.sections.log.len()), (0, 0), "nothing read");
        assert_eq!(out, EeCpLoaded::default());
    }
    // 0.281 on: the same block, the running state included (0.256 on)
    let mut back = Host { file: Bytes { data: h.file.data.clone(), at: 0 }, ..Default::default() };
    let mut g = fresh();
    let mut out = EeCpLoaded::default();
    assert_eq!(load_into(&mut g, &mut back, 281, &mut out), OK);
    assert_eq!(back.file.at, back.file.data.len());
    assert!(out.favorites_ok && out.running);
}

#[test]
fn a_short_file_keeps_the_first_error_and_the_history_s_first_values_are_read_on() {
    let f = with_lists(distinct(), 0, &[(1, 2), (3, 4), (5, 6)]);
    let mut h = Host::default();
    assert_eq!(save_of(&f, &mut h, 283, 0), OK);
    // cut inside the history's second entry's second value
    // the history's count (3) and first entry (1, 2)
    let d = &h.file.data;
    let at = (0..d.len() - 12).find(|&i| d[i..i + 12] == [3, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]).expect("the history");
    let mut back =
        Host { file: Bytes { data: h.file.data[..at + 4 + 8 + 4 + 2].to_vec(), at: 0 }, ..Default::default() };
    let mut g = fresh();
    let mut out = EeCpLoaded::default();
    assert_eq!(load_into(&mut g, &mut back, 283, &mut out), 0xa);
    // the first entry whole, the second's first value, its second not; the third's first read again (it fails too)
    assert_eq!(history_of(&g), vec![(1, 2), (3, 0), (0, 0)]);
    assert!(!out.favorites_ok && !out.running);
}

#[test]
fn first_tick_restores_favorites_before_running_state_only_for_the_loaded_player() {
    use crate::cp::Change;
    let mut world = crate::World::new();
    let slot = crate::ids::PlayerId::new(2).unwrap();
    let new_player = || {
        let mut p = Box::new(crate::world::Player::new_computer());
        p.rts.mPlayerID = 2;
        p.computer_mut().unwrap().fields.mLists = Some(Box::default());
        p
    };
    let p = new_player();
    let player = p.as_handle();
    world.set_player(slot, p);
    let queue = world.shared.fixups.clone();
    let loaded = || {
        let mut snapshot = EeCpFields { mFavoriteLandType: 87, mLists: Some(Box::default()), ..Default::default() };
        snapshot.lists_mut().history.push((3, 4));
        LoadedPlayer {
            player,
            snapshot,
            loaded: EeCpLoaded { favorites_ok: true, running: true, population_cap: 88, ..Default::default() },
            live: true,
        }
    };
    loaded().apply_in(&mut world).enqueue();
    let f = &mut world.computer_player_mut(slot).unwrap().fields;
    f.mFavoriteLandType = 1;
    f.mPopulationCap = 2;
    f.lists_mut().history.clear();
    let mut seen = Vec::new();
    queue.run(|task| {
        assert!(task.apply(&mut world).is_none());
        let f = &world.computer_player(slot).unwrap().fields;
        seen.push((f.mFavoriteLandType, f.mPopulationCap, f.lists().history.clone()));
    });
    assert_eq!(seen, [(87, 2, vec![(3, 4)]), (87, 88, vec![(3, 4)])]);
    loaded().apply_in(&mut world).enqueue();
    let old = world.set_player(slot, new_player()).unwrap();
    queue.run(|task| assert!(task.apply(&mut world).is_none()));
    let f = &world.computer_player(slot).unwrap().fields;
    assert_ne!(f.mFavoriteLandType, 87);
    assert_ne!(f.mPopulationCap, 88);
    assert!(f.lists().history.is_empty());
    drop(old);
}

#[test]
fn two_worlds_isolate_staged_and_installed_cp_selections_and_restores() {
    use crate::cp::{Change, Owner, Selection};
    let mut first = crate::World::new();
    let mut second = crate::World::new();
    let slot = crate::ids::PlayerId::new(1).unwrap();
    let make_cp = |land: u32| {
        let mut p = Box::new(crate::world::Player::new_computer());
        p.rts.mPlayerID = 1;
        let f = &mut p.computer_mut().unwrap().fields;
        f.mFavoriteLandType = land;
        f.mLists = Some(Box::default());
        p
    };

    let first_live = make_cp(11);
    let first_live_handle = first_live.as_handle();
    first.set_player(slot, first_live);
    let first_staged_handle = first.register_unplaced_player(make_cp(12));

    let second_staged_handle = second.register_unplaced_player(make_cp(22));
    second.stage_player(slot, second_staged_handle as usize);

    // Same slot index in both worlds resolves only installed players for `Slot`/`Installed`,
    // while `Owner::Player` also finds staged players in its owning world only.
    assert_eq!(Owner::Slot(1).select_in(&first).unwrap().as_handle(), first_live_handle);
    assert!(Owner::Slot(1).select_in(&second).is_none());
    assert!(Owner::Installed(second_staged_handle).select_in(&second).is_none());
    assert_eq!(
        Owner::Player(first_staged_handle).select_in(&first).unwrap().computer().unwrap().fields.mFavoriteLandType,
        12
    );
    assert!(Owner::Player(first_staged_handle).select_in(&second).is_none());

    second.install_player_from_handle(slot, second_staged_handle);
    LoadedPlayer {
        player: first_live_handle,
        snapshot: EeCpFields { mFavoriteLandType: 51, mLists: Some(Box::default()), ..Default::default() },
        loaded: EeCpLoaded { favorites_ok: true, running: true, population_cap: 61, ..Default::default() },
        live: true,
    }
    .apply_in(&mut first)
    .enqueue();
    LoadedPlayer {
        player: second_staged_handle,
        snapshot: EeCpFields { mFavoriteLandType: 71, mLists: Some(Box::default()), ..Default::default() },
        loaded: EeCpLoaded { favorites_ok: true, running: true, population_cap: 81, ..Default::default() },
        live: true,
    }
    .apply_in(&mut second)
    .enqueue();

    first.computer_player_mut(slot).unwrap().fields.mFavoriteLandType = 0;
    second.computer_player_mut(slot).unwrap().fields.mFavoriteLandType = 0;
    let first_fixups = first.shared.fixups.clone();
    first_fixups.run(|task| assert!(task.apply(&mut first).is_none()));
    // Running `first`'s fixup queue leaves `second`'s pending restore untouched.
    assert_eq!(first.computer_player(slot).unwrap().fields.mFavoriteLandType, 51);
    assert_eq!(first.computer_player(slot).unwrap().fields.mPopulationCap, 61);
    assert_eq!(second.computer_player(slot).unwrap().fields.mFavoriteLandType, 0);

    let second_fixups = second.shared.fixups.clone();
    second_fixups.run(|task| assert!(task.apply(&mut second).is_none()));
    assert_eq!(second.computer_player(slot).unwrap().fields.mFavoriteLandType, 71);
    assert_eq!(second.computer_player(slot).unwrap().fields.mPopulationCap, 81);
    assert_eq!(first.computer_player(slot).unwrap().fields.mFavoriteLandType, 51);
}
