use super::*;
#[derive(Debug, Copy, Clone, PartialEq, Eq)]
enum Field {
    ReadUlong,
    ReadLong,
    ReadFloat,
    ReadBool,
    WriteUlong,
    WriteLong,
    WriteFloat,
    WriteBool,
    Rectangle,
    TargetLocation,
    ShakeLocation,
    EffectGeneration,
    Class,
    TargetId,
    CasterId,
    TileX,
    TileY,
    EffectHandle,
}

/// A file of 4-byte words with the C++ parts as tagged words; `fail_at` makes the n-th operation fail.
#[derive(Default)]
struct MockIo {
    words: Vec<(Field, u32)>,
    at: usize,
    ops: Vec<Field>,
    fail_at: Option<usize>,
    loading: bool,
    target_id: u32,
    caster_id: u32,
}

impl MockIo {
    fn record(&mut self, op: Field) -> i32 {
        self.ops.push(op);
        if self.fail_at == Some(self.ops.len() - 1) {
            9
        } else {
            0
        }
    }
}

impl CalamityIo for MockIo {
    fn read_ulong(&mut self, out: &mut u32) -> i32 {
        let r = self.record(Field::ReadUlong);
        if r == 0 {
            *out = self.next();
        }
        r
    }
    fn read_long(&mut self, out: &mut i32) -> i32 {
        let r = self.record(Field::ReadLong);
        if r == 0 {
            *out = self.next() as i32;
        }
        r
    }
    fn read_f32(&mut self, out: &mut f32) -> i32 {
        let r = self.record(Field::ReadFloat);
        if r == 0 {
            *out = f32::from_bits(self.next());
        }
        r
    }
    fn read_bool(&mut self, out: &mut bool) -> i32 {
        let r = self.record(Field::ReadBool);
        if r == 0 {
            *out = self.next() != 0;
        }
        r
    }
    fn write_ulong(&mut self, value: u32) -> i32 {
        let r = self.record(Field::WriteUlong);
        if r == 0 {
            self.words.push((Field::WriteUlong, value));
        }
        r
    }
    fn write_long(&mut self, value: i32) -> i32 {
        let r = self.record(Field::WriteLong);
        if r == 0 {
            self.words.push((Field::WriteLong, value as u32));
        }
        r
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        let r = self.record(Field::WriteFloat);
        if r == 0 {
            self.words.push((Field::WriteFloat, value.to_bits()));
        }
        r
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        let r = self.record(Field::WriteBool);
        if r == 0 {
            self.words.push((Field::WriteBool, value as u32));
        }
        r
    }
}
impl MockIo {
    fn linked_field(&mut self, op: Field) -> i32 {
        let r = self.record(op);
        if r == 0 {
            if self.loading {
                self.next();
            } else {
                self.words.push((op, 0));
            }
        }
        r
    }
}
impl CalamityFile for MockIo {
    fn rectangle(&mut self) -> i32 {
        self.linked_field(Field::Rectangle)
    }
    fn target_location(&mut self) -> i32 {
        self.linked_field(Field::TargetLocation)
    }
    fn shake_location(&mut self) -> i32 {
        self.linked_field(Field::ShakeLocation)
    }
    fn effect_generation(&mut self) -> i32 {
        self.linked_field(Field::EffectGeneration)
    }
    fn class(&mut self) -> i32 {
        self.linked_field(Field::Class)
    }
    fn tile_x(&mut self) -> i32 {
        self.linked_field(Field::TileX)
    }
    fn tile_y(&mut self) -> i32 {
        self.linked_field(Field::TileY)
    }
    fn effect_handle(&mut self) -> i32 {
        self.linked_field(Field::EffectHandle)
    }
    fn target_id(&mut self) -> u32 {
        self.record(Field::TargetId);
        self.target_id
    }
    fn caster_id(&mut self) -> u32 {
        self.record(Field::CasterId);
        self.caster_id
    }
}

impl MockIo {
    fn next(&mut self) -> u32 {
        let w = self.words[self.at].1;
        self.at += 1;
        w
    }
}

fn sample() -> EeCalamityFields {
    EeCalamityFields {
        mEpicenterFactor: 0.75,
        mFloatPlaceHolder1: 1.5,
        mFloatPlaceHolder2: -2.0,
        mHeight: 3.25,
        mTimeAlive: 1200.0,
        mDiscreteUpdateTime: 100.0,
        mTimeElapsedSinceLastUpdate: 12.5,
        mIntPlaceHolder1: 7,
        mIntPlaceHolder2: -1,
        mTargetUnitID: 4321,
        mOriginatingUnitID: 99,
        mPlayerNumber: 3,
        mBoolPlaceHolder1: true,
        mBoolPlaceHolder2: false,
        mInitialized: true,
        mHasTargetLocation: false,
        mHasTargetUnit: true,
    }
}

