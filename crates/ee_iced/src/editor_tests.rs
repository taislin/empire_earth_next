//! Level 1–3 unit tests for [`TreeView`], [`PropertyGrid`], and [`PaletteList`] on iced's CPU renderer
//! (`iced_tiny_skia`).

use super::*;
use crate::probe;
use iced_core::{Pixels, Rectangle, Settings, Size, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    TreeSelect(u32),
    TreeToggle(u32),
    Prop(PropertyChange),
    PaletteSelect(u32),
    PaletteCategory(Option<String>),
    PaletteFilter(String),
}

fn test_skin() -> EditorWidgetSkin {
    EditorWidgetSkin { font: Font::with_name("Fira Sans"), ..EditorWidgetSkin::default() }
}

fn check(ui: &mut Simulator<'_, Msg, Theme, Cpu>, name: &str) -> String {
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
}

fn sample_tree() -> Vec<TreeNode> {
    vec![
        TreeNode::branch(
            1,
            "Victory Trigger",
            true,
            vec![TreeNode::leaf(10, "Cond: Destroy Town Center"), TreeNode::leaf(11, "Effect: Declare Victory")],
        ),
        TreeNode::branch(2, "Ambush Trigger", false, vec![TreeNode::leaf(20, "Cond: Unit Enters Area")]),
        TreeNode::leaf(3, "Area: North Pass"),
    ]
}

fn sample_properties() -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "Name".into(), value: PropertyValue::Text("Siege of Troy".into()) },
        PropertyRow {
            id: 2,
            label: "Strength".into(),
            value: PropertyValue::Number { value: 10, min: 0, max: 16, step: 2 },
        },
        PropertyRow { id: 3, label: "Looping".into(), value: PropertyValue::Toggle(true) },
        PropertyRow {
            id: 4,
            label: "Operator".into(),
            value: PropertyValue::Cycle { options: vec!["AND".into(), "OR".into(), "NOT".into()], selected: 0 },
        },
    ]
}

fn sample_palette() -> Vec<PaletteItem> {
    vec![
        PaletteItem::new(100, "Ground", "Grass").with_subtitle("Fertile"),
        PaletteItem::new(101, "Ground", "Desert Sand"),
        PaletteItem::new(102, "Water", "Deep Ocean"),
        PaletteItem::new(103, "Water", "Shallow Ford"),
        PaletteItem::new(104, "Forest", "Oak Woods").with_subtitle("Ambients"),
    ]
}

// =====================================================================================================================
// Level 1: Pure Logic Tests
// =====================================================================================================================

#[test]
fn tree_flatten_and_toggle_respects_expanded_state() {
    let mut tree = sample_tree();
    let flat = flatten_visible_nodes(&tree);
    let ids: Vec<(u32, usize)> = flat.iter().map(|n| (n.id, n.depth)).collect();
    assert_eq!(ids, vec![(1, 0), (10, 1), (11, 1), (2, 0), (3, 0)]);

    // Expand node 2
    assert!(toggle_tree_node(&mut tree, 2));
    let flat2 = flatten_visible_nodes(&tree);
    let ids2: Vec<(u32, usize)> = flat2.iter().map(|n| (n.id, n.depth)).collect();
    assert_eq!(ids2, vec![(1, 0), (10, 1), (11, 1), (2, 0), (20, 1), (3, 0)]);

    // Collapse node 1
    assert!(toggle_tree_node(&mut tree, 1));
    let flat3 = flatten_visible_nodes(&tree);
    let ids3: Vec<u32> = flat3.iter().map(|n| n.id).collect();
    assert_eq!(ids3, vec![1, 2, 20, 3]);

    // Unknown id returns false
    assert!(!toggle_tree_node(&mut tree, 999));
}

#[test]
fn property_value_helpers_clamp_wrap_and_toggle() {
    let num = PropertyValue::Number { value: 15, min: 0, max: 16, step: 2 };
    assert_eq!(num.stepped_number(1), Some(16));
    assert_eq!(num.stepped_number(-1), Some(13));
    let num_low = PropertyValue::Number { value: 1, min: 0, max: 16, step: 5 };
    assert_eq!(num_low.stepped_number(-1), Some(0));

    let cyc = PropertyValue::Cycle { options: vec!["A".into(), "B".into(), "C".into()], selected: 0 };
    assert_eq!(cyc.cycled_index(1), Some(1));
    assert_eq!(cyc.cycled_index(-1), Some(2));
    let empty_cyc = PropertyValue::Cycle { options: Vec::new(), selected: 0 };
    assert_eq!(empty_cyc.cycled_index(1), None);

    assert_eq!(PropertyValue::Toggle(true).toggled(), Some(false));
    assert_eq!(PropertyValue::Toggle(false).toggled(), Some(true));
    assert_eq!(PropertyValue::Text("x".into()).toggled(), None);
}

#[test]
fn palette_categories_and_filtering_work() {
    let items = sample_palette();
    assert_eq!(palette_categories(&items), vec!["Ground", "Water", "Forest"]);

    let water = filter_palette_items(&items, Some("Water"), "");
    assert_eq!(water.iter().map(|i| i.id).collect::<Vec<_>>(), vec![102, 103]);

    let by_query = filter_palette_items(&items, None, "ambient");
    assert_eq!(by_query.iter().map(|i| i.id).collect::<Vec<_>>(), vec![104]);

    let combined = filter_palette_items(&items, Some("Ground"), "sand");
    assert_eq!(combined.iter().map(|i| i.id).collect::<Vec<_>>(), vec![101]);

    let none = filter_palette_items(&items, Some("Water"), "sand");
    assert!(none.is_empty());
}

