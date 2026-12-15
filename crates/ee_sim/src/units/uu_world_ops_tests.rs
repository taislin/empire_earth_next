use super::*;
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum Event {
    UnitId,
    AddBuildTarget,
    ClearGoals,
    StartIdle,
    ActionChanged,
    TileAdd,
    TileRemove,
    IsAmbient,
    ClassType,
    Deletable,
    ResourceAmount,
    ClearResourceAmount,
    Kill,
    PlayerKill,
    StepAside,
    UnitUnderMouse,
    WorldUnit,
    Complex,
    Player,
    TransportCapacity,
    CargoRoom,
    TypeWeight,
    TypeCanEnter,
    CreateUnit,
    RaisedCorners,
    SetHitPoints,
    TileVisibility,
    AddUnseen,
    Pay,
    IsWallNotTower,
    AddConstructionSite,
    MaxHitPoints,
    SpaceWallAvailable,
    SpaceEnergyWall,
    Paid,
    SetPaid,
    Category,
    ComplexBuilt,
    PathArea,
    ComplexStatsScale,
    ComplexHitPoints,
    ComplexMaxHitPoints,
    HitPoints,
    HasComplex,
    TopPoint,
    Scale,
    Apply,
    Position,
    PathAreaId,
    GateCarrierPosition,
    GateLinkedPosition,
    BoxTop,
}
use Event::*;

#[derive(Default)]
struct Mock {
    reads: usize,
    log: Vec<(char, Event, u64, i32)>,
    world: HashMap<(Event, u64), u64>,
    world_any: HashMap<Event, u64>,
    floats: HashMap<Event, f32>,
    spots: HashMap<Event, i32>,
    notes: Vec<(i32, i32, i32)>,
    shaped: Vec<(u64, i32, i32)>,
}

