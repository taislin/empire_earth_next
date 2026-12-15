//! Recorded statement streams of the composed host cases (`editor_seax.rs`).

use super::*;
use crate::screens::editor_actions::{EE_SCREENS_SEA_TILE, EE_SCREENS_SEU_SELECT};
use crate::screens::editor_elevation::ElevationTool;
use crate::screens::editor_whole::EE_SCREENS_SEW_OP_POST;

type Answer = Box<dyn FnMut(u32, &mut SeaxArgs) -> isize>;

/// Records every statement (op, p, q, the first integers) and answers it from the closure.
struct Rec {
    units: Vec<u64>,
    pending: Vec<usize>,
    pending_reads: Vec<usize>,
    queued: Vec<usize>,
    camera: Option<(usize, usize, GeTransformation)>,
    tool: ElevationTool,
    calls: Vec<(u32, usize, usize, [i32; 5])>,
    answer: Answer,
    files: Vec<(usize, Vec<u8>)>,
    input: Vec<Vec<u8>>,
}

impl Rec {
    fn new(answer: impl FnMut(u32, &mut SeaxArgs) -> isize + 'static) -> Self {
        Rec {
            units: Vec::new(),
            pending: Vec::new(),
            pending_reads: Vec::new(),
            queued: Vec::new(),
            camera: None,
            tool: ElevationTool::Hills,
            calls: Vec::new(),
            answer: Box::new(answer),
            files: Vec::new(),
            input: Vec::new(),
        }
    }
    fn ops(&self) -> Vec<u32> {
        self.calls.iter().map(|c| c.0).collect()
    }
}

impl SeaxHost for Rec {
    fn pending_unit(&mut self, player: usize, index: usize) -> Option<usize> {
        assert_eq!(player, 10);
        self.pending_reads.push(index);
        self.pending.get(index).copied()
    }
    fn queue_pending(&mut self, player: usize, index: usize) {
        assert_eq!(player, 10);
        let last = self.calls.last().unwrap();
        assert_eq!((last.0, last.1), (EE_SCREENS_SEAX_UNIT_LOAD_MEDIA, self.pending[index]));
        self.queued.push(index);
        if index == 0 {
            self.pending.push(21);
        }
    }
    fn place_camera(&mut self, unit: usize, t: &GeTransformation) {
        assert!(self.camera.replace((self.calls.len(), unit, *t)).is_none());
    }
    fn snapshot_units(&mut self, x: i32, y: i32) -> Vec<u64> {
        assert_eq!((x, y), (3, 4));
        self.units.clone()
    }

    fn elevation_tool(&self) -> ElevationTool {
        self.tool
    }

    fn read_file(&mut self, spec: usize, buf: &mut [u8]) -> usize {
        let data = &mut self.input[spec - 1];
        let n = buf.len().min(data.len());
        buf[..n].copy_from_slice(&data[..n]);
        data.drain(..n);
        n
    }

    fn set_file(&mut self, spec: usize, file: &[u8]) {
        self.files.push((spec, file.to_vec()));
    }

    fn x(&mut self, op: u32, a: &mut SeaxArgs) -> isize {
        self.calls.push((op, a.p, a.q, [a.i[0], a.i[1], a.i[2], a.i[3], a.i[4]]));
        (self.answer)(op, a)
    }
}

fn identity() -> GeTransformation {
    GeTransformation::IDENTITY
}

#[test]
fn painting_stops_only_its_camera_between_the_follow_flags() {
    let camera = std::sync::Arc::new(ee_sim::world::camera_targets::CameraTargets::default());
    let other = ee_sim::world::camera_targets::CameraTargets::default();
    camera.set_following(true);
    other.set_following(true);
    let observed = camera.clone();
    let mut h = Rec::new(move |op, _| {
        assert_eq!(observed.following(), op == EE_SCREENS_SEAX_FOLLOW_529066);
        0
    });
    stop_following(&mut h, &camera);
    assert_eq!(h.ops(), [EE_SCREENS_SEAX_FOLLOW_529066, EE_SCREENS_SEAX_FOLLOW_529068]);
    assert!(!camera.following());
    assert!(other.following());
}