// =====================================================================================================================
// Level 2 & 3: Interaction, Probe, and Golden CPU Snapshots
// =====================================================================================================================

#[test]
fn tree_view_clicks_toggles_probes_and_renders() {
    let tree = sample_tree();
    let size = Size::new(260.0, 180.0);
    let make =
        |sel| TreeView::new(test_skin(), "trigger_tree", &tree, sel, Msg::TreeSelect, Msg::TreeToggle).view::<Cpu>();

    // Probe
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let found = probe::probe(make(Some(10)), size, &mut renderer);
    assert_eq!(
        found,
        vec![probe::Probed {
            key: "trigger_tree",
            label: "Cond: Destroy Town Center".into(),
            bounds: Rectangle::with_size(size),
        }]
    );

    // Interaction: click chevron "-" to collapse node 1, and click leaf label to select node 3
    let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make(Some(10)));
    let expanded_hash = check(&mut ui, "editor_tree_view_expanded");
    ui.click("-").expect("collapse chevron found");
    ui.click("Area: North Pass").expect("leaf node found");
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Msg::TreeToggle(1), Msg::TreeSelect(3)]);

    // Collapsed state renders differently
    let mut collapsed_tree = sample_tree();
    toggle_tree_node(&mut collapsed_tree, 1);
    let mut ui2: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(
        Settings::default(),
        size,
        TreeView::new(test_skin(), "trigger_tree", &collapsed_tree, Some(2), Msg::TreeSelect, Msg::TreeToggle)
            .view::<Cpu>(),
    );
    let collapsed_hash = check(&mut ui2, "editor_tree_view_collapsed");
    assert_ne!(expanded_hash, collapsed_hash);
}

#[test]
fn property_grid_edits_probes_and_renders() {
    let props = sample_properties();
    let size = Size::new(280.0, 160.0);
    let make = || PropertyGrid::new(test_skin(), "prop_grid", &props, Msg::Prop).view::<Cpu>();

    // Probe
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let found = probe::probe(make(), size, &mut renderer);
    assert_eq!(
        found,
        vec![probe::Probed { key: "prop_grid", label: "4 props".into(), bounds: Rectangle::with_size(size) }]
    );

    // Interaction: step number up, toggle off, cycle forward
    let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, make());
    let plain_hash = check(&mut ui, "editor_property_grid_plain");
    ui.click("+").expect("increment button found");
    ui.click("ON").expect("toggle button found");
    ui.click(">").expect("cycle next button found");
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert_eq!(
        msgs,
        vec![
            Msg::Prop(PropertyChange::Number(2, 12)),
            Msg::Prop(PropertyChange::Toggle(3, false)),
            Msg::Prop(PropertyChange::Cycle(4, 1)),
        ]
    );

    // Mutated state renders differently
    let mut props2 = sample_properties();
    props2[1].value = PropertyValue::Number { value: 12, min: 0, max: 16, step: 2 };
    props2[2].value = PropertyValue::Toggle(false);
    props2[3].value = PropertyValue::Cycle { options: vec!["AND".into(), "OR".into(), "NOT".into()], selected: 1 };
    let mut ui2: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(
        Settings::default(),
        size,
        PropertyGrid::new(test_skin(), "prop_grid", &props2, Msg::Prop).view::<Cpu>(),
    );
    let updated_hash = check(&mut ui2, "editor_property_grid_updated");
    assert_ne!(plain_hash, updated_hash);
}

#[test]
fn palette_list_filters_selects_probes_and_renders() {
    let items = sample_palette();
    let size = Size::new(260.0, 210.0);
    let make = |cat: Option<&'static str>, q: &'static str, sel| {
        PaletteList::new(
            test_skin(),
            "terrain_palette",
            &items,
            cat,
            q,
            sel,
            Msg::PaletteSelect,
            Msg::PaletteCategory,
            Msg::PaletteFilter,
        )
        .view::<Cpu>()
    };

    // Probe
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let found = probe::probe(make(None, "", Some(100)), size, &mut renderer);
    assert_eq!(
        found,
        vec![probe::Probed { key: "terrain_palette", label: "Grass".into(), bounds: Rectangle::with_size(size) }]
    );

    // Interaction: click category "Water", click item "Deep Ocean"
    let mut ui: Simulator<'_, Msg, Theme, Cpu> =
        Simulator::with_size(Settings::default(), size, make(None, "", Some(100)));
    let all_hash = check(&mut ui, "editor_palette_list_all");
    ui.click("Water").expect("category button found");
    ui.click("Deep Ocean").expect("palette item found");
    let msgs: Vec<Msg> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Msg::PaletteCategory(Some("Water".into())), Msg::PaletteSelect(102)]);

    // Filtered state renders differently
    let mut ui2: Simulator<'_, Msg, Theme, Cpu> =
        Simulator::with_size(Settings::default(), size, make(Some("Water"), "deep", Some(102)));
    let filtered_hash = check(&mut ui2, "editor_palette_list_filtered");
    assert_ne!(all_hash, filtered_hash);
}