impl Mock {
    fn record(&mut self, event: Event, unit: u64, x: i32) -> u64 {
        self.log.push(('w', event, unit, x));
        self.world.get(&(event, unit)).or_else(|| self.world_any.get(&event)).copied().unwrap_or_default()
    }
    fn record_point(&mut self, event: Event, unit: u64) -> i32 {
        self.log.push(('s', event, unit, 0));
        self.spots.get(&event).copied().unwrap_or_default()
    }
}
impl Records for Mock {
    fn utility_stream(&self) -> Option<crate::units::notes::NoteStream<128>> {
        None
    }
    fn unit_id(&mut self, unit: u64) -> i32 {
        self.record(UnitId, unit, 0) as i32
    }
    fn class_type(&mut self, unit: u64) -> i32 {
        self.record(ClassType, unit, 0) as i32
    }
    fn deletable(&mut self, unit: u64) -> bool {
        self.record(Deletable, unit, 0) != 0
    }
    fn resource_amount(&mut self, unit: u64) -> i32 {
        self.record(ResourceAmount, unit, 0) as i32
    }
    fn complex(&mut self, unit: u64) -> u64 {
        self.record(Complex, unit, 0)
    }
    fn player(&mut self, unit: u64) -> u64 {
        self.record(Player, unit, 0)
    }
    fn transport_capacity(&mut self, unit: u64) -> i32 {
        self.record(TransportCapacity, unit, 0) as i32
    }
    fn cargo_room(&mut self, unit: u64) -> i32 {
        self.record(CargoRoom, unit, 0) as i32
    }
    fn is_wall_not_tower(&mut self, unit: u64) -> bool {
        self.record(IsWallNotTower, unit, 0) != 0
    }
    fn max_hit_points(&mut self, unit: u64) -> i32 {
        self.record(MaxHitPoints, unit, 0) as i32
    }
    fn paid(&mut self, unit: u64) -> bool {
        self.record(Paid, unit, 0) != 0
    }
    fn category(&mut self, unit: u64) -> i32 {
        self.record(Category, unit, 0) as i32
    }
    fn complex_built(&mut self, unit: u64) -> bool {
        self.record(ComplexBuilt, unit, 0) != 0
    }
    fn unit_under_mouse(&mut self) -> i32 {
        self.record(UnitUnderMouse, 0, 0) as i32
    }
    fn world_unit(&mut self, id: i32) -> u64 {
        self.record(WorldUnit, 0, id)
    }
    fn type_weight(&mut self, kind: i32) -> i32 {
        self.record(TypeWeight, 0, kind) as i32
    }
    fn type_can_enter(&mut self, unit: u64, kind: i32) -> bool {
        self.record(TypeCanEnter, unit, kind) != 0
    }
    fn stats_scale(&mut self, unit: u64) -> f32 {
        self.log.push(('f', ComplexStatsScale, unit, 0));
        self.floats.get(&ComplexStatsScale).copied().unwrap_or_default()
    }
    fn complex_hp(&mut self, unit: u64) -> f32 {
        self.log.push(('f', ComplexHitPoints, unit, 0));
        self.floats.get(&ComplexHitPoints).copied().unwrap_or_default()
    }
    fn complex_max_hp(&mut self, unit: u64) -> f32 {
        self.log.push(('f', ComplexMaxHitPoints, unit, 0));
        self.floats.get(&ComplexMaxHitPoints).copied().unwrap_or_default()
    }
    fn position(&mut self, unit: u64) -> [f32; 3] {
        self.record_point(Position, unit);
        [7., 8., 9.]
    }
    fn hit_points(&mut self, unit: u64) -> i32 {
        self.record_point(HitPoints, unit)
    }
    fn has_complex(&mut self, unit: u64) -> bool {
        self.record_point(HasComplex, unit) != 0
    }
    fn is_ambient(&mut self, unit: u64) -> bool {
        self.record(IsAmbient, unit, 0) != 0
    }
    fn gate_positions(&mut self, unit: u64) -> [[f32; 3]; 2] {
        self.record_point(GateCarrierPosition, unit);
        self.record_point(GateLinkedPosition, unit);
        [[7., 8., 9.], [4., 5., 6.]]
    }
    fn scale(&mut self, unit: u64) -> f32 {
        self.record_point(Scale, unit);
        2.
    }
    fn apply(&mut self, unit: u64, point: [f32; 3]) -> [f32; 3] {
        self.record_point(Apply, unit);
        point.map(|v| v + 10.)
    }
}
impl UuOps for Mock {
    fn read<R>(&mut self, f: impl FnOnce(&mut dyn Records) -> R) -> R {
        self.reads += 1;
        f(self)
    }
    fn add_build_target(&mut self, unit: u64, _piece: u64) {
        self.record(AddBuildTarget, unit, 0);
    }
    fn clear_goals(&mut self, unit: u64) {
        self.record(ClearGoals, unit, 0);
    }
    fn start_idle(&mut self, unit: u64) {
        self.record(StartIdle, unit, 0);
    }
    fn action_changed(&mut self, unit: u64) {
        self.record(ActionChanged, unit, 0);
    }
    fn tile_add(&mut self, tile: u64, _unit: u64) {
        self.record(TileAdd, tile, 0);
    }
    fn tile_remove(&mut self, tile: u64, _unit: u64) {
        self.record(TileRemove, tile, 0);
    }
    fn prepare_ambient_removal(&mut self, unit: u64) -> bool {
        let Some(has_resource) = self.read(|r| ambient_resource(r, unit)) else { return false };
        if has_resource {
            self.record(ClearResourceAmount, unit, 0);
        }
        true
    }
    fn kill(&mut self, unit: u64) {
        self.record(Kill, unit, 0);
    }
    fn player_kill(&mut self, unit: u64) {
        self.record(PlayerKill, unit, 0);
    }
    fn step_aside(&mut self, unit: u64, _player: u64, _class: u64, x: i32, _y: i32, _force: bool) {
        self.record(StepAside, unit, x);
    }
    fn create_unit(&mut self, class: u64, _player: u64, x: i32, _y: i32, _foundation: bool) -> u64 {
        self.record(CreateUnit, class, x)
    }
    fn raised_corners(&mut self, x: i32, _y: i32) -> i32 {
        self.record(RaisedCorners, 0, x) as i32
    }
    fn set_hit_points(&mut self, unit: u64, amount: i32) {
        self.record(SetHitPoints, unit, amount);
    }
    fn tile_visibility(&mut self, unit: u64, _player: u64) -> u32 {
        self.record(TileVisibility, unit, 0) as u32
    }
    fn add_unseen(&mut self, unit: u64) {
        self.record(AddUnseen, unit, 0);
    }
    fn pay(&mut self, class: u64, _player: u64) {
        self.record(Pay, class, 0);
    }
    fn add_construction_site(&mut self, unit: u64) {
        self.record(AddConstructionSite, unit, 0);
    }
    fn space_wall_available(&mut self, _player: u64) -> bool {
        self.record(SpaceWallAvailable, 0, 0) != 0
    }
    fn space_energy_wall(&mut self, unit: u64) {
        self.record(SpaceEnergyWall, unit, 0);
    }
    fn ensure_paid(&mut self, unit: u64) {
        if !self.read(|r| r.paid(unit)) {
            self.record(SetPaid, unit, 0);
        }
    }
    fn path_area(&mut self, x: i32, _y: i32) -> u64 {
        self.record(PathArea, 0, x)
    }
    fn path_area_id(&mut self, area: u64) -> u16 {
        self.record_point(PathAreaId, area) as u16
    }
    fn top_point(&mut self, unit: u64) -> Option<[f32; 3]> {
        (self.record_point(TopPoint, unit) != 0).then_some([1., 2., 3.])
    }
    fn box_top(&mut self, unit: u64) -> [f32; 3] {
        self.record_point(BoxTop, unit);
        [0., 0., -7.]
    }
    fn note_event(&mut self, _stream: Option<crate::units::notes::NoteStream<128>>, [a, b, c]: [i32; 3]) {
        self.notes.push((a, b, c));
    }
    fn shape_wall(&mut self, complex: u64, corner: i32, raised: i32) {
        self.shaped.push((complex, corner, raised));
    }
}