#[test]
fn sea_point_terrain_and_plant() {
    let mut h = Rec::new(|op, a| match op {
        EE_SCREENS_SEAX_MESH_VALID_POINT => isize::from(a.i[0] == 1),
        EE_SCREENS_SEAX_MESH_Z => {
            a.f[0] = 2.5;
            0
        }
        EE_SCREENS_SEAX_TERRAIN_AMBIENTS_ONLY => 1,
        EE_SCREENS_SEAX_TERRAIN_NUM_CLASSES => 4,
        EE_SCREENS_SEAX_TERRAIN_CHANCE => 30,
        EE_SCREENS_SEAX_PLANT_CAN_PLACE => 0,
        _ => 0,
    });
    let (mut i, mut f) = ([0i32; 6], [0f32; 5]);
    // an invalid point reads no height
    i[0] = 0;
    assert_eq!(sea(&mut h, EE_SCREENS_SEA_POINT, &mut i, &mut f), Some(0));
    assert_eq!(h.ops(), [EE_SCREENS_SEAX_MESH_VALID_POINT]);
    i[0] = 1;
    assert_eq!(sea(&mut h, EE_SCREENS_SEA_POINT, &mut i, &mut f), Some(1));
    assert_eq!(f[0], 2.5);
    h.calls.clear();
    i = [7, 0, 0, 0, 0, 0];
    assert_eq!(sea(&mut h, EE_SCREENS_SEA_TERRAIN, &mut i, &mut f), Some(30));
    assert_eq!(&i[..3], &[7, 1, 4]);
    h.calls.clear();
    // a refused place makes nothing
    i = [5, 6, 7, 0, 0, 0];
    sea(&mut h, EE_SCREENS_SEA_PLANT, &mut i, &mut f);
    assert_eq!(h.calls, [(EE_SCREENS_SEAX_PLANT_CAN_PLACE, 0, 0, [5, 6, 7, 0, 0])]);
    assert_eq!(sea(&mut h, EE_SCREENS_SEA_TILE, &mut i, &mut f), None);
}

#[test]
fn sea_elevation_mode_and_raise_through_the_longs() {
    let mut longs = [0i64; 4];
    let mut h = Rec::new(move |op, a| match op {
        EE_SCREENS_SEAX_LONG_SET => {
            longs[a.i[0] as usize] = i64::from(a.i[1]);
            0
        }
        EE_SCREENS_SEAX_RAISE => {
            assert_eq!((a.f, a.i[0]), ([1.0, 2.0, 3.0, 4.0], 1));
            longs = [longs[0] - 1, longs[1] + 1, longs[2] - 2, longs[3] + 2];
            0
        }
        EE_SCREENS_SEAX_LONG_GET => longs[a.i[0] as usize] as isize,
        _ => 0,
    });
    let (mut i, mut f) = ([10, 20, 30, 40, 1, 0], [1.0, 2.0, 3.0, 4.0, 0.0]);
    for (mode, tool) in ElevationTool::ALL.into_iter().enumerate() {
        h.tool = tool;
        assert_eq!(sea(&mut h, EE_SCREENS_SEA_ELEVATION_MODE, &mut i, &mut f), Some(mode as i32));
    }
    assert!(h.calls.is_empty());
    assert_eq!(sea(&mut h, EE_SCREENS_SEA_RAISE, &mut i, &mut f), Some(0));
    assert_eq!(&i[..4], &[9, 21, 28, 42]);
}

#[test]
fn tile_units_climb_to_the_first_part_and_reference_each() {
    // Only unit 11 is on a tile, so climb its parts to 13.
    let mut h = Rec::new(|op, a| match (op, a.p) {
        (EE_SCREENS_SEAX_UNIT_ON_TILE, 11) => 1,
        (EE_SCREENS_SEAX_UNIT_PREVIOUS_PART, 11) => 12,
        (EE_SCREENS_SEAX_UNIT_PREVIOUS_PART, 12) => 13,
        (EE_SCREENS_SEAX_UNIT_PATH_POINT, 21) => 1,
        _ => 0,
    });
    h.units = vec![11, 21];
    assert_eq!(tile_units(&mut h, 3, 4), [(13, false), (21, true)]);
    let refs: Vec<usize> = h.calls.iter().filter(|c| c.0 == EE_SCREENS_SEAX_UNIT_REFERENCE).map(|c| c.1).collect();
    assert_eq!(refs, [13, 21]);
    // off the map: nothing
    let mut none = Rec::new(|_, _| 0);
    assert!(tile_units(&mut none, 3, 4).is_empty());
    assert!(none.ops().is_empty());
}

#[test]
fn removal_empties_a_resource_first_and_releases_last() {
    let mut h = Rec::new(|op, _| isize::from(op == EE_SCREENS_SEAX_UNIT_RESOURCE));
    remove_unit(&mut h, 9);
    assert_eq!(
        h.ops(),
        [
            EE_SCREENS_SEAX_UNIT_RESOURCE,
            EE_SCREENS_SEAX_UNIT_EMPTY,
            EE_SCREENS_SEAX_UNIT_KILL,
            EE_SCREENS_SEAX_UNIT_PLAYER_KILL,
            EE_SCREENS_SEAX_UNIT_DEREFERENCE
        ]
    );
    let mut h = Rec::new(|_, _| 0);
    assert_eq!(seu(&mut h, EE_SCREENS_SEU_REMOVE_SIMPLE, 9, 0, 0.0), Some(0));
    assert_eq!(h.ops(), [EE_SCREENS_SEAX_UNIT_RESOURCE, EE_SCREENS_SEAX_UNIT_KILL, EE_SCREENS_SEAX_UNIT_PLAYER_KILL]);
}

