use super::super::dm_body::{Image, Source, Viewer};
use super::*;

#[derive(Debug, PartialEq, Eq)]
enum Event {
    Bind(u64),
    Reference(u64),
    Release(u64),
    Media(u64, bool),
    Change(Links),
    Link(u64, u64),
    Dispose(u64),
    Flag(bool),
    Id(u32),
}
use Event::*;
const D: u64 = 0x100;
#[derive(Default)]
struct Rec {
    image: Image,
    other: Image,
    log: Vec<Event>,
    unit: u64,
    player: u64,
    valid_id: Option<u32>,
    fail_id: Option<u32>,
    flag_status: i64,
}
impl Rec {
    fn repair(&mut self, d: u64) -> i64 {
        let image = self.image(d);
        repair_pointers(self, d, SavedImage { unit: image.unit as u32, player: image.player as i32, model: None })
    }
}
impl SaveView for Rec {
    type Tail = crate::units::obj_fields::EeUnitsComplexDopFields;
    fn save_record(&self, d: u64) -> SaveRecord<Self::Tail> {
        let image = self.image(d);
        SaveRecord {
            ids: self.valid_id.map(|id| (id, self.viewer(image.player).id as u32)),
            tail: image.complex.then(Default::default),
        }
    }
}
impl Records for Rec {
    fn snapshot_units(&self, _: u64) -> Vec<u64> {
        unreachable!()
    }
    fn tile_at(&self, _: i32, _: i32) -> u64 {
        unreachable!()
    }
    fn image(&self, d: u64) -> Image {
        if d == D {
            self.image
        } else {
            assert_eq!(d, 0x500);
            self.other
        }
    }
    fn source(&self, _: u64) -> Source {
        unreachable!()
    }
    fn viewer(&self, p: u64) -> Viewer {
        assert_eq!(p, self.image.player);
        Viewer { id: 2, ..Default::default() }
    }
    fn player_at(&self, index: i64) -> u64 {
        assert_eq!(index, self.image.player as i32 as i64);
        self.player
    }
    fn slot(&self, _: u64, _: usize) -> Option<u64> {
        unreachable!()
    }
    fn visibility(&self, _: u64, _: i64) -> i64 {
        unreachable!()
    }
    fn map_size(&self) -> i64 {
        unreachable!()
    }
}
impl DmHost for Rec {
    type View = Self;
    fn read<R>(&self, f: impl FnOnce(&Self) -> R) -> R {
        f(self)
    }
    fn set_file(&mut self, file: u64) -> i64 {
        self.log.push(Bind(file));
        if file == 0 {
            9
        } else {
            0
        }
    }
    fn read_value(&mut self) -> u32 {
        17
    }
    fn read_coordinate(&mut self) -> (i64, i32) {
        (5, 3)
    }
    fn link(&mut self, t: u64, d: u64, add: bool) {
        assert!(add);
        self.log.push(Link(t, d))
    }
    fn dispose(&mut self, d: u64) {
        clear(self, d, |_| ());
        self.log.push(Dispose(d))
    }
}
impl ImageRecord for Rec {
    fn update(&mut self, d: u64, links: Links) -> LinkedImage {
        assert_eq!(d, D);
        self.log.push(Change(links));
        if let Some(u) = links.unit {
            self.image.unit = u
        }
        if let Some(p) = links.player {
            self.image.player = p
        }
        if let Some(t) = links.tile {
            self.image.tile = t
        }
        LinkedImage { unit: self.image.unit, complex: self.image.complex.then(Default::default) }
    }
    fn reference(&mut self, u: u64) {
        self.log.push(Reference(u))
    }
    fn release(&mut self, u: u64) {
        self.log.push(Release(u))
    }
    fn media(&mut self, u: u64, load: bool) {
        self.log.push(Media(u, load))
    }
    fn resolve_unit(&self, id: u32) -> u64 {
        assert_eq!(id, self.image.unit as u32);
        self.unit
    }
    fn write_flag(&mut self, flag: bool) -> i64 {
        self.log.push(Flag(flag));
        self.flag_status
    }
    fn write_id(&mut self, id: u32) -> i64 {
        self.log.push(Id(id));
        if Some(id) == self.fail_id {
            4
        } else {
            0
        }
    }
}

const RESET: Links = Links { unit: Some(0), player: Some(0), tile: Some(0) };

