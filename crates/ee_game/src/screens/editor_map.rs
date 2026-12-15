//! Scenario editor map controls. The graphical editor and simulation share the draft, row layout,
//! and table IDs. Only creation and table discovery cross into the world.

mod draft;
mod rows;
pub(crate) use draft::MapDraft;
pub(crate) use rows::{MapKind, MapRow};

use crate::screens::editor_form::SharedEditorModel;
use crate::screens::editor_players::SeplHost;

// ---- the shared maker's additions (`SeplMake`, `ee_screenscpp_sepl`)

// ---- the tab's host (`ee_screenscpp_semp`)

/// -> the terrain tables' count (`EETerrainTable::GetNumTables`) / whether table i0 is one of the editor's (not
/// NULL, `mIsInEditor`), its id into i1 and its name string into i2.
pub const EE_SCREENS_SEMP_OP_TERRAIN_COUNT: u32 = 500;
pub const EE_SCREENS_SEMP_OP_TERRAIN: u32 = 501;
/// The blank map action (width i0, height i1, terrain id i2) / the random map action (size i0, style i1) made.
pub const EE_SCREENS_SEMP_OP_BLANK_MAP: u32 = 511;
pub const EE_SCREENS_SEMP_OP_RANDOM_MAP: u32 = 512;
/// -> a new seed (`URandomIntegers` seeded with the time, 0..1000000) given to the user interface / the user
/// interface's seed set to i0.
pub const EE_SCREENS_SEMP_OP_SEED_DRAW: u32 = 513;
pub const EE_SCREENS_SEMP_OP_SEED_SET: u32 = 514;
// the language's strings (`ee/EEStringIDs.h`; a unit test reads them)
const IDS_MAP_WIDTH: u32 = 20013;
const IDS_SE_MAP_MAP_HEIGHT: u32 = 20001;
const IDS_DEFAULT_TERRAIN: u32 = 20008;
const IDS_SE_MAP_MAP_TYPE: u32 = 20002;
const IDS_BLANK: u32 = 20005;
const IDS_RANDOM: u32 = 20006;
const IDS_SEED: u32 = 20007;
const IDS_INGAME_MAP_SIZE: u32 = 30613;
const IDS_ELEVATION_FILE: u32 = 30482;
const IDS_WATER_DEPTH: u32 = 30484;
const IDS_WATER_CUTOFF: u32 = 30483;
const IDS_LAND_HEIGHT: u32 = 30485;
const IDS_LAND_CUTOFF: u32 = 30486;
const IDS_THIS_IS_MAXIMUM_DEPTH_THAT_WATER: u32 = 11010;
const IDS_THIS_IS_DEPTH_IN_METERS: u32 = 11007;
const IDS_THIS_IS_MAXIMUM_HEIGHT_THAT_LAND: u32 = 11008;
const IDS_THIS_IS_HEIGHT_IN_METERS: u32 = 11009;

// the controls' ids (`kSEMap*`)
const ID_CREATE_MAP: u32 = 0x65;
const ID_DEFAULT_TERRAIN_LABEL: u32 = 0x64;
const ID_WIDTH_LABEL: u32 = 0x66;
const ID_HEIGHT_LABEL: u32 = 0x67;
const ID_MAP_STYLE_LABEL: u32 = 0x68;
const ID_DEFAULT_TERRAIN: u32 = 0x69;
const ID_MAP_STYLE: u32 = 0x6a;
const ID_WIDTH: u32 = 0x6b;
const ID_HEIGHT: u32 = 0x6c;
const ID_SEED_RADIO: u32 = 0x6d;
const ID_BLANK_RADIO: u32 = 0x6e;
const ID_RANDOM_RADIO: u32 = 0x6f;
const ID_SEED_EDIT: u32 = 0x70;
const ID_SEED_LABEL: u32 = 0x71;
const ID_RANDOM_SIZE: u32 = 0x72;
const ID_RANDOM_SIZE_LABEL: u32 = 0x73;
const ID_ELEVATION_FILE_LABEL: u32 = 0x74;
const ID_ELEVATION_FILE: u32 = 0x75;
const ID_LAND_CUTOFF_LABEL: u32 = 0x76;
const ID_LAND_HEIGHT_LABEL: u32 = 0x77;
const ID_LAND_CUTOFF: u32 = 0x78;
const ID_LAND_HEIGHT: u32 = 0x79;
const ID_WATER_CUTOFF_LABEL: u32 = 0x7a;
const ID_WATER_DEPTH_LABEL: u32 = 0x7b;
const ID_WATER_DEPTH: u32 = 0x7c;
const ID_WATER_CUTOFF: u32 = 0x7d;

/// The map sizes the width and height combo boxes offer (0x4c4f40).
pub const MAP_SIZES: [i32; 25] = [
    15, 25, 50, 60, 70, 75, 80, 90, 100, 125, 130, 135, 140, 145, 150, 155, 160, 165, 175, 200, 225, 250, 300, 350, 400,
];

