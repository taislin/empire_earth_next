use super::*;
use crate::ids::ClassId;
use crate::world::{Unit, UnitClass};

#[derive(Default)]
pub(crate) struct Mock {
    pub world: crate::World,
    pub part: GraphicPart,
    pub chains: Vec<(Tag, u32)>,
    pub steps: usize,
    boxes: usize,
    models: usize,
    walls: Vec<(i32, i32)>,
    above: bool,
    wall: u64,
    pub capture: bool,
    pub records: Vec<Record>,
}

impl Mock {
    pub fn recording() -> Self {
        Self { capture: true, ..Default::default() }
    }
    pub fn unit(&mut self, id: u32) -> u64 {
        let mut u = Box::new(Unit::new(true));
        u.rts.mUnitID = id;
        u.unit.mHitPoints = 5;
        let (i, h) = self.world.units_mut().insert(u, true);
        self.world.units_mut().get_mut(i).unwrap().unit.mComplexUnit = Some(i);
        h
    }
    pub fn edit(&mut self, h: u64) -> &mut Unit {
        self.world.units_mut().get_by_handle_mut(h).unwrap()
    }
    pub fn tag(&mut self, n: u32) -> Tag {
        let tag = (crate::geom::model_handle::ModelHandle::new(1, std::num::NonZeroU32::MIN), n);
        self.part.points.push(tag);
        self.part.tag_count = Some(self.part.points.len());
        tag
    }
}

impl LfHost for Mock {
    type Model = u64;
    fn records<R>(&self, read: impl FnOnce(&crate::World) -> R) -> R {
        read(&self.world)
    }
    fn model(&mut self, _: u64) -> u64 {
        self.models += 1;
        30
    }
    fn part(&mut self, model: &u64, _: usize) -> GraphicPart {
        assert_eq!(*model, 30);
        std::mem::take(&mut self.part)
    }
    fn box_top(&mut self, model: &u64, _: usize, _: u32) -> [f32; 3] {
        assert_eq!(*model, 30);
        self.boxes += 1;
        [0.5, 0.25, 1.5]
    }
    fn sound_frame(&mut self, _: u64) -> u32 {
        7
    }
    fn tag_chain(&mut self, model: &u64, point: Tag, frame: u32) -> crate::units::uc_create::TagChain {
        assert_eq!(*model, 30);
        self.chains.push((point, frame));
        crate::units::uc_create::TagChain {
            point: [0.5, 0.25, 1.5],
            transforms: vec![[1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1., 0., 0., 0., 0., 1.]; self.steps],
        }
    }
    fn tile_top_above(&mut self, x: i32, y: i32, _height: f32, _bare: bool) -> (bool, u64) {
        self.walls.push((x, y));
        (self.above, self.wall)
    }
    fn active_capture(&self, w: &crate::World) -> CombatCapture {
        CombatCapture(self.capture.then(|| w.shared.recording.clone()))
    }
    fn commit(&mut self, record: &Record) {
        self.records.push(record.clone());
    }
}