#[test]
fn sew_pause_waits_with_both_locks_let_go() {
    let mut polls = 0;
    let mut h = Rec::new(move |op, _| {
        if op == EE_SCREENS_SEAX_GRAPHICS_PAUSED {
            polls += 1;
            return isize::from(polls == 3);
        }
        0
    });
    let (mut i, mut f) = ([0i32; 8], [0f32; 4]);
    assert_eq!(sew(&mut h, EE_SCREENS_SEW_OP_PAUSE, 0, &mut i, &mut f), Some(0));
    assert_eq!(
        h.ops(),
        [
            EE_SCREENS_SEAX_PAUSE_POST,
            EE_SCREENS_SEAX_WORLD_WRITE_UNLOCK,
            EE_SCREENS_SEAX_UI_UNLOCK,
            EE_SCREENS_SEAX_GRAPHICS_PAUSED,
            EE_SCREENS_SEAX_SLEEP,
            EE_SCREENS_SEAX_GRAPHICS_PAUSED,
            EE_SCREENS_SEAX_SLEEP,
            EE_SCREENS_SEAX_GRAPHICS_PAUSED,
            EE_SCREENS_SEAX_UI_LOCK,
            EE_SCREENS_SEAX_WORLD_WRITE_LOCK
        ]
    );
}

#[test]
fn sew_paint_quick_save_tech_fill_and_dimensions() {
    let mut h = Rec::new(|op, _| match op {
        EE_SCREENS_SEAX_PAINT_NEW => 55,
        EE_SCREENS_SEAX_LONG_GET => 160,
        _ => 0,
    });
    let (mut i, mut f) = ([3, 128, 0, 0, 0, 0, 0, 0], [0f32; 4]);
    sew(&mut h, EE_SCREENS_SEW_OP_POST_AMBIENT_PAINT, 0, &mut i, &mut f);
    assert_eq!(
        h.calls,
        [
            (EE_SCREENS_SEAX_PAINT_NEW, 0, 0, [3, 0, 127, 127, 0]),
            (EE_SCREENS_SEAX_POST_ACTION, 55, 0, [0; 5]),
            (EE_SCREENS_SEAX_DEREFERENCE_ACTION, 55, 0, [0; 5])
        ]
    );
    h.calls.clear();
    sew(&mut h, EE_SCREENS_SEW_OP_QUICK_SAVE, 77, &mut i, &mut f);
    assert_eq!(h.ops(), [EE_SCREENS_SEAX_POST_ACTION]);
    assert!(h.calls.iter().all(|c| c.1 == 77));
    h.calls.clear();
    let mut i = [0, 4, 9, 0, 0, 0, 0, 0];
    sew(&mut h, EE_SCREENS_SEW_OP_TECH_FILL, 0, &mut i, &mut f);
    assert_eq!(h.calls, [(EE_SCREENS_SEAX_TECH_FILL, 0, 0, [EE_SCREENS_SE_RB_UNIT_TYPES_OTHER_TECH_LIST, 4, 9, 0, 0])]);
    h.calls.clear();
    let mut i = [2, 0, 0, 0, 0, 0, 0, 0];
    sew(&mut h, EE_SCREENS_SEW_OP_MAP_DIMENSIONS, 0, &mut i, &mut f);
    assert_eq!(
        h.calls,
        [
            (EE_SCREENS_SEAX_OPTIONS_DIMENSIONS, 0, 0, [2, 0, 0, 0, 0]),
            (EE_SCREENS_SEAX_LONG_GET, 0, 0, [0; 5]),
            (EE_SCREENS_SEAX_LONG_GET, 0, 0, [1, 0, 0, 0, 0]),
        ]
    );
    assert_eq!(&i[..2], &[160, 160]);
    assert_eq!(sew(&mut h, EE_SCREENS_SEW_OP_POST, 0, &mut i, &mut f), None);
}

#[test]
fn sew_players_pending_units_and_ghosts() {
    // Queuing unit 20 appends unit 21, a built building, to player 1 (handle 10).
    let mut h = Rec::new(|op, a| match op {
        EE_SCREENS_SEAX_PLAYER => {
            if a.i[0] == 1 {
                10
            } else {
                0
            }
        }
        EE_SCREENS_SEAX_UNIT_BUILT_LAND_BUILDING => isize::from(a.p == 21),
        EE_SCREENS_SEAX_PLAYER_HUMAN => 1,
        EE_SCREENS_SEAX_PLAYER_START_EPOCH => 3,
        EE_SCREENS_SEAX_GHOST_COUNT => 2,
        EE_SCREENS_SEAX_GHOST => 40 + a.i[0] as isize,
        EE_SCREENS_SEAX_GHOST_CAN_PLACE => isize::from(a.p == 40),
        _ => 0,
    });
    let (mut i, mut f) = ([0i32; 8], [0f32; 4]);
    assert_eq!(sew(&mut h, EE_SCREENS_SEW_OP_PLAYER, 0, &mut i, &mut f), Some(0));
    i[0] = 1;
    assert_eq!(sew(&mut h, EE_SCREENS_SEW_OP_PLAYER, 0, &mut i, &mut f), Some(1));
    assert_eq!(&i[..4], &[1, 0, 1, 3]);
    h.calls.clear();
    h.pending.push(20);
    sew(&mut h, EE_SCREENS_SEW_OP_ADD_PENDING, 0, &mut i, &mut f);
    let buttons: Vec<_> = h.calls.iter().filter(|c| c.0 == EE_SCREENS_SEAX_PLAYER_LOAD_BUTTONS).collect();
    assert_eq!(buttons, [&(EE_SCREENS_SEAX_PLAYER_LOAD_BUTTONS, 10, 21, [0; 5])]);
    assert_eq!(h.pending_reads, [0, 1, 2]);
    assert_eq!(h.queued, [0, 1]);
    // the second ghost cannot be placed
    assert_eq!(sew(&mut h, EE_SCREENS_SEW_OP_GHOSTS_PLACEABLE, 0, &mut i, &mut f), Some(0));
}