/// `UIRBMap::HideControls`' controls, in its order.
#[cfg(test)]
const MODE_CONTROLS: [u32; 22] = [
    ID_DEFAULT_TERRAIN_LABEL,
    ID_DEFAULT_TERRAIN,
    ID_MAP_STYLE_LABEL,
    ID_MAP_STYLE,
    ID_SEED_LABEL,
    ID_SEED_EDIT,
    ID_WIDTH,
    ID_HEIGHT,
    ID_WIDTH_LABEL,
    ID_HEIGHT_LABEL,
    ID_RANDOM_SIZE,
    ID_RANDOM_SIZE_LABEL,
    ID_ELEVATION_FILE,
    ID_ELEVATION_FILE_LABEL,
    ID_WATER_CUTOFF_LABEL,
    ID_WATER_DEPTH_LABEL,
    ID_LAND_CUTOFF_LABEL,
    ID_LAND_HEIGHT_LABEL,
    ID_LAND_CUTOFF,
    ID_LAND_HEIGHT,
    ID_WATER_DEPTH,
    ID_WATER_CUTOFF,
];

/// The map creation policy selected by the map tab's radio group.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MapMode {
    #[default]
    Blank,
    Random,
    Seeded,
}

impl MapMode {
    pub const ALL: [Self; 3] = [Self::Blank, Self::Random, Self::Seeded];

    pub const fn radio_control(self) -> u32 {
        match self {
            Self::Blank => ID_BLANK_RADIO,
            Self::Random => ID_RANDOM_RADIO,
            Self::Seeded => ID_SEED_RADIO,
        }
    }

    /// Compatibility for hosts that expose only the individual radio buttons.
    pub(crate) fn from_checked(mut checked: impl FnMut(u32) -> bool) -> Self {
        if checked(ID_RANDOM_RADIO) {
            Self::Random
        } else if checked(ID_SEED_RADIO) {
            Self::Seeded
        } else {
            Self::Blank
        }
    }

    /// HideControls (zero) must leave the selection intact.
    pub(crate) fn from_radio(id: u32) -> Option<Self> {
        match id {
            ID_BLANK_RADIO => Some(Self::Blank),
            ID_RANDOM_RADIO => Some(Self::Random),
            ID_SEED_RADIO => Some(Self::Seeded),
            _ => None,
        }
    }
}

/// What a kind radio button's `Check` shows, in its order (the blank kind then runs the elevation file's event).
pub fn kind_controls(id: u32) -> &'static [u32] {
    match MapMode::from_radio(id) {
        Some(MapMode::Random) => {
            &[ID_MAP_STYLE_LABEL, ID_MAP_STYLE, ID_SEED_LABEL, ID_RANDOM_SIZE, ID_RANDOM_SIZE_LABEL]
        }
        Some(MapMode::Blank) => &[
            ID_DEFAULT_TERRAIN_LABEL,
            ID_DEFAULT_TERRAIN,
            ID_WIDTH,
            ID_HEIGHT,
            ID_WIDTH_LABEL,
            ID_HEIGHT_LABEL,
            ID_ELEVATION_FILE,
            ID_ELEVATION_FILE_LABEL,
        ],
        Some(MapMode::Seeded) => {
            &[ID_MAP_STYLE_LABEL, ID_MAP_STYLE, ID_SEED_EDIT, ID_RANDOM_SIZE, ID_RANDOM_SIZE_LABEL]
        }
        None => &[],
    }
}

fn call<H: SeplHost + ?Sized>(
    h: &mut H,
    op: u32,
    p: [usize; 3],
    i: [i32; 4],
    f: [f32; 4],
) -> (i32, [i32; 4], [f32; 4]) {
    let (mut i, mut f) = (i, f);
    let r = h.op(op, p, &mut i, &mut f);
    (r, i, f)
}

fn op<H: SeplHost + ?Sized>(h: &mut H, op: u32, p0: usize, a: i32, b: i32) -> i32 {
    call(h, op, [p0, 0, 0], [a, b, 0, 0], [0.0; 4]).0
}

/// One blank-map elevation import. The base name is in the game's encoding, without an extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MapElevation {
    pub file: Vec<u8>,
    pub water_cutoff: i32,
    pub water_depth: i32,
    pub land_height: i32,
    pub land_cutoff: i32,
}

/// Table IDs for the rows of the map draft's terrain picker.
#[derive(Clone)]
pub struct MapTab {
    pub(super) model: SharedEditorModel,
    pub terrains: Vec<i32>,
}

