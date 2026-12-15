//! RTS player save order and error handling. The base player record includes
//! visibility, IDs, color, name, unit buckets and observer mode. Unit loads
//! may reenter the world, so each field is copied independently.
//!
//! Kept quirks: the 0.207 and older saves' "sees all" flag cleared after its read; the hash bucket length read and
//! dropped; a bucket's unit count carried into the next bucket when its read fails (the loop ends there); the pending
//! units added whatever the units' reads returned; the observer flag read only after a clean unit loop.

#![allow(non_snake_case)]
use super::player_objects::EeRtsUnitBucket;
#[cfg(not(test))]
use crate::units::player_save::SaveFile;

pub use crate::world::player_fields::EeUnitsRtsPlayerFields;

/// The base player record has two scalar types. Unit transfers run outside the
/// player's borrow because the nested save can inspect any player.
pub trait PlayerRecordIo {
    fn read_bool(&mut self, out: &mut bool) -> i32;
    fn read_ulong(&mut self, out: &mut u32) -> i32;
    fn write_bool(&mut self, value: bool) -> i32;
    fn write_ulong(&mut self, value: u32) -> i32;
    fn load_color(&mut self) -> i32;
    fn save_color(&mut self) -> i32;
    fn shade(&mut self);
    fn load_name(&mut self) -> i32;
    fn save_name(&mut self) -> i32;
    fn load_unit(&mut self) -> i32;
    fn save_units(&mut self) -> i32;
    fn add_pending(&mut self);
}

const OK: i32 = 0;
/// The id buckets the save walks (`RTSPlayer::mUnitBuckets`).
const BUCKETS: u32 = 0x80;

/// Access to a player's `EeUnitsRtsPlayerFields`: either via `World` by player handle (releasing the `World` borrow
/// around every host call) or directly via `&mut` (unit tests).
pub enum Rec<'a> {
    Player(&'a dyn crate::world::game_hooks::GameWorld, u64),
    Direct(&'a mut EeUnitsRtsPlayerFields),
}

impl Rec<'_> {
    fn get(&self) -> EeUnitsRtsPlayerFields {
        match self {
            Rec::Player(owner, p) => owner.inspect(|w| w.player_by_handle(*p).map(|pl| pl.rts).unwrap_or_default()),
            Rec::Direct(r) => **r,
        }
    }
    fn set(&mut self, f: impl FnOnce(&mut EeUnitsRtsPlayerFields)) {
        match self {
            Rec::Player(owner, p) => {
                owner.update(|w| {
                    if let Some(pl) = w.player_by_handle_mut(*p) {
                        f(&mut pl.rts)
                    }
                });
            }
            Rec::Direct(r) => f(r),
        }
    }
}

fn read_bool<H: PlayerRecordIo + ?Sized>(
    h: &mut H,
    rec: &mut Rec<'_>,
    field: fn(&mut EeUnitsRtsPlayerFields) -> &mut bool,
) -> i32 {
    let mut v = *field(&mut rec.get());
    let r = h.read_bool(&mut v);
    rec.set(|s| *field(s) = v);
    r
}

fn read_ulong<H: PlayerRecordIo + ?Sized>(
    h: &mut H,
    rec: &mut Rec<'_>,
    field: fn(&mut EeUnitsRtsPlayerFields) -> &mut u32,
) -> i32 {
    let mut v = *field(&mut rec.get());
    let r = h.read_ulong(&mut v);
    rec.set(|s| *field(s) = v);
    r
}