#[test]
fn clear_unloads_a_simple_doppelgangers_media_then_releases_and_resets() {
    let mut r = Rec::default();
    r.image.unit = 0x200;
    let (retained, _) = clear(&mut r, D, |source| (source.image.unit, source.log.len()));
    assert_eq!(retained, (0x200, 0));
    assert_eq!(r.log, [Media(0x200, false), Release(0x200), Change(RESET)]);
    r.log.clear();
    r.image.unit = 0x200;
    r.image.complex = true;
    clear(&mut r, D, |_| ());
    assert_eq!(r.log, [Release(0x200), Change(RESET)]);
    r.log.clear();
    clear(&mut r, D, |_| ());
    assert_eq!(r.log, [Change(RESET)]);
}
#[test]
fn initialize_sets_player_unit_media_reference_tile_in_order() {
    let mut r = Rec::default();
    assert!(!initialize(&mut r, D, 0x200, 0x300, 0x400));
    assert_eq!(
        r.log,
        [
            Change(Links { player: Some(0x300), unit: Some(0x200), tile: None }),
            Media(0x200, true),
            Reference(0x200),
            Change(Links { tile: Some(0x400), ..Default::default() })
        ]
    );
}
#[test]
fn initialize_copy_takes_the_other_ones_unit_and_tile() {
    let mut r = Rec::default();
    r.other.unit = 0x200;
    r.other.tile = 0x400;
    r.image.complex = true;
    assert!(initialize_copy(&mut r, D, 0x500, 0x300));
    assert_eq!(
        r.log,
        [
            Change(Links { player: Some(0x300), ..Default::default() }),
            Reference(0x200),
            Change(Links { unit: Some(0x200), tile: Some(0x400), player: None })
        ]
    );
}
#[test]
fn load_keeps_the_ids_and_returns_the_second_read() {
    let mut r = Rec::default();
    assert_eq!(load(&mut r, D, 0x900).0, 5);
    assert_eq!(
        r.log,
        [
            Bind(0x900),
            Change(Links { unit: Some(17), ..Default::default() }),
            Change(Links { player: Some(3), ..Default::default() })
        ]
    );
}
#[test]
fn repair_pointers_puts_a_found_simple_doppelganger_back_on_its_tile() {
    let mut r = Rec { unit: 0x200, player: 0x300, ..Default::default() };
    r.image.tile = 0x400;
    assert_eq!(r.repair(D), 0);
    assert_eq!(
        r.log,
        [
            Change(Links { unit: Some(0x200), ..Default::default() }),
            Reference(0x200),
            Change(Links { player: Some(0x300), ..Default::default() }),
            Link(0x400, D),
            Media(0x200, true)
        ]
    );
}
#[test]
fn repair_pointers_frees_a_simple_one_whose_unit_is_gone_and_fails_a_complex_one() {
    let mut r = Rec { player: 0x300, ..Default::default() };
    assert_eq!(r.repair(D), 0);
    assert!(r.log.ends_with(&[Change(RESET), Dispose(D)]));
    assert!(!r.log.iter().any(|e| matches!(e, Media(..))));
    let mut r = Rec { unit: 0x200, ..Default::default() };
    r.image.complex = true;
    assert_eq!(r.repair(D), 9);
    assert!(!r.log.contains(&Dispose(D)));
}
#[test]
fn missing_viewer_balances_media_and_reference_before_disposal() {
    let mut r = Rec { unit: 0x200, ..Default::default() };
    assert_eq!(r.repair(D), 0);
    assert_eq!(r.log[1], Reference(0x200));
    assert!(r.log.ends_with(&[Media(0x200, true), Media(0x200, false), Release(0x200), Change(RESET), Dispose(D)]));
}
#[test]
fn save_writes_flag_unit_and_player_while_each_succeeds() {
    let mut r = Rec { valid_id: Some(42), image: Image { complex: true, ..Default::default() }, ..Default::default() };
    assert_eq!(save(r.save_record(D), &mut r, 0x900), Ok(Some(Default::default())));
    assert_eq!(r.log, [Bind(0x900), Flag(true), Id(42), Id(2)]);
    r.flag_status = 3;
    r.log.clear();
    assert_eq!(save(r.save_record(D), &mut r, 0x900), Err(3));
    assert_eq!(r.log, [Bind(0x900), Flag(true)]);
    r.flag_status = 0;
    r.fail_id = Some(42);
    r.log.clear();
    assert_eq!(save(r.save_record(D), &mut r, 0x900), Err(4));
    assert_eq!(r.log, [Bind(0x900), Flag(true), Id(42)]);
    r.valid_id = None;
    r.log.clear();
    assert_eq!(save(r.save_record(D), &mut r, 0x900), Ok(Some(Default::default())));
    assert_eq!(r.log, [Bind(0x900)]);
    r.image.complex = false;
    assert_eq!(save(r.save_record(D), &mut r, 0x900), Ok(None));
}
#[test]
fn image_snapshot_retains_the_captured_ids_and_kind_until_written() {
    let mut r = Rec { valid_id: Some(42), image: Image { complex: true, ..Default::default() }, ..Default::default() };
    let snapshot = r.save_record(D);
    r.valid_id = Some(43);
    r.image.complex = false;
    assert_eq!(save(snapshot, &mut r, 0x900), Ok(Some(Default::default())));
    assert_eq!(r.log, [Bind(0x900), Flag(true), Id(42), Id(2)]);
}
#[test]
fn failed_file_binding_stops_before_transferring_fields() {
    let mut r = Rec::default();
    assert_eq!(load(&mut r, D, 0).0, 9);
    assert_eq!(save(r.save_record(D), &mut r, 0), Err(9));
    assert_eq!(r.log, [Bind(0), Bind(0)]);
}

#[test]
fn linked_complex_images_preserve_the_model_tail_through_load_and_clear() {
    let mut r = Rec::default();
    r.image.complex = true;
    let (status, after) = load(&mut r, D, 0x900);
    assert_eq!(status, 5);
    assert_eq!(after.unit, 17);
    assert!(after.complex.is_some());
    assert!(clear(&mut r, D, |_| ()).1.unwrap().is_null());
    r.image.complex = false;
    assert!(clear(&mut r, D, |_| ()).1.is_none());
}