impl MapTab {
    pub(crate) fn from_tables<H: SeplHost + ?Sized>(h: &mut H, model: SharedEditorModel) -> Self {
        let mut t = MapTab { model, terrains: Vec::new() };
        let mut names = Vec::new();
        let n = op(h, EE_SCREENS_SEMP_OP_TERRAIN_COUNT, 0, 0, 0);
        for k in 0..n.max(0) {
            let (ok, i, _) = call(h, EE_SCREENS_SEMP_OP_TERRAIN, [0; 3], [k, 0, 0, 0], [0.0; 4]);
            if ok != 0 {
                t.terrains.push(i[1]);
                names.push(i[2] as u32);
            }
        }
        t.model.lock().map_mut().terrain_names = names;
        t
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strings_match_the_language_header() {
        let value = |name: &str| -> u32 { ee_base::string_ids::by_name(name).unwrap_or_else(|| panic!("{name}")) };
        for (name, v) in [
            ("IDS_MAP_WIDTH", IDS_MAP_WIDTH),
            ("IDS_SE_MAP_MAP_HEIGHT", IDS_SE_MAP_MAP_HEIGHT),
            ("IDS_DEFAULT_TERRAIN", IDS_DEFAULT_TERRAIN),
            ("IDS_SE_MAP_MAP_TYPE", IDS_SE_MAP_MAP_TYPE),
            ("IDS_BLANK", IDS_BLANK),
            ("IDS_RANDOM", IDS_RANDOM),
            ("IDS_SEED", IDS_SEED),
            ("IDS_INGAME_MAP_SIZE", IDS_INGAME_MAP_SIZE),
            ("IDS_ELEVATION_FILE", IDS_ELEVATION_FILE),
            ("IDS_WATER_DEPTH", IDS_WATER_DEPTH),
            ("IDS_WATER_CUTOFF", IDS_WATER_CUTOFF),
            ("IDS_LAND_HEIGHT", IDS_LAND_HEIGHT),
            ("IDS_LAND_CUTOFF", IDS_LAND_CUTOFF),
            ("IDS_THIS_IS_MAXIMUM_DEPTH_THAT_WATER", IDS_THIS_IS_MAXIMUM_DEPTH_THAT_WATER),
            ("IDS_THIS_IS_DEPTH_IN_METERS", IDS_THIS_IS_DEPTH_IN_METERS),
            ("IDS_THIS_IS_MAXIMUM_HEIGHT_THAT_LAND", IDS_THIS_IS_MAXIMUM_HEIGHT_THAT_LAND),
            ("IDS_THIS_IS_HEIGHT_IN_METERS", IDS_THIS_IS_HEIGHT_IN_METERS),
        ] {
            assert_eq!(value(name), v, "{name}");
        }
    }

    #[test]
    fn kinds_show_their_controls() {
        assert_eq!(kind_controls(ID_RANDOM_RADIO).len(), 5);
        assert!(kind_controls(ID_BLANK_RADIO).contains(&ID_ELEVATION_FILE));
        assert!(kind_controls(ID_SEED_RADIO).contains(&ID_SEED_EDIT));
        assert!(!kind_controls(ID_RANDOM_RADIO).contains(&ID_SEED_EDIT));
        assert!(kind_controls(0).is_empty());
        // every control a kind shows is one HideControls hides
        for id in [ID_RANDOM_RADIO, ID_BLANK_RADIO, ID_SEED_RADIO] {
            assert!(kind_controls(id).iter().all(|c| MODE_CONTROLS.contains(c)));
        }
    }

    #[derive(Default)]
    struct Rec {
        ops: Vec<(u32, usize, [i32; 4])>,

        values: std::collections::BTreeMap<usize, i32>,
    }

    impl SeplHost for Rec {
        fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
            match op {
                EE_SCREENS_SEMP_OP_TERRAIN_COUNT => return 3,
                EE_SCREENS_SEMP_OP_TERRAIN => {
                    i[1] = 100 + i[0];
                    i[2] = 7;
                    return (i[0] != 1) as i32;
                }
                _ => {}
            }
            self.ops.push((op, p[0], *i));
            self.values.get(&p[0]).copied().unwrap_or_default()
        }
    }