#[test]
fn random_map_builds_the_players_and_reads_the_location() {
    let mut h = Rec::new(|op, a| {
        match op {
            EE_SCREENS_SEAX_POINT_X => a.f[0] = 1.0,
            EE_SCREENS_SEAX_POINT_Y => a.f[0] = 2.0,
            EE_SCREENS_SEAX_POINT_Z => a.f[0] = 3.0,
            _ => {}
        }
        0
    });
    assert_eq!(random_map(&mut h, &[2, 4], 1, 6, 3, 2), [1.0, 2.0, 3.0]);
    assert_eq!(
        h.calls,
        [
            (EE_SCREENS_SEAX_PLAYERS_CLEAR, 0, 0, [0; 5]),
            (EE_SCREENS_SEAX_PLAYERS_PUSH, 0, 0, [2, 0, 0, 0, 0]),
            (EE_SCREENS_SEAX_PLAYERS_PUSH, 0, 0, [4, 0, 0, 0, 0]),
            (EE_SCREENS_SEAX_POINT_ZERO, 0, 0, [0; 5]),
            (EE_SCREENS_SEAX_RANDOM_MAP, 0, 0, [1, 6, 3, 2, 0]),
            (EE_SCREENS_SEAX_POINT_X, 0, 0, [0; 5]),
            (EE_SCREENS_SEAX_POINT_Y, 0, 0, [0; 5]),
            (EE_SCREENS_SEAX_POINT_Z, 0, 0, [0; 5]),
        ]
    );
}

#[test]
fn scan_reads_two_longs_as_sscanf() {
    assert_eq!(scan_two(b"128 64\r\n"), (128, 64));
    assert_eq!(scan_two(b"  12\t-1"), (12, u32::MAX));
    assert_eq!(scan_two(b"7"), (7, 0));
    assert_eq!(scan_two(b"x 7"), (0, 0));
}

#[test]
fn elevation_reads_the_pair_and_frees_both_specs() {
    // map spec 1, info spec 2; the info file reads "2 3"; the map file reads 12 bytes
    let mut specs = 0;
    let mut h = Rec::new(move |op, _| {
        if op == EE_SCREENS_SEAX_SPEC_NEW {
            specs += 1;
            specs
        } else {
            0
        }
    });
    h.input = vec![vec![1, 0, 0, 1, 255, 255, 0, 128, 255, 127, 0, 0], b"2 3".to_vec()];
    let settings = crate::screens::editor_map::MapElevation {
        file: b"Coast\xe9".to_vec(),
        water_cutoff: 12,
        water_depth: -24,
        land_height: 35,
        land_cutoff: 8,
    };
    let e = elevation(&mut h, Some(settings)).unwrap();
    assert_eq!(h.files, [(1, b"Coast\xe9.dat".to_vec()), (2, b"Coast\xe9.txt".to_vec())]);
    assert_eq!((e.width, e.height, e.data.len()), (2, 3, 6));
    assert_eq!([e.water_cutoff, e.water_depth, e.land_height, e.land_cutoff], [12, -24, 35, 8]);
    assert_eq!(e.data, [1, 256, -1, i16::MIN, i16::MAX, 0]);
    let tail: Vec<_> = h.calls.iter().rev().take(4).map(|c| (c.0, c.1)).collect();
    assert_eq!(
        tail,
        [
            (EE_SCREENS_SEAX_SPEC_DELETE, 1),
            (EE_SCREENS_SEAX_SPEC_DELETE, 2),
            (EE_SCREENS_SEAX_SPEC_CLOSE, 1),
            (EE_SCREENS_SEAX_SPEC_CLOSE, 2)
        ]
    );
    // nothing picked: nothing made
    let mut none = Rec::new(|_, _| 0);
    assert!(elevation(&mut none, None).is_none());
    assert!(none.ops().is_empty());
    assert!(none.files.is_empty());
}

