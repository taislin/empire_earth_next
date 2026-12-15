use super::*;

#[test]
fn the_contacts_are_cleared_then_added_last_first() {
    let log = std::cell::RefCell::new(Vec::new());
    let checks = std::cell::Cell::new(0);
    let find = |id| {
        checks.set(checks.get() + 1);
        match id {
            70 => 7,
            80 if checks.get() <= 3 => 8,
            _ => 0,
        }
    };
    restore_loaded_contacts(
        vec![(7, 70, vec![91, 0, 93]), (8, 80, vec![92]), (5, 51, vec![9])],
        find,
        |id| u64::from(id) * 10,
        |unit, id| {
            if find(id) == unit {
                log.borrow_mut().push((unit, None));
            }
        },
        |unit, peer| log.borrow_mut().push((unit, Some(peer))),
    );
    assert_eq!(log.into_inner(), [(7, None), (8, None), (7, Some(930)), (7, Some(910))]);
}

/// A file of bytes: reads from the front (0x12 on a short read, the value kept), writes appended.
#[derive(Default)]
struct Bytes {
    data: Vec<u8>,
    out: Vec<u8>,
    fail_at: Option<usize>,
}

impl Bytes {
    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        if self.data.len() < N {
            return None;
        }
        let bytes: [u8; N] = self.data[..N].try_into().ok()?;
        self.data.drain(..N);
        Some(bytes)
    }
}

impl DopFile for Bytes {
    fn read_i32(&mut self, v: &mut i32) -> i32 {
        self.take::<4>().map_or(0x12, |b| {
            *v = i32::from_le_bytes(b);
            0
        })
    }
    fn read_u32(&mut self, v: &mut u32) -> i32 {
        self.take::<4>().map_or(0x12, |b| {
            *v = u32::from_le_bytes(b);
            0
        })
    }
    fn read_f32(&mut self, v: &mut f32) -> i32 {
        self.take::<4>().map_or(0x12, |b| {
            *v = f32::from_le_bytes(b);
            0
        })
    }
    fn read_u8(&mut self, v: &mut u8) -> i32 {
        self.take::<1>().map_or(0x12, |b| {
            *v = b[0];
            0
        })
    }
    fn write_i32(&mut self, v: i32) -> i32 {
        if self.fail_at == Some(self.out.len()) {
            return 5;
        }
        self.out.extend_from_slice(&v.to_le_bytes());
        0
    }
    fn write_u32(&mut self, v: u32) -> i32 {
        if self.fail_at == Some(self.out.len()) {
            return 5;
        }
        self.out.extend_from_slice(&v.to_le_bytes());
        0
    }
    fn write_f32(&mut self, v: f32) -> i32 {
        if self.fail_at == Some(self.out.len()) {
            return 5;
        }
        self.out.extend_from_slice(&v.to_le_bytes());
        0
    }
    fn write_u8(&mut self, v: u8) -> i32 {
        if self.fail_at == Some(self.out.len()) {
            return 5;
        }
        self.out.push(v);
        0
    }
}

fn sample() -> EeUnitsComplexDopFields {
    EeUnitsComplexDopFields {
        mModel: crate::world::unit_class_fields::GraphicObjectHandle::from_raw(0x40),
        mAnimation: 3,
        mScale: 1.5,
        mPackedHitPoints: -0x7fff_ff9c, // the built flag and 100 hit points
        mTileX: -4,
        mTileY: 90,
        mFrame: 7,
        mIsFoundation: true,
        ..Default::default()
    }
}

#[test]
fn reads_and_writes_match_the_wire_format() {
    let mut f = Bytes::default();
    assert_eq!(write_tail(&mut f, &sample(), 64), 0);
    let mut expected = Vec::new();
    for word in [64i32, -0x7fff_ff9c, 7, 3, 1.5f32.to_bits() as i32, -4, 90] {
        expected.extend_from_slice(&word.to_le_bytes());
    }
    expected.push(1);
    assert_eq!(f.out, expected);
    for (major, minor, flag) in [(0, 0xe6, true), (0, 0xe5, false), (1, 0, true)] {
        let mut r = EeUnitsComplexDopFields::default();
        f.data = expected.clone();
        assert_eq!(read_tail(&mut f, &mut r, major, minor), 0);
        assert_eq!(r, EeUnitsComplexDopFields { mIsFoundation: flag, ..sample() });
        assert_eq!(f.data.len(), usize::from(!flag));
    }
}