    #[test]
    fn mode_controls_match_the_scripted_editor() {
        let golden =
            std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/../../tools/sim_editor/expected.txt"))
                .unwrap();
        assert_eq!(MapMode::from_radio(0), None);
        for (step, radio, mode) in [
            (1375, ID_BLANK_RADIO, MapMode::Blank),
            (1377, ID_RANDOM_RADIO, MapMode::Random),
            (1379, ID_SEED_RADIO, MapMode::Seeded),
        ] {
            assert_eq!(MapMode::from_radio(radio), Some(mode));
            assert_eq!(mode.radio_control(), radio);
            let start = format!("step {step} form 0 999 1");
            let rows = golden
                .lines()
                .skip_while(|line| *line != start)
                .skip(1)
                .take_while(|line| line.starts_with("  c"))
                .collect::<Vec<_>>();
            assert_eq!(rows.len(), MapRow::ALL.len());
            for (i, line) in rows.iter().enumerate() {
                let index = 12 + i as u32;
                let descriptor = MapRow::at(12, index).unwrap();
                assert!(line.contains(&format!(" id={:#x} ix={index} ", descriptor.id)));
                assert!(line.contains(&format!(" h={} ", descriptor.help_id())));
                assert_eq!(line.contains(" m=1 "), descriptor.visible(&MapDraft::default(), mode));
            }
            let row = |id: u32| rows.iter().find(|row| row.contains(&format!(" id={id:#x} "))).unwrap();
            for id in MODE_CONTROLS {
                assert_eq!(row(id).contains(" m=1 "), kind_controls(radio).contains(&id), "{mode:?} {id:#x}");
            }
            for id in [ID_BLANK_RADIO, ID_RANDOM_RADIO, ID_SEED_RADIO] {
                assert_eq!(row(id).contains(" k=1 "), MapMode::from_radio(id) == Some(mode));
            }
        }
    }

    #[test]
    fn draft_creation_uses_only_world_actions_and_keeps_the_request_stable() {
        let mut h = Rec::default();
        let tab = MapTab::from_tables(&mut h, SharedEditorModel::default());

        assert_eq!(tab.terrains, [100, 102]);

        {
            let mut model = tab.model.lock();
            let draft = model.map_mut();
            draft.refresh_files(vec![b"ridge.dat".to_vec()]);
            draft.styles = vec!["A".into(), "B".into()];
            draft.sizes = vec![11, 12, 13];
            for (id, row) in [
                (ID_WIDTH, 2),
                (ID_HEIGHT, 3),
                (ID_DEFAULT_TERRAIN, 1),
                (ID_ELEVATION_FILE, 1),
                (ID_MAP_STYLE, 1),
                (ID_RANDOM_SIZE, 2),
                (ID_WIDTH, usize::MAX),
            ] {
                draft.pick(id, row);
            }
            for (id, text) in [
                (ID_WATER_CUTOFF, "20"),
                (ID_WATER_DEPTH, "15"),
                (ID_LAND_HEIGHT, "25"),
                (ID_LAND_CUTOFF, "40"),
                (ID_SEED_EDIT, "004321"),
            ] {
                draft.edit(id, text.into());
            }
        }
        h.ops.clear();
        tab.create_from_model(&mut h);
        assert_eq!(
            h.ops,
            [(EE_SCREENS_SEMP_OP_BLANK_MAP, 0, [50, 60, 102, 0]), (EE_SCREENS_SEMP_OP_SEED_DRAW, 0, [0; 4]),]
        );
        tab.model.lock().map_mut().pick(ID_ELEVATION_FILE, 0);
        assert_eq!(
            tab.model.lock().map_elevation,
            Some(MapElevation {
                file: b"ridge".to_vec(),
                water_cutoff: 20,
                water_depth: 15,
                land_height: 25,
                land_cutoff: 40
            })
        );
        for (mode, seed_call) in [
            (MapMode::Seeded, (EE_SCREENS_SEMP_OP_SEED_SET, 0, [4321, 0, 0, 0])),
            (MapMode::Random, (EE_SCREENS_SEMP_OP_SEED_DRAW, 0, [0; 4])),
        ] {
            tab.model.lock().map_mode = mode;
            h.ops.clear();
            h.values.insert(0, 9876);
            tab.create_from_model(&mut h);
            assert_eq!(h.ops, [seed_call, (EE_SCREENS_SEMP_OP_RANDOM_MAP, 0, [2, 1, 0, 0])]);
            assert!(tab.model.lock().map_elevation.is_none());
        }
        assert_eq!(tab.model.lock().map.text(ID_SEED_LABEL, &mut |_| unreachable!()), "9876");
    }

    #[test]
    fn elevation_input_reads_only_the_picked_file_and_its_levels() {
        let mut draft = MapDraft::default();
        draft.refresh_files(vec![b"Coast\xe9.dat".to_vec()]);
        assert_eq!(draft.elevation(), None);
        draft.pick(ID_ELEVATION_FILE, 0);
        assert_eq!(draft.elevation(), None);
        draft.pick(ID_ELEVATION_FILE, 1);
        for (id, text) in
            [(ID_WATER_CUTOFF, "12"), (ID_WATER_DEPTH, "-24"), (ID_LAND_HEIGHT, "35"), (ID_LAND_CUTOFF, "8")]
        {
            draft.edit(id, text.into());
        }
        let input = draft.elevation().unwrap();
        assert_eq!(
            input,
            MapElevation {
                file: b"Coast\xe9".to_vec(),
                water_cutoff: 12,
                water_depth: -24,
                land_height: 35,
                land_cutoff: 8
            }
        );
    }
}