fn words(r: &Record) -> Vec<i32> {
    r.data.chunks(4).map(|c| i32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect()
}

#[test]
fn tags_are_first_letter_low() {
    assert_eq!(TAG_CBLB, 0x424c_4243);
    assert_eq!(TAG_CBWP & 0xff, u32::from(b'C'));
    assert_eq!(TAG_CBTL >> 24, u32::from(b'L'));
}

#[test]
fn tile_line_records_its_input_and_tiles() {
    let mut m = Mock { capture: true, ..Default::default() };
    let capture = m.active_capture(&m.world);
    let tiles = tile_line_recorded(&mut m, &capture, [0, 0], [3, 0], true, false);
    assert_eq!(tiles, tile_line(0, 0, 3, 0, true, false));
    let w = words(&m.records[0]);
    assert_eq!(&w[..7], &[0, 0, 3, 0, 1, 0, tiles.len() as i32]);
    assert_eq!(w.len(), 7 + 2 * tiles.len());
    let mut m = Mock::default();
    let capture = m.active_capture(&m.world);
    tile_line_recorded(&mut m, &capture, [0, 0], [3, 0], true, false);
    assert!(m.records.is_empty());
}

#[test]
fn a_near_or_skipping_shot_asks_nothing_of_the_walls() {
    let mut m = Mock { capture: true, ..Default::default() };
    let a = m.unit(10);
    let b = m.unit(20);
    let (blocked, blocker, _, _) = line_to_unit_blocked(&mut m, a, b);
    assert!(!blocked);
    assert_eq!(blocker, None);
    assert!(m.walls.is_empty());
    let w = words(&m.records[0]);
    assert_eq!(&w[..2], &[10, 20]);
    assert_eq!(&w[w.len() - 2..], &[0, -1]);
}

#[test]
fn a_blocking_wall_is_the_blocker() {
    let mut m = Mock { capture: true, above: true, ..Default::default() };
    let a = m.unit(10);
    let b = m.unit(20);
    m.wall = m.unit(770);
    let id = ClassId::new(4);
    let mut class = UnitClass::new();
    class.fields.mIsMelee = true;
    m.world.unit_classes_mut().insert(id, class);
    m.edit(a).unit.mUnitClass = Some(id);
    m.edit(b).rts.mTileX = 6;
    let (blocked, blocker, _, _) = line_to_unit_blocked(&mut m, a, b);
    assert!(blocked);
    assert_eq!(blocker, Some(m.wall));
    assert!(!m.walls.is_empty());
    // the melee shot is bare: no weapon point, no target top
    assert_eq!(m.models, 0);
    let w = words(m.records.iter().find(|r| r.tag == TAG_CBLB).unwrap());
    assert_eq!(&w[w.len() - 2..], &[1, 770]);
    // the bare start height's CBWP and the tile line's CBTL come first
    assert_eq!(m.records.iter().map(|r| r.tag).collect::<Vec<_>>(), vec![TAG_CBWP, TAG_CBTL, TAG_CBLB]);
}

#[test]
fn the_weapon_point_walks_the_model_chain() {
    let mut m = Mock::default();
    let a = m.unit(1);
    let tag = m.tag(50);
    m.steps = 2;
    m.edit(a).physical_model.frame = 4;
    let capture = m.active_capture(&m.world);
    assert!(start_height(&mut m, &capture, a, false).is_finite());
    assert_eq!(m.chains, [(tag, 4)]);
    assert_eq!(m.boxes, 0);
    start_height(&mut m, &capture, a, false);
    assert_eq!(m.boxes, 1);
}

#[test]
fn missing_and_empty_tag_lists_capture_distinct_states() {
    let mut m = Mock::recording();
    let a = m.unit(1);
    let capture = m.active_capture(&m.world);
    start_height(&mut m, &capture, a, false);
    m.part.tag_count = Some(0);
    start_height(&mut m, &capture, a, false);
    assert_eq!(m.boxes, 2);
    assert_eq!(words(&m.records[0])[1], 0);
    assert_eq!(words(&m.records[1])[1], 1);
}

#[test]
fn a_turret_reads_its_angle_when_found() {
    let mut m = Mock::recording();
    let a = m.unit(1);
    m.edit(a).complex.mTurretAngles.push(0.5);
    let tag = m.tag(9);
    m.part.turrets = 1;
    m.part.turret_models.push(Some(tag.0));
    let capture = m.active_capture(&m.world);
    start_height(&mut m, &capture, a, false);
    assert_eq!(&words(&m.records[0])[19..21], &[1, 0.5_f32.to_bits() as i32]);
    assert_eq!(m.chains, [(tag, 0)]);
    m.edit(a).complex.mTurretAngles.clear();
    m.tag(9);
    m.part.turrets = 1;
    start_height(&mut m, &capture, a, false);
    assert_eq!(&words(&m.records[1])[19..21], &[0, 0]);
}

#[test]
fn target_top_needs_a_complex_unit() {
    let mut m = Mock::default();
    let a = m.unit(1);
    m.edit(a).unit.mComplexUnit = None;
    assert_eq!(target_top(&mut m, a).present, 0);
    let b = m.unit(2);
    m.edit(b).unit.mHitPoints = 7;
    m.edit(b).physical_model.location.m[2][3] = 4.;
    m.edit(a).unit.mComplexUnit = m.edit(b).unit.mComplexUnit;
    let t = target_top(&mut m, a);
    assert_eq!((t.present, t.box_top, t.hit_points, t.z), (1, 1.5, 7, 4.));
}

#[test]
fn queued_line_commit_keeps_the_original_session() {
    use crate::app::capture::{record_bytes, tests::recorded_as};
    let mut expected = Vec::new();
    let outer = recorded_as("shot", |owner| {
        let capture = CombatCapture::new(owner);
        let mut m = Mock::default();
        tile_line_recorded(&mut m, &capture, [1, 1], [3, 2], false, true);
        let record = &m.records[0];
        expected = record_bytes(TAG_CBTL, &record.data);
        let nested = recorded_as("other", |_| record.commit());
        assert!(nested.is_empty());
    });
    assert_eq!(outer, expected);
}