/// `RTSPlayer::Load`: the flags, the ids, the colour (and the shade from it), the name, every bucket's units, the
/// observer flag; the first read error.
pub fn load<H: PlayerRecordIo + ?Sized>(h: &mut H, mut rec: Rec<'_>, major: u32, minor: u32) -> i32 {
    let mut hash_bucket_length: u32 = 0;
    let mut unit_count: u32 = 0;
    let mut result = read_bool(h, &mut rec, |s| &mut s.mSaveVisMap);
    if result == OK {
        result = read_bool(h, &mut rec, |s| &mut s.mSeesAll);
    }
    if result == OK {
        if major == 0 && minor <= 0xcf {
            rec.set(|s| s.mSeesAll = false);
        }
        result = read_ulong(h, &mut rec, |s| &mut s.mNextUniqueID);
    }
    if result == OK {
        result = read_ulong(h, &mut rec, |s| &mut s.mPlayerID);
    }
    if result == OK {
        result = h.load_color();
    }
    if result == OK {
        h.shade();
        result = h.load_name();
    }
    if result == OK {
        result = h.read_ulong(&mut hash_bucket_length);
    }
    if result != OK {
        return result;
    }
    let mut i = 0;
    while i < BUCKETS && result == OK {
        result = h.read_ulong(&mut unit_count);
        if result == OK {
            let mut j: u32 = 0;
            while j < unit_count && result == OK {
                result = h.load_unit();
                j += 1;
            }
        }
        i += 1;
    }
    h.add_pending();
    if result == OK {
        result = read_bool(h, &mut rec, |s| &mut s.mObserverMode);
    }
    result
}

/// `RTSPlayer::Save`: the flags, the ids, the colour, the name, the unit count, the units, the observer flag; the
/// first write error.
pub fn save<H: PlayerRecordIo + ?Sized>(h: &mut H, s: &EeUnitsRtsPlayerFields) -> i32 {
    let steps: [&mut dyn FnMut(&mut H) -> i32; 9] = [
        &mut |h| h.write_bool(s.mSaveVisMap),
        &mut |h| h.write_bool(s.mSeesAll),
        &mut |h| h.write_ulong(s.mNextUniqueID),
        &mut |h| h.write_ulong(s.mPlayerID),
        &mut |h| h.save_color(),
        &mut |h| h.save_name(),
        &mut |h| h.write_ulong(s.mUnitCount),
        &mut |h| h.save_units(),
        &mut |h| h.write_bool(s.mObserverMode),
    ];
    let mut result = OK;
    for step in steps {
        result = step(h);
        if result != OK {
            return result;
        }
    }
    result
}

/// The head's save can change the links. Resolve them after that callback,
/// staying inside the bucket even when the chain continues into another.
fn bucket_tail(world: &crate::World, player: u64, bucket: EeRtsUnitBucket) -> u64 {
    (1..bucket.count)
        .fold(bucket.first as u64, |unit, _| super::player_units::next_unit_in(world, player, unit).unwrap_or(0))
}

/// Save the first unit first. The rest run backwards from the tail so
/// inserting after the head on load reconstructs the original chain.
fn save_bucket(
    bucket: EeRtsUnitBucket,
    mut save: impl FnMut(u64) -> i32,
    tail: impl FnOnce(EeRtsUnitBucket) -> u64,
    mut previous: impl FnMut(u64) -> u64,
) -> i32 {
    let first = bucket.first as u64;
    let count = bucket.count;
    if first == 0 {
        return OK;
    }
    let mut result = save(first);
    if count <= 1 {
        return result;
    }
    let mut unit = tail(bucket);
    for _ in 1..count {
        if result != OK {
            break;
        }
        result = save(unit);
        unit = previous(unit);
    }
    result
}

#[cfg(not(test))]
pub(super) fn save_units(owner: &dyn crate::world::game_hooks::GameWorld, player: u64, file: SaveFile) -> i32 {
    use crate::units::player_units;
    let mut stream = PlayerRecord { owner, player, file };
    for i in 0..BUCKETS {
        let bucket = owner.inspect(|w| w.player_by_handle(player).map(|pl| pl.buckets[i as usize]).unwrap_or_default());
        let rc = stream.write_ulong(bucket.count);
        if rc != OK {
            return rc;
        }
        let rc = save_bucket(
            bucket,
            |unit| crate::units::player_save::player_unit(owner, player, file, Some(unit)),
            |bucket| owner.inspect(|world| bucket_tail(world, player, bucket)),
            |unit| owner.inspect(|world| player_units::UnitQuery::Previous(unit).resolve(world).unwrap_or(0)),
        );
        if rc != OK {
            return rc;
        }
    }
    OK
}