#[test]
fn sep_ghost_flags_and_transformation() {
    let mut h = Rec::new(|op, a| match op {
        EE_SCREENS_SEAX_GHOST_COUNT => 1,
        EE_SCREENS_SEAX_GHOST => 30,
        EE_SCREENS_SEAX_GHOST_TYPE => EE_SCREENS_SEAX_TYPE_AIRPORT as isize,
        EE_SCREENS_SEAX_CLASS => 31,
        EE_SCREENS_SEAX_CLASS_FLIES => 1,
        EE_SCREENS_SEAX_CLASS_CRUISE => {
            a.f[0] = 9.0;
            0
        }
        EE_SCREENS_SEAX_GHOST_TILE_X => 5,
        EE_SCREENS_SEAX_GHOST_TILE_Y => 6,
        EE_SCREENS_SEAX_GHOST_CLASS_TILE_SIZE => 3,
        EE_SCREENS_SEAX_GHOST_ANIMATION => 2,
        EE_SCREENS_SEAX_GHOST_TRANSFORMATION => {
            a.t.m[0][3] = 42.0;
            0
        }
        EE_SCREENS_SEAX_GHOST_CAN_PLACE => 1,
        _ => 0,
    });
    let (mut t, mut i, mut f) = (identity(), [0i32; 8], [0f32; 4]);
    assert_eq!(sep(&mut h, EE_SCREENS_SEP_GHOST, &mut t, &mut i, &mut f), Some(1));
    assert_eq!(
        &i[..7],
        &[
            0,
            EE_SCREENS_SEAX_TYPE_AIRPORT,
            5,
            6,
            3,
            2,
            EE_SCREENS_SEP_F_CLASS | EE_SCREENS_SEP_F_FLIES | EE_SCREENS_SEP_F_AIRPORT
        ]
    );
    assert_eq!((f[0], t.m[0][3]), (9.0, 42.0));
    // no such ghost
    i[0] = 1;
    assert_eq!(sep(&mut h, EE_SCREENS_SEP_GHOST, &mut t, &mut i, &mut f), Some(0));
    i[0] = -1;
    assert_eq!(sep(&mut h, EE_SCREENS_SEP_GHOST, &mut t, &mut i, &mut f), Some(0));
}

#[test]
fn sep_board_stops_at_the_first_failed_test() {
    let mut h = Rec::new(|op, _| match op {
        EE_SCREENS_SEAX_SEP_UNIT => 10,
        EE_SCREENS_SEAX_UNIT_COMPLEX => 11,
        EE_SCREENS_SEAX_CLASS => 12,
        EE_SCREENS_SEAX_PLAYER => 13,
        EE_SCREENS_SEAX_COMPLEX_PLAYER_IS => 1,
        EE_SCREENS_SEAX_UNIT_TRANSPORTS => 0,
        _ => 1,
    });
    let (mut t, mut i, mut f) = (identity(), [1, 2, 3, 0, 0, 0, 0, 0], [0f32; 4]);
    assert_eq!(sep(&mut h, EE_SCREENS_SEP_BOARD, &mut t, &mut i, &mut f), Some(0));
    assert_eq!(*h.ops().last().unwrap(), EE_SCREENS_SEAX_UNIT_TRANSPORTS);
    let mut h = Rec::new(|op, _| match op {
        EE_SCREENS_SEAX_SEP_UNIT => 10,
        EE_SCREENS_SEAX_UNIT_COMPLEX => 11,
        EE_SCREENS_SEAX_COMPLEX_ID => 77,
        _ => 1,
    });
    i[1] = -1;
    assert_eq!(sep(&mut h, EE_SCREENS_SEP_BOARD, &mut t, &mut i, &mut f), Some(1));
    assert_eq!(i[4], 77);
    assert!(h.ops().contains(&EE_SCREENS_SEAX_UNIT_PLAYER));
}