#[test]
fn reset_sets_the_numbers_of_a_new_calamity() {
    let mut f = sample();
    reset(&mut f);
    assert_eq!(
        f,
        EeCalamityFields {
            mEpicenterFactor: 1.0,
            mTargetUnitID: !0,
            mOriginatingUnitID: !0,
            ..EeCalamityFields::default()
        }
    );
}

#[test]
fn the_checksum_sums_bits_ids_and_flags() {
    let f = sample();
    let target = [10.5f32, 20.25, 1.0];
    let want = [
        target[0].to_bits() as i32 as i64,
        target[1].to_bits() as i32 as i64,
        target[2].to_bits() as i32 as i64,
        4,
        6,
        7,
        -1,
        4321,
        99,
        3,
        1 + 1 + 1,
        1.5f32.to_bits() as i32 as i64,
        (-2.0f32).to_bits() as i32 as i64,
        3.25f32.to_bits() as i32 as i64,
        100.0f32.to_bits() as i32 as i64,
        12.5f32.to_bits() as i32 as i64,
    ]
    .iter()
    .fold(0i64, |a, b| a.wrapping_add(*b));
    assert_eq!(checksum(&f, target, [4, 6]) as i64 as i32, want as i32);
    // the wrap of a 32-bit long
    let big = EeCalamityFields { mTargetUnitID: 0xffff_fff0, mOriginatingUnitID: 0x20, ..EeCalamityFields::default() };
    assert_eq!(checksum(&big, [0.0; 3], [0, 0]) as i32, 0x10);
}

#[test]
fn save_writes_the_original_order_and_load_reads_it_back() {
    let f = sample();
    let mut io = MockIo { target_id: 4321, caster_id: 99, ..MockIo::default() };
    assert_eq!(save(&mut io, &f), 0);
    assert_eq!(
        io.ops,
        [
            Field::Rectangle,
            Field::TargetLocation,
            Field::ShakeLocation,
            Field::EffectGeneration,
            Field::TargetId,
            Field::WriteUlong,
            Field::Class,
            Field::WriteFloat,
            Field::WriteFloat,
            Field::WriteFloat,
            Field::WriteFloat,
            Field::WriteLong,
            Field::WriteLong,
            Field::WriteFloat,
            Field::CasterId,
            Field::WriteUlong,
            Field::WriteUlong,
            Field::WriteFloat,
            Field::WriteFloat,
            Field::TileX,
            Field::TileY,
            Field::EffectHandle,
            Field::WriteBool,
            Field::WriteBool,
            Field::WriteBool,
            Field::WriteBool,
            Field::WriteBool,
        ]
    );
    let mut back = EeCalamityFields::default();
    let mut io = MockIo { words: io.words, loading: true, ..MockIo::default() };
    assert_eq!(load(&mut io, &mut back), 0);
    assert_eq!(back, f);
    assert_eq!(io.ops.len(), 25);
}

#[test]
fn a_failed_read_stops_the_load_with_its_error() {
    let mut io = MockIo { target_id: 1, caster_id: 2, ..MockIo::default() };
    save(&mut io, &sample());
    let mut back = EeCalamityFields { mHeight: 9.0, ..EeCalamityFields::default() };
    // the 10th operation is the height's read
    let mut io = MockIo { words: io.words, fail_at: Some(9), loading: true, ..MockIo::default() };
    assert_eq!(load(&mut io, &mut back), 9);
    assert_eq!(io.ops.len(), 10);
    assert_eq!((back.mFloatPlaceHolder2, back.mHeight, back.mTimeAlive), (-2.0, 9.0, 0.0));
}

#[test]
fn a_failed_write_stops_the_save_with_its_error() {
    let mut io = MockIo { fail_at: Some(2), ..MockIo::default() };
    assert_eq!(save(&mut io, &sample()), 9);
    assert_eq!(io.ops.len(), 3);
    let mut io = MockIo { fail_at: Some(12), ..MockIo::default() };
    assert_eq!(save(&mut io, &sample()), 9);
    assert_eq!(io.ops.len(), 13);
}