#[test]
fn partial_reads_and_writes_stop_at_the_first_failure() {
    let mut file = Bytes::default();
    assert_eq!(write_tail(&mut file, &sample(), 64), 0);
    for n in (0..=28).step_by(4) {
        let mut f = Bytes { data: file.out[..n].to_vec(), fail_at: Some(n), ..Default::default() };
        let mut r = EeUnitsComplexDopFields {
            mModel: GraphicObjectHandle::from_raw(99),
            mFrame: 142,
            mIsFoundation: true,
            ..Default::default()
        };
        assert_eq!(read_tail(&mut f, &mut r, 0, 0xe6), 0x12);
        assert_eq!(r.mModel.raw(), if n == 0 { 0 } else { 64 });
        assert_eq!(r.mFrame, if n < 12 { 142 } else { 7 });
        assert!(r.mIsFoundation);
        assert_eq!(write_tail(&mut f, &sample(), 64), 5);
        assert_eq!(f.out, file.out[..n]);
    }
}

#[test]
fn a_simple_view_stands_built_at_its_tile_centre() {
    let mut r = sample();
    r.mPackedHitPoints = 11;
    place_simple(&mut r, 2.5);
    assert_eq!((r.mFrame, r.mAnimation, r.mScale, r.mIsFoundation), (0, 0, 2.5, false));
    assert_eq!(r.mPackedHitPoints, i32::MIN | 11);
    assert_eq!(r.mTransformation, ee_base::math::types::GeTransformation::IDENTITY);
    assert_eq!(
        tile_center([4, 6], 1., |x, y| {
            assert_eq!((x, y), (5., 7.));
            0.25
        }),
        [5., 7., 0.25]
    );
}

#[test]
fn observation_uses_the_complex_owner_and_the_simple_units_footprint() {
    let mut w = crate::World::new();
    let cid = crate::ids::ClassId::new(3);
    let mut class = crate::world::UnitClass::new();
    class.fields.mTileSize = 1;
    class.fields.mScale = 1.25;
    w.unit_classes_mut().insert(cid, class);
    let mut owner = Box::new(crate::world::Player::new());
    let pid = crate::ids::PlayerId::new(1).unwrap();
    let mut stats = crate::world::UnitClassUpgrade::new(None);
    stats.links.mModel = GraphicObjectHandle::from_raw(37);
    owner.objects.upgrades = vec![w.register_upgrade(stats); 0x137];
    w.set_player(pid, owner);
    let mut linked = Box::new(crate::world::Unit::new(true));
    linked.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    linked.rts.mPlayer = Some(pid);
    linked.complex.mIsFoundation = true;
    linked.physical_model.frame = 11;
    let (_, complex) = w.units_mut().insert(linked, false);
    let mut source = Box::new(crate::world::Unit::new(false));
    source.unit.mUnitClass = Some(cid);
    source.unit.mHitPoints = 7;
    source.rts.mTileX = 3;
    source.rts.mTileY = 4;
    let (_, unit) = w.units_mut().insert(source, false);
    let image = w.register_doppelganger(Default::default());
    let (assets, Observed::Complex(Some(model))) = (ObserveUnit { unit, complex }).apply(&mut w, image.to_raw()) else {
        panic!("missing complex image")
    };
    assert!(std::sync::Arc::ptr_eq(&assets, &w.shared));
    assert_eq!(model.raw(), 37);
    let view = &w.doppelganger(image).unwrap().complex;
    assert_eq!((view.mModel.raw(), view.mFrame, view.mPackedHitPoints), (37, 11, 7));
    let (_, Observed::Simple { model, tile, scale, half }) =
        (ObserveUnit { unit, complex: 0 }).apply(&mut w, image.to_raw())
    else {
        panic!("missing simple image")
    };
    assert!(model.is_null());
    assert_eq!((tile, scale, half), ([3, 4], 1.25, 0.5));
}