#[test]
fn sep_create_into_a_transport_and_a_camera_object() {
    let mut h = Rec::new(|op, _| match op {
        EE_SCREENS_SEAX_CLASS => 1,
        EE_SCREENS_SEAX_PLAYER => 2,
        EE_SCREENS_SEAX_SEP_COMPLEX => 3,
        EE_SCREENS_SEAX_CLASS_TYPE => 10,
        EE_SCREENS_SEAX_CREATE_AT => 4,
        EE_SCREENS_SEAX_UNIT_ON_TILE => 0,
        _ => 0,
    });
    let (mut t, mut i, mut f) = (identity(), [0, 10, 0, 9, 0, 0, 0, 0], [0f32; 4]);
    sep(&mut h, EE_SCREENS_SEP_CREATE, &mut t, &mut i, &mut f);
    assert_eq!((t.m[0][3], t.m[1][3]), (-10000.0, -10000.0));
    let tail: Vec<_> = h.ops().into_iter().skip_while(|&o| o != EE_SCREENS_SEAX_PLAYER_ADD_PENDING).collect();
    assert_eq!(
        tail,
        [
            EE_SCREENS_SEAX_PLAYER_ADD_PENDING,
            EE_SCREENS_SEAX_COMPLEX_LOAD_UNIT,
            EE_SCREENS_SEAX_COMPLEX_EDITOR_SELECTED,
            EE_SCREENS_SEAX_EDITOR_SELECT_COMPLEX,
            EE_SCREENS_SEAX_EDITOR_UPDATE_SELECTION,
            EE_SCREENS_SEAX_COMPLEX_DEREFERENCE
        ]
    );
    let mut h = Rec::new(|op, _| match op {
        EE_SCREENS_SEAX_CLASS_TYPE => EE_SCREENS_SEAX_TYPE_CAMERA_OBJECT as isize,
        EE_SCREENS_SEAX_CREATE_AT_WORLD => 4,
        EE_SCREENS_SEAX_UNIT_ON_TILE => 1,
        EE_SCREENS_SEAX_UNIT_POWERED => 1,
        _ => 0,
    });
    let (mut t, mut i) = (identity(), [0, 10, 0, -1, 0, 0, 0, 0]);
    sep(&mut h, EE_SCREENS_SEP_CREATE, &mut t, &mut i, &mut f);
    assert_eq!(t, identity());
    let ops = h.ops();
    assert!(!ops.contains(&EE_SCREENS_SEAX_SEP_COMPLEX));
    let at = ops.iter().position(|&o| o == EE_SCREENS_SEAX_CREATE_AT_WORLD).unwrap();
    assert_eq!(h.camera, Some((at + 3, 4, identity())));
    assert_eq!(
        &ops[at..],
        &[
            EE_SCREENS_SEAX_CREATE_AT_WORLD,
            EE_SCREENS_SEAX_UNIT_CLOAKABLE,
            EE_SCREENS_SEAX_UNIT_CLOAKED,
            EE_SCREENS_SEAX_PLAYER_UNLOAD_MEDIA,
            EE_SCREENS_SEAX_UNIT_ON_TILE,
            EE_SCREENS_SEAX_CLASS_LAND_BUILDING,
            EE_SCREENS_SEAX_UNIT_ON_TILE,
            EE_SCREENS_SEAX_UNIT_POWERED,
            EE_SCREENS_SEAX_UNIT_SET_POWER
        ]
    );
}

#[test]
fn parts_of_a_simple_and_a_complex_unit() {
    let mut h = Rec::new(|op, a| match (op, a.p) {
        (EE_SCREENS_SEAX_SEP_UNIT, _) => 10,
        (EE_SCREENS_SEAX_UNIT_COMPLEX, _) => 20,
        (EE_SCREENS_SEAX_COMPLEX_NEXT, 20) => 21,
        (EE_SCREENS_SEAX_COMPLEX_NEXT, 21) => 22,
        (EE_SCREENS_SEAX_COMPLEX_ID, p) => p as isize + 100,
        _ => 0,
    });
    let mut out = [0i32; 8];
    assert_eq!(parts(&mut h, 5, &mut []), 0);
    assert!(h.ops().is_empty(), "no part may be referenced without room for its id");
    assert_eq!(parts(&mut h, 5, &mut out[..2]), 2);
    assert_eq!(h.ops().iter().filter(|&&op| op == EE_SCREENS_SEAX_COMPLEX_REFERENCE).count(), 2);
    assert_eq!(&out[..2], &[120, 121]);
    assert_eq!(parts(&mut h, -1, &mut out[..2]), 0);
    let mut h = Rec::new(|op, _| match op {
        EE_SCREENS_SEAX_SEP_UNIT => 10,
        EE_SCREENS_SEAX_UNIT_ID => 7,
        _ => 0,
    });
    assert_eq!(parts(&mut h, 5, &mut out), 1);
    assert_eq!(
        h.ops(),
        [
            EE_SCREENS_SEAX_SEP_UNIT,
            EE_SCREENS_SEAX_UNIT_COMPLEX,
            EE_SCREENS_SEAX_UNIT_REFERENCE,
            EE_SCREENS_SEAX_UNIT_ID
        ]
    );
}