#[test]
fn location_cast_uses_tile_center_and_only_accepts_explicit_absent_caster() {
    use crate::tech::calamity_update::kind;
    let mut world = crate::World::new();
    let mut map = Box::new(crate::world::map::Map::new(1.0));
    map.rts.mSize = 2;
    map.reserve_tiles(1);
    map.reset_grid(4);
    let (slot, _) = map.take_next_tile(3.25).unwrap();
    map.set_grid_slot(1, 0, Some(slot));
    world.install_map(map);
    let class = ClassSnapshot { handle: 12, kind: kind::VOLCANO, ..Default::default() };
    let order = CastOrder { class: 9, caster: u32::MAX, player: 5, target: CastTarget::Location(1, 0) };
    let cast = order.resolve(&world, class).unwrap();
    assert_eq!((cast.caster, cast.player), (0, 5));
    let Destination::Location(p) = cast.target else { panic!("expected tile destination") };
    assert_eq!((p.x, p.y, p.z), (1.5, 0.5, 3.25));
    assert!(CastOrder { caster: 123, ..order }.resolve(&world, class).is_none());
    assert!(CastOrder { target: CastTarget::Location(-1, 0), ..order }.resolve(&world, class).is_none());
    assert!(order.resolve(&world, ClassSnapshot { kind: kind::CLOAKING, ..class }).is_none());
    let global = CastOrder { target: CastTarget::Global, ..order };
    assert!(global.resolve(&world, ClassSnapshot { kind: kind::CLOAKING, ..class }).is_none());
    let unit = CastOrder { target: CastTarget::Unit(19), ..order };
    assert!(unit.resolve(&world, ClassSnapshot { kind: kind::PLAGUE, ..class }).is_none());
}

#[test]
fn class_media_stays_live_through_start_and_releases_on_the_unloading_thread_in_row_order() {
    use crate::tech::calamity_update::kind;
    use std::{
        sync::{Mutex, Weak},
        thread,
    };
    #[derive(Debug)]
    struct Resource {
        handle: u64,
        db: Weak<Calamities>,
        log: Arc<Mutex<Vec<(u64, thread::ThreadId)>>>,
    }
    impl CalamityClass for Resource {
        fn snapshot(&self) -> ClassSnapshot {
            ClassSnapshot { handle: self.handle, kind: kind::VOLCANO, ..Default::default() }
        }
        fn start(&self, owner: &crate::world::environment::Environment, request: ResolvedCast) {
            assert!(std::ptr::eq(owner.calamities.as_ref(), self.db.as_ptr()));
            assert_eq!(request.player, 5);
            assert!(matches!(request.target, Destination::Location(_)));
            let db = self.db.upgrade().unwrap();
            // Start may re-enter the manager. No index lock should remain.
            assert!(db.classes.try_write().is_ok());
            assert_eq!(db.class(ClassKey::Index(2)).unwrap().handle, self.handle);
            db.add_active(77, kind::VOLCANO);
            self.log.lock().unwrap().push((self.handle, thread::current().id()));
        }
    }
    impl Drop for Resource {
        fn drop(&mut self) {
            let db = self.db.upgrade().unwrap();
            assert!(db.classes.try_write().is_ok());
            assert_eq!(db.active_count(), 0);
            self.log.lock().unwrap().push((self.handle, thread::current().id()));
        }
    }
    let mut world = crate::World::new();
    let mut map = Box::new(crate::world::Map::new(1.0));
    map.rts.mSize = 1;
    map.reserve_tiles(1);
    map.reset_grid(1);
    map.set_grid_slot(0, 0, Some(0));
    world.install_map(map);
    let db = &world.shared.environment.calamities;
    let log = Arc::new(Mutex::new(Vec::new()));
    let row = |handle| Some(LoadedClass::new(Resource { handle, db: Arc::downgrade(db), log: log.clone() }));
    db.replace_classes(vec![row(31), None, row(11)]);
    let order = CastOrder { class: 2, caster: u32::MAX, player: 5, target: CastTarget::Location(0, 0) };
    assert!(CastOrder::prepare_from(&world, || None).is_none());
    let denied = CastOrder { class: 1, ..order }.prepare(&world).expect("loaded database");
    assert!(!denied.execute());
    let cast = order.prepare(&world).expect("live class");
    let worker = thread::spawn(move || assert!(cast.execute()));
    let worker_id = worker.thread().id();
    worker.join().unwrap();
    assert_eq!(*log.lock().unwrap(), [(11, worker_id)]);
    assert!(db.is_active(kind::VOLCANO));
    db.clear_active();
    let shutdown_thread = thread::current().id();
    assert_eq!(db.unload(), 3);
    assert!(CastOrder::prepare_from(&world, || panic!("no roll after unload")).is_none());
    assert_eq!(db.unload(), 0);
    assert_eq!(*log.lock().unwrap(), [(11, worker_id), (31, shutdown_thread), (11, shutdown_thread)]);
}