impl Mock {
    fn which(&self) -> Vec<Event> {
        self.log.iter().map(|l| l.1).collect()
    }
}

#[test]
fn notes_come_before_their_statements() {
    let mut m = Mock::default();
    m.world.insert((UnitId, 5), 50);
    m.world.insert((UnitId, 6), 60);
    add_build_target(&mut m, 5, 6);
    assert_eq!(m.reads, 1);
    assert_eq!(m.notes, vec![(50, 60, 1)]);
    assert_eq!(m.which(), vec![UnitId, UnitId, AddBuildTarget]);
    let mut m = Mock::default();
    restart_idle(&mut m, 5);
    assert_eq!(m.which(), vec![UnitId, ClearGoals, StartIdle, ActionChanged]);
    let mut m = Mock::default();
    step_aside(&mut m, 5, 1, 2, 3, 4, true);
    assert_eq!(m.notes, vec![(0, 3, 4)]);
    assert_eq!(*m.which().last().unwrap(), StepAside);
}

#[test]
fn clear_ambient_only_a_deletable_ambient() {
    let mut m = Mock::default();
    clear_ambient(&mut m, 5);
    assert_eq!(m.which(), vec![IsAmbient]);
    let mut m = Mock::default();
    m.world_any.insert(IsAmbient, 1);
    m.world_any.insert(Deletable, 1);
    m.world_any.insert(ResourceAmount, 3);
    clear_ambient(&mut m, 5);
    assert_eq!(m.which(), vec![IsAmbient, ClassType, Deletable, ResourceAmount, ClearResourceAmount, Kill, PlayerKill]);
    let mut m = Mock::default();
    m.world_any.insert(IsAmbient, 1);
    m.world_any.insert(ClassType, 0xdf);
    clear_ambient(&mut m, 5);
    assert_eq!(m.which(), vec![IsAmbient, ClassType]);
}

#[test]
fn tile_unit_adds_or_removes() {
    let mut m = Mock::default();
    tile_unit(&mut m, 1, 2, true);
    tile_unit(&mut m, 1, 2, false);
    assert_eq!(m.which(), vec![TileAdd, TileRemove]);
}

#[test]
fn editor_transport_checks_in_order() {
    let mut m = Mock::default();
    m.world_any.insert(UnitUnderMouse, (-1i64) as u64);
    assert!(!editor_transport_takes(&mut m, 9, 3));
    assert_eq!(m.which(), vec![UnitUnderMouse]);
    let mut m = Mock::default();
    m.world_any.insert(UnitUnderMouse, 4);
    m.world_any.insert(WorldUnit, 40);
    m.world_any.insert(Complex, 41);
    m.world_any.insert(Player, 9);
    m.world_any.insert(TransportCapacity, 2);
    m.world_any.insert(CargoRoom, 5);
    m.world_any.insert(TypeWeight, 5);
    m.world_any.insert(TypeCanEnter, 1);
    assert!(editor_transport_takes(&mut m, 9, 3));
    assert_eq!(m.reads, 1);
    assert_eq!(m.log[1], ('w', WorldUnit, 0, 4));
    assert_eq!(m.log.last().unwrap(), &('w', TypeCanEnter, 41, 3));
}