#[cfg(not(test))]
struct PlayerRecord<'a> {
    owner: &'a dyn crate::world::game_hooks::GameWorld,
    player: u64,
    file: SaveFile,
}

#[cfg(not(test))]
impl PlayerRecord<'_> {
    fn stream(&self) -> ee_base::fs::CppFile {
        ee_base::fs::CppFile(crate::units::player_save::SaveCtx(self.file.file).as_ptr())
    }

    fn member<R>(&self, f: impl FnOnce(&mut crate::world::player::Player) -> R) -> R {
        self.owner.update(|w| f(w.player_by_handle_mut(self.player).expect("live player during RTS transfer")))
    }
}

#[cfg(not(test))]
impl PlayerRecordIo for PlayerRecord<'_> {
    fn read_bool(&mut self, out: &mut bool) -> i32 {
        self.stream().read_bool(out)
    }
    fn read_ulong(&mut self, out: &mut u32) -> i32 {
        use ee_base::fs::FsFile;
        self.stream().read_u32(out)
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.stream().write_bool(value)
    }
    fn write_ulong(&mut self, value: u32) -> i32 {
        use ee_base::fs::FsWrite;
        self.stream().write_u32(value)
    }
    fn load_color(&mut self) -> i32 {
        self.member(|pl| {
            let c = &mut pl.objects.mColor;
            let mut rgb = [c.red, c.green, c.blue];
            let result = ee_data::value_codecs::color_load(&mut rgb, self.stream());
            [c.red, c.green, c.blue] = rgb;
            result
        })
    }
    fn save_color(&mut self) -> i32 {
        let rgb = self.owner.inspect(|w| {
            let c = w.player_by_handle(self.player).expect("saving player").objects.mColor;
            [c.red, c.green, c.blue]
        });
        ee_data::value_codecs::color_save(&rgb, self.stream())
    }
    fn shade(&mut self) {
        self.member(|pl| {
            let c = pl.objects.mColor;
            pl.objects.mShadeColor.red = c.red * 0.6;
            pl.objects.mShadeColor.green = c.green * 0.6;
            pl.objects.mShadeColor.blue = c.blue * 0.6;
        });
    }
    fn load_name(&mut self) -> i32 {
        self.member(|pl| pl.names.mName.load(&mut self.stream()))
    }
    fn save_name(&mut self) -> i32 {
        self.member(|pl| pl.names.mName.save(&mut self.stream()))
    }
    fn load_unit(&mut self) -> i32 {
        crate::units::player_save::player_unit(self.owner, self.player, self.file, None)
    }
    fn save_units(&mut self) -> i32 {
        save_units(self.owner, self.player, self.file)
    }
    fn add_pending(&mut self) {
        crate::units::player_units::add_pending_units(self.player, true, false);
    }
}

#[cfg(not(test))]
pub(super) fn ee_units_rts_player_load(
    owner: &dyn crate::world::game_hooks::GameWorld,
    player: u64,
    file: SaveFile,
) -> i32 {
    load(&mut PlayerRecord { owner, player, file }, Rec::Player(owner, player), file.major, file.minor)
}