#[test]
fn sep_unit_flags_airport_facing_and_move() {
    let mut h = Rec::new(|op, a| match (op, a.p) {
        (EE_SCREENS_SEAX_SEP_UNIT, _) => 10,
        (EE_SCREENS_SEAX_UNIT_CLASS, _) => 11,
        (EE_SCREENS_SEAX_CLASS_PITCHES, _) => 1,
        (EE_SCREENS_SEAX_UNIT_COMPLEX, _) => 12,
        (EE_SCREENS_SEAX_COMPLEX_CLASS, _) => 13,
        (EE_SCREENS_SEAX_CLASS_TYPE, _) => EE_SCREENS_SEAX_TYPE_AIRPORT as isize,
        (EE_SCREENS_SEAX_CLASS_LAND_BUILDING, _) => 1,
        (EE_SCREENS_SEAX_FACING_QUARTER, _) => 2,
        (EE_SCREENS_SEAX_FACING, 12) => 1,
        (EE_SCREENS_SEAX_FACING, _) => 2,
        (EE_SCREENS_SEAX_COMPLEX_NEXT, 12) => 14,
        (EE_SCREENS_SEAX_LEVEL_GROUND, _) => {
            a.f[0] += 1.0;
            0
        }
        _ => 0,
    });
    let (mut t, mut i, mut f) = (identity(), [0i32; 8], [0f32; 4]);
    assert_eq!(
        sep(&mut h, EE_SCREENS_SEP_UNIT, &mut t, &mut i, &mut f),
        Some(
            EE_SCREENS_SEP_U_EXISTS
                | EE_SCREENS_SEP_U_PITCHES
                | EE_SCREENS_SEP_U_COMPLEX
                | EE_SCREENS_SEP_U_AIRPORT
                | EE_SCREENS_SEP_U_BUILDING
        )
    );
    h.calls.clear();
    sep(&mut h, EE_SCREENS_SEP_AIRPORT, &mut t, &mut i, &mut f);
    let sets: Vec<_> = h.calls.iter().filter(|c| c.0 == EE_SCREENS_SEAX_SET_FACING).map(|c| (c.1, c.3[0])).collect();
    // the airport turned to its quarter (2); the part (14) to the airport's facing as the host reads it (this host
    // keeps every facing)
    assert_eq!(sets, [(12, 2), (14, 1)]);
    assert_eq!(f[0], 1.0);
    h.calls.clear();
    i = [0, 4, 5, 0, 0, 0, 0, 0];
    sep(&mut h, EE_SCREENS_SEP_MOVE_TO, &mut t, &mut i, &mut f);
    assert_eq!(*h.calls.last().unwrap(), (EE_SCREENS_SEAX_COMPLEX_MOVE_TO, 12, 0, [4, 5, 0, 0, 0]));
}

#[test]
fn seu_rotation_kill_and_unload() {
    let mut h = Rec::new(|op, a| match op {
        EE_SCREENS_SEAX_T_YPR => {
            assert_eq!(a.f[0], 1.5);
            0
        }
        _ => 0,
    });
    seu(&mut h, EE_SCREENS_SEU_ROTATE, 8, 0, 1.5);
    assert_eq!(h.ops(), [EE_SCREENS_SEAX_T_FROM_LOCATION, EE_SCREENS_SEAX_T_YPR, EE_SCREENS_SEAX_T_APPLY]);
    h.calls.clear();
    seu(&mut h, EE_SCREENS_SEU_KILL_PART, 8, 9, 0.0);
    assert_eq!(
        h.calls,
        [(EE_SCREENS_SEAX_COMPLEX_KILL, 8, 0, [0; 5]), (EE_SCREENS_SEAX_PLAYER_KILL_COMPLEX, 9, 8, [0; 5])]
    );
    h.calls.clear();
    seu(&mut h, EE_SCREENS_SEU_UNLOAD, 8, 3, 0.0);
    assert_eq!(h.calls, [(EE_SCREENS_SEAX_COMPLEX_UNLOAD, 8, 3, [0; 5])]);
    h.calls.clear();
    seu(&mut h, EE_SCREENS_SEU_LEAVE_AIR_TRAFFIC, 8, 0, 0.0);
    assert_eq!(h.ops(), [EE_SCREENS_SEAX_COMPLEX_ATC_AIRPORT]);
    assert_eq!(seu(&mut h, EE_SCREENS_SEU_SELECT, 8, 0, 0.0), None);
}

/// A C++ enumerator's value (`NAME = value,`) in the header `path` (from the repository's root).
fn cpp_enumerator(path: &str, name: &str) -> i64 {
    let path = format!("{}/../../{path}", env!("CARGO_MANIFEST_DIR"));
    let text = std::fs::read(&path).unwrap_or_else(|e| panic!("{path}: {e}"));
    for line in String::from_utf8_lossy(&text).lines() {
        if let [n, "=", v, ..] = line.split_whitespace().collect::<Vec<_>>().as_slice() {
            if *n == name {
                let v = v.trim_end_matches(',');
                return match v.strip_prefix("0x") {
                    Some(h) => i64::from_str_radix(h, 16).unwrap(),
                    None => v.parse().unwrap(),
                };
            }
        }
    }
    panic!("{name} not in {path}")
}

#[test]
fn the_message_ids_and_unit_types_equal_the_cpp_enumerators() {
    // (once EESEARust.cpp's static_asserts)
    use crate::screens::editor_actions::*;
    let m = |n| cpp_enumerator("crates/ee_sim/src/message_ids.rs", n);
    assert_eq!(m("kMessageSelectUnit"), EE_SCREENS_SEU_MSG_SELECT_UNIT as i64);
    assert_eq!(m("kMessageAddUnitToSelectedGroup"), EE_SCREENS_SEU_MSG_ADD_UNIT as i64);
    assert_eq!(m("kMessageAlwaysAddUnitToSelectedGroup"), EE_SCREENS_SEU_MSG_ALWAYS_ADD_UNIT as i64);
    assert_eq!(m("kMessageUnselectAllUnits"), EE_SCREENS_SEU_MSG_UNSELECT_ALL as i64);
    assert_eq!(m("kMessageSelectUnits"), EE_SCREENS_SEU_MSG_SELECT_UNITS as i64);
    assert_eq!(m("kMessageAddUnitsToSelectedGroup"), EE_SCREENS_SEU_MSG_ADD_UNITS as i64);
    assert_eq!(m("kMessageAddAndRemoveUnitsFromSelectedGroup"), EE_SCREENS_SEU_MSG_ADD_REMOVE_UNITS as i64);
    let u = |n| cpp_enumerator("crates/ee_sim/src/unit_ids.rs", n);
    assert_eq!(u("kUnitTypeAirport"), i64::from(EE_SCREENS_SEAX_TYPE_AIRPORT));
    assert_eq!(u("kUnitTypeGranary"), i64::from(EE_SCREENS_SEAX_TYPE_GRANARY));
    assert_eq!(u("kUnitTypeGranaryImproved"), i64::from(EE_SCREENS_SEAX_TYPE_GRANARY_IMPROVED));
    assert_eq!(u("kUnitTypeCameraObject"), i64::from(EE_SCREENS_SEAX_TYPE_CAMERA_OBJECT));
}