#[test]
fn wall_piece_foundation_and_built() {
    let mut m = Mock::default();
    m.world_any.insert(CreateUnit, 70);
    m.world_any.insert(Complex, 71);
    m.world_any.insert(RaisedCorners, 2);
    m.world_any.insert(TileVisibility, 1);
    use crate::units::uu_world::WallPlacement;
    make_wall_piece(&mut m, 1, 2, 3, 4, 5, &mut WallPlacement::Foundation);
    assert_eq!(m.shaped, vec![(71, 5, 2)]);
    let w = m.which();
    assert_eq!(w.iter().filter(|&&c| c == TileVisibility).count(), 2);
    assert!(w.contains(&AddUnseen) && w.contains(&Pay));
    assert_eq!(&w[w.len() - 2..], &[Paid, SetPaid]);
    let mut m = Mock::default();
    m.world_any.insert(MaxHitPoints, 300);
    m.world_any.insert(Paid, 1);
    m.world_any.insert(ClassType, 0x2fe);
    m.world_any.insert(SpaceWallAvailable, 1);
    m.world_any.insert(Complex, 71);
    let mut completed = Vec::new();
    make_wall_piece(&mut m, 1, 2, 3, 4, 5, &mut WallPlacement::Complete(&mut |unit| completed.push(unit)));
    assert_eq!(completed, [71]);
    assert!(m.log.contains(&('w', SetHitPoints, 0, 300)));
    let w = m.which();
    assert!(w.contains(&SpaceEnergyWall) && !w.contains(&SetPaid));
}

#[test]
fn wall_rise_of_a_gate_and_of_a_site() {
    let mut m = Mock::default();
    m.world_any.insert(Category, 0x19);
    m.world_any.insert(ComplexBuilt, 1);
    m.floats.insert(ComplexStatsScale, 2.0);
    assert_eq!(wall_rise(&mut m, 5), 2.4);
    assert!(!m.log.iter().any(|l| l.1 == BoxTop));
    let mut m = Mock::default();
    m.floats.insert(ComplexStatsScale, 2.0);
    m.floats.insert(ComplexHitPoints, 1.0);
    m.floats.insert(ComplexMaxHitPoints, 4.0);
    // the box top (0, 0, -7) through the location (+10): z 3
    assert_eq!(wall_rise(&mut m, 5), 1.5);
    assert_eq!(m.log.iter().filter(|l| l.0 == 's').map(|l| l.1).collect::<Vec<_>>(), vec![BoxTop, Apply]);
}

#[test]
fn drop_point_of_the_dead_and_the_living() {
    let mut m = Mock::default();
    m.spots.insert(HitPoints, 3);
    assert_eq!(drop_point(&mut m, 5), [7.0, 8.0, 9.0]);
    assert_eq!(m.reads, 1);
    assert_eq!(m.which(), [HitPoints, Position]);
    let mut m = Mock::default();
    m.spots.insert(HasComplex, 1);
    assert_eq!(drop_point(&mut m, 5), [7.0, 8.0, 9.0]);
    assert_eq!(m.reads, 2);
    assert_eq!(m.which(), [HitPoints, HasComplex, TopPoint, Position]);
    let mut m = Mock::default();
    m.spots.insert(HasComplex, 1);
    m.spots.insert(TopPoint, 1);
    assert_eq!(drop_point(&mut m, 5), [12.0, 14.0, 13.0]);
}

#[test]
fn path_area_and_gate_ends() {
    let mut m = Mock::default();
    assert_eq!(path_area_id(&mut m, 1, 2), 0);
    assert_eq!(m.which(), vec![PathArea]);
    m.world_any.insert(PathArea, 0x1234);
    m.spots.insert(PathAreaId, 9);
    assert_eq!(path_area_id(&mut m, 1, 2), 9);
    assert_eq!(m.log.last().unwrap(), &('s', PathAreaId, 0x1234, 0));
    let mut m = Mock::default();
    assert_eq!(m.read(|r| r.gate_positions(5)), [[7.0, 8.0, 9.0], [4.0, 5.0, 6.0]]);
    assert_eq!(m.reads, 1);
}