#[cfg(not(test))]
pub(super) fn ee_units_rts_player_save(
    owner: &dyn crate::world::game_hooks::GameWorld,
    player: u64,
    file: SaveFile,
) -> i32 {
    let s = owner.inspect(|w| w.player_by_handle(player).map(|pl| pl.rts).unwrap_or_default());
    save(&mut PlayerRecord { owner, player, file }, &s)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Step {
        ReadBool,
        ReadId,
        WriteBool,
        WriteId,
        LoadColor,
        SaveColor,
        LoadName,
        SaveName,
        Shade,
        LoadUnit,
        SaveUnits,
        AddPending,
    }
    use std::collections::VecDeque;
    use Step::*;

    #[test]
    fn tail_respects_the_bucket_length_and_stale_links() {
        let mut world = crate::World::new();
        let [(a, head), (b, middle), (c, end)] =
            [(); 3].map(|_| world.units_mut().insert(Box::new(crate::world::Unit::new(false)), false));
        world.units_mut().get_mut(a).unwrap().rts.mNext = Some(b);
        world.units_mut().get_mut(b).unwrap().rts.mNext = Some(c);
        let bucket = |count| EeRtsUnitBucket { count, first: head as usize };
        assert_eq!(bucket_tail(&world, 0, bucket(2)), middle);
        assert_eq!(bucket_tail(&world, 0, bucket(3)), end);
        world.units_mut().remove(c);
        assert_eq!(bucket_tail(&world, 0, bucket(3)), 0);
    }

    #[test]
    fn buckets_keep_head_then_reverse_chain_order_and_stop_at_first_error() {
        let mut log = vec![];
        for (count, first) in [(1, 17), (2, 16), (4, 30)] {
            log.push(count as i32);
            assert_eq!(
                save_bucket(
                    EeRtsUnitBucket { count, first },
                    |unit| {
                        log.push(unit as i32);
                        OK
                    },
                    |b| b.first as u64 + u64::from(b.count - 1) * 2,
                    |u| u - 2
                ),
                OK
            );
        }
        assert_eq!(log, [1, 17, 2, 16, 18, 4, 30, 36, 34, 32]);
        let mut writes = 0;
        assert_eq!(
            save_bucket(
                EeRtsUnitBucket { count: 4, first: 30 },
                |u| {
                    writes += 1;
                    if u == 36 {
                        7
                    } else {
                        OK
                    }
                },
                |b| b.first as u64 + u64::from(b.count - 1) * 2,
                |u| u - 2
            ),
            7
        );
        assert_eq!(writes, 2);
        assert_eq!(
            save_bucket(EeRtsUnitBucket::default(), |_| unreachable!(), |_| unreachable!(), |_| unreachable!()),
            OK
        );
    }

    /// A file of values with a log of the C++ parts; a failing call by count.
    #[derive(Default)]
    struct File {
        data: VecDeque<(i64, u8)>,
        log: Vec<Step>,
        fail_name: bool,
        loaded_units: u32,
        fail_read: Option<usize>,
        reads: usize,
    }

    impl File {
        fn next(&mut self, step: Step, accept: impl FnOnce(i64, u8)) -> i32 {
            self.log.push(step);
            self.reads += 1;
            if self.fail_read == Some(self.reads) {
                return 3;
            }
            let Some((i, b)) = self.data.pop_front() else { return 3 };
            accept(i, b);
            OK
        }
    }

    impl PlayerRecordIo for File {
        fn read_bool(&mut self, out: &mut bool) -> i32 {
            self.next(ReadBool, |_, b| *out = b != 0)
        }
        fn read_ulong(&mut self, out: &mut u32) -> i32 {
            self.next(ReadId, |i, _| *out = i as u32)
        }
        fn write_bool(&mut self, value: bool) -> i32 {
            self.log.push(WriteBool);
            self.data.push_back((0, u8::from(value)));
            OK
        }
        fn write_ulong(&mut self, value: u32) -> i32 {
            self.log.push(WriteId);
            self.data.push_back((i64::from(value), 0));
            OK
        }
        fn load_color(&mut self) -> i32 {
            self.log.push(LoadColor);
            OK
        }
        fn save_color(&mut self) -> i32 {
            self.log.push(SaveColor);
            OK
        }
        fn shade(&mut self) {
            self.log.push(Shade);
        }
        fn load_name(&mut self) -> i32 {
            self.log.push(LoadName);
            OK
        }
        fn save_name(&mut self) -> i32 {
            self.log.push(SaveName);
            if self.fail_name {
                5
            } else {
                OK
            }
        }
        fn load_unit(&mut self) -> i32 {
            self.log.push(LoadUnit);
            self.loaded_units += 1;
            OK
        }
        fn save_units(&mut self) -> i32 {
            self.log.push(SaveUnits);
            for k in 0..BUCKETS {
                self.data.push_back((if k == 5 { 2 } else { 0 }, 0));
            }
            OK
        }
        fn add_pending(&mut self) {
            self.log.push(AddPending);
        }
    }

    fn sample() -> EeUnitsRtsPlayerFields {
        EeUnitsRtsPlayerFields {
            mNextUniqueID: 77,
            mPlayerID: 3,
            mUnitCount: 2,
            mSlot: 0xff,
            mSeesAll: true,
            mSaveVisMap: true,
            mObserverMode: true,
        }
    }

    #[test]
    fn save_then_load_round_trips_with_the_parts_in_order() {
        let mut f = File::default();
        let rec = sample();
        assert_eq!(save(&mut f, &rec), OK);
        assert_eq!(
            f.log,
            vec![WriteBool, WriteBool, WriteId, WriteId, SaveColor, SaveName, WriteId, SaveUnits, WriteBool,]
        );
        // the save writes the unit count where the load reads the hash bucket length
        let mut back = EeUnitsRtsPlayerFields { mSlot: 9, ..Default::default() };
        f.log.clear();
        assert_eq!(load(&mut f, Rec::Direct(&mut back), 0, 0x118), OK);
        assert_eq!(f.loaded_units, 2);
        assert_eq!(back, EeUnitsRtsPlayerFields { mSlot: 9, mUnitCount: 0, ..sample() });
        let shade = f.log.iter().position(|&o| o == Shade).unwrap();
        assert_eq!(f.log[shade - 1], LoadColor);
        assert_eq!(f.log[shade + 1], LoadName);
        assert_eq!(f.log.iter().filter(|&&o| o == AddPending).count(), 1);
        assert!(f.data.is_empty());
    }

    #[test]
    fn old_saves_clear_sees_all() {
        let mut f = File::default();
        let rec = sample();
        save(&mut f, &rec);
        let mut back = EeUnitsRtsPlayerFields::default();
        assert_eq!(load(&mut f, Rec::Direct(&mut back), 0, 0xcf), OK);
        assert!(!back.mSeesAll);
        assert!(back.mSaveVisMap && back.mObserverMode);
    }

    #[test]
    fn a_failed_read_stops_where_the_original_did() {
        // the third read (the next unique id) fails: no colour, no units, no pending units
        let mut f = File::default();
        save(&mut f, &sample());
        f.log.clear();
        f.fail_read = Some(3);
        let mut back = EeUnitsRtsPlayerFields::default();
        assert_eq!(load(&mut f, Rec::Direct(&mut back), 0, 0x118), 3);
        assert!(!f.log.contains(&LoadColor));
        assert!(!f.log.contains(&AddPending));
        // a failed bucket count: the pending units are added, the observer flag is not read
        let mut f = File::default();
        save(&mut f, &sample());
        f.log.clear();
        f.fail_read = Some(8);
        let mut back = EeUnitsRtsPlayerFields::default();
        assert_eq!(load(&mut f, Rec::Direct(&mut back), 0, 0x118), 3);
        assert!(f.log.contains(&AddPending));
        assert!(!back.mObserverMode);
        assert_eq!(f.loaded_units, 0);
    }

    #[test]
    fn a_failed_write_returns_at_once() {
        let mut f = File { fail_name: true, ..Default::default() };
        assert_eq!(save(&mut f, &sample()), 5);
        assert_eq!(f.log.last(), Some(&SaveName));
        assert_eq!(f.log.len(), 6);
    }
}