#[test]
fn transform_statement_round_trips_each_row() {
    let mut transform = GeTransformation { m: std::array::from_fn(|r| std::array::from_fn(|c| (r * 4 + c) as f32)) };
    let original = transform;
    let mut host = Rec::new(move |_, a| {
        assert_eq!(a.t, original);
        a.t.m[3][2] = 82.0;
        15
    });
    assert_eq!(ct(&mut host, EE_SCREENS_SEAX_GHOST_TRANSFORMATION, 0, &mut transform, &[]), 15);
    let mut expected = original;
    expected.m[3][2] = 82.0;
    assert_eq!(transform, expected);
}

#[test]
fn preparing_a_quick_save_overrides_load_flags_but_keeps_the_payload() {
    let mut fields = crate::screens::game_actions::EeScreensGaFields::zeroed(42);
    fields.mIsLoad = true;
    fields.mWriteToFile = false;
    fields.mX = 23;
    prepare_quick_save(&mut fields);
    assert!(!fields.mIsLoad);
    assert!(fields.mWriteToFile);
    assert_eq!((fields.mKind, fields.mX), (42, 23));
}

#[test]
fn record_statements_read_and_store_the_objects_records() {
    let mut unit = ee_sim::world::unit::Unit::new(true);
    let mut class = ee_sim::world::UnitClass::new();
    class.fields.mUnitType = 77;
    class.fields.mPitchesWithTerrain = true;
    class.fields.mTileSize = 3;
    unit.rts.mUnitID = 0xffff_fffe;
    assert_eq!(class_member(EE_SCREENS_SEAX_CLASS_TYPE, &class), Some(77));
    assert_eq!(class_member(EE_SCREENS_SEAX_GHOST_TYPE, &class), Some(77));
    assert_eq!(class_member(EE_SCREENS_SEAX_GHOST_CLASS_TILE_SIZE, &class), Some(3));
    assert_eq!(class_member(EE_SCREENS_SEAX_CLASS_PITCHES, &class), Some(1));
    assert_eq!(unit_member(EE_SCREENS_SEAX_UNIT_ID, &unit), Some(-2));
    set_facing(&mut unit, 5);
    assert_eq!(unit_member(EE_SCREENS_SEAX_FACING, &unit), Some(5));
    assert_eq!(unit_member(EE_SCREENS_SEAX_POST_ACTION, &unit), None);
}

#[test]
fn elevation_rejects_truncated_and_overflowing_sizes_and_decodes_across_reads() {
    let mut host = Rec::new(|_, _| 0);
    assert!(read_heights(&mut host, 1, u32::MAX, 2).is_none());
    assert!(read_heights(&mut host, 1, 0, 42).is_none());
    host.input = vec![vec![1, 2, 3]];
    assert!(read_heights(&mut host, 1, 2, 1).is_none());
    let mut data = vec![0; 8192];
    data.extend_from_slice(&(-234i16).to_le_bytes());
    host.input = vec![data];
    let heights = read_heights(&mut host, 1, 4097, 1).unwrap();
    assert_eq!(heights.len(), 4097);
    assert_eq!(heights.last(), Some(&-234));
}

#[test]
fn tile_height_uses_coordinates_and_keeps_the_output_on_miss() {
    let mut h = Rec::new(|op, a| {
        assert_eq!((op, a.p), (EE_SCREENS_SEAX_TILE_HEIGHT, 0));
        a.f[0] = 6.25;
        isize::from(a.i[..2] == [4, 7])
    });
    let mut i = [4, -1, 0, 0, 0, 0, 0, 0];
    let mut f = [2.0; 4];
    assert_eq!(sep(&mut h, EE_SCREENS_SEP_TILE_HEIGHT, &mut identity(), &mut i, &mut f), Some(0));
    assert_eq!(f[0], 2.0);
    i[1] = 7;
    assert_eq!(sep(&mut h, EE_SCREENS_SEP_TILE_HEIGHT, &mut identity(), &mut i, &mut f), Some(1));
    assert_eq!(f[0], 6.25);
}
