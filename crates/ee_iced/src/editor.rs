//! Reusable editor widget kit for the Empire Earth Scenario Editor (`docs/progress/iced-migration-plan.md`,
//! Phase 2.5):
//!
//! - [`TreeView`]: collapsible/expandable indented hierarchy nodes with selection (for triggers, conditions, effects,
//!   objects, and areas).
//! - [`PropertyGrid`]: key-value inspector rows supporting text, bounded integer steppers, boolean toggles, and
//!   cycle-option selectors (for Map, Player, Unit, Elevation, and Trigger properties).
//! - [`PaletteList`]: filterable, categorized, scrollable item selector (for Terrain, Elevation, and Unit/Object
//!   brushes).
//!
//! All widgets are 100% safe Rust, generic over [`crate::UiRenderer`] so they render identically on `iced_wgpu` (the
//! game) and `iced_tiny_skia` (headless unit tests), and wrap their root in [`ProbeWrap`] for test-fixture discovery.

use std::collections::BTreeSet;

use iced_core::{alignment, Background, Border, Color, Font, Length};
use iced_widget::{button, column, container, row, scrollable, text, text_input, Space};

use crate::{Element, ProbeWrap, UiRenderer};

// =====================================================================================================================
// Shared Editor Widget Skin
// =====================================================================================================================

/// Visual theme for [`TreeView`], [`PropertyGrid`], and [`PaletteList`].
#[derive(Clone, Debug)]
pub struct EditorWidgetSkin {
    pub background: Color,
    pub row_background: Color,
    pub row_alt_background: Color,
    pub selected_background: Color,
    pub hover_background: Color,
    pub control_background: Color,
    pub border_color: Color,
    pub accent_color: Color,
    pub text_color: Color,
    pub muted_text_color: Color,
    pub selected_text_color: Color,
    pub font: Font,
    pub text_size: f32,
    pub row_height: f32,
    pub indent_px: f32,
}

impl Default for EditorWidgetSkin {
    fn default() -> Self {
        Self {
            background: Color::from_rgba(0.05, 0.06, 0.08, 0.90),
            row_background: Color::from_rgba(0.09, 0.11, 0.14, 0.85),
            row_alt_background: Color::from_rgba(0.12, 0.14, 0.18, 0.85),
            selected_background: Color::from_rgba(0.18, 0.34, 0.54, 0.95),
            hover_background: Color::from_rgba(0.20, 0.25, 0.32, 0.92),
            control_background: Color::from_rgba(0.14, 0.16, 0.20, 0.95),
            border_color: Color::from_rgb8(150, 165, 175),
            accent_color: Color::from_rgb8(236, 201, 8),
            text_color: Color::WHITE,
            muted_text_color: Color::from_rgb8(180, 190, 200),
            selected_text_color: Color::from_rgb8(255, 240, 180),
            font: Font::DEFAULT,
            text_size: 13.0,
            row_height: 24.0,
            indent_px: 14.0,
        }
    }
}

fn panel_box_style(skin: &EditorWidgetSkin) -> container::Style {
    container::Style {
        background: Some(Background::Color(skin.background)),
        border: Border { color: skin.border_color, width: 1.0, radius: 0.0.into() },
        ..container::Style::default()
    }
}

fn flat_btn_style(
    skin: &EditorWidgetSkin,
    active: bool,
) -> impl Fn(&iced_core::Theme, button::Status) -> button::Style {
    let bg = if active { skin.selected_background } else { skin.control_background };
    let hover = skin.hover_background;
    let border = if active { skin.accent_color } else { skin.border_color };
    let text_color = if active { skin.selected_text_color } else { skin.text_color };
    move |_theme, status| {
        let background = match status {
            button::Status::Hovered | button::Status::Pressed => hover,
            _ => bg,
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color,
            border: Border { color: border, width: 1.0, radius: 0.0.into() },
            ..button::Style::default()
        }
    }
}

fn row_btn_style(
    skin: &EditorWidgetSkin,
    selected: bool,
    alt: bool,
) -> impl Fn(&iced_core::Theme, button::Status) -> button::Style {
    let base = if selected {
        skin.selected_background
    } else if alt {
        skin.row_alt_background
    } else {
        skin.row_background
    };
    let hover = skin.hover_background;
    let text_color = if selected { skin.selected_text_color } else { skin.text_color };
    move |_theme, status| {
        let background = match status {
            button::Status::Hovered | button::Status::Pressed if !selected => hover,
            _ => base,
        };
        button::Style {
            background: Some(Background::Color(background)),
            text_color,
            border: Border::default(),
            ..button::Style::default()
        }
    }
}

// =====================================================================================================================
// TreeView
// =====================================================================================================================

/// One node in a [`TreeView`] hierarchy.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TreeNode {
    pub id: u32,
    pub label: String,
    pub expanded: bool,
    pub children: Vec<TreeNode>,
}

impl TreeNode {
    /// Creates a leaf node with no children.
    pub fn leaf(id: u32, label: impl Into<String>) -> Self {
        Self { id, label: label.into(), expanded: false, children: Vec::new() }
    }

    /// Creates a branch node with child nodes.
    pub fn branch(id: u32, label: impl Into<String>, expanded: bool, children: Vec<TreeNode>) -> Self {
        Self { id, label: label.into(), expanded, children }
    }
}

/// Flattened visible entry produced by [`flatten_visible_nodes`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlatTreeNode<'a> {
    pub id: u32,
    pub label: &'a str,
    pub depth: usize,
    pub has_children: bool,
    pub expanded: bool,
}

/// Flattens the visible portion of a forest of [`TreeNode`]s in depth-first pre-order, descending only into expanded
/// branches.
pub fn flatten_visible_nodes(nodes: &[TreeNode]) -> Vec<FlatTreeNode<'_>> {
    fn visit<'a>(nodes: &'a [TreeNode], depth: usize, out: &mut Vec<FlatTreeNode<'a>>) {
        for node in nodes {
            let has_children = !node.children.is_empty();
            out.push(FlatTreeNode { id: node.id, label: &node.label, depth, has_children, expanded: node.expanded });
            if has_children && node.expanded {
                visit(&node.children, depth + 1, out);
            }
        }
    }
    let mut out = Vec::new();
    visit(nodes, 0, &mut out);
    out
}

/// Toggles the `expanded` flag of the node with `target_id` anywhere in `nodes`. Returns `true` if found.
pub fn toggle_tree_node(nodes: &mut [TreeNode], target_id: u32) -> bool {
    for node in nodes {
        if node.id == target_id {
            node.expanded = !node.expanded;
            return true;
        }
        if toggle_tree_node(&mut node.children, target_id) {
            return true;
        }
    }
    false
}

/// Collapsible/expandable indented hierarchy viewer with selection.
pub struct TreeView<'a, M> {
    skin: EditorWidgetSkin,
    key: &'static str,
    nodes: &'a [TreeNode],
    selected: Option<u32>,
    on_select: Box<dyn Fn(u32) -> M + 'a>,
    on_toggle: Box<dyn Fn(u32) -> M + 'a>,
    empty_label: String,
    width: Length,
    height: Length,
}

impl<'a, M: Clone + 'a> TreeView<'a, M> {
    pub fn new(
        skin: EditorWidgetSkin,
        key: &'static str,
        nodes: &'a [TreeNode],
        selected: Option<u32>,
        on_select: impl Fn(u32) -> M + 'a,
        on_toggle: impl Fn(u32) -> M + 'a,
    ) -> Self {
        Self {
            skin,
            key,
            nodes,
            selected,
            on_select: Box::new(on_select),
            on_toggle: Box::new(on_toggle),
            empty_label: String::new(),
            width: Length::Fill,
            height: Length::Fill,
        }
    }

    pub fn empty_label(mut self, label: impl Into<String>) -> Self {
        self.empty_label = label.into();
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Builds the iced element tree for this [`TreeView`], wrapped in [`ProbeWrap`].
    pub fn view<R: UiRenderer + 'a>(self) -> Element<'a, M, R> {
        let flat = flatten_visible_nodes(self.nodes);
        let probe_label = self
            .selected
            .and_then(|id| flat.iter().find(|n| n.id == id).map(|n| n.label.to_string()))
            .unwrap_or_else(|| format!("{} items", flat.len()));

        let mut rows: Vec<Element<'a, M, R>> = Vec::with_capacity(flat.len().max(1));
        if flat.is_empty() {
            if !self.empty_label.is_empty() {
                rows.push(
                    container(
                        text(self.empty_label)
                            .font(self.skin.font)
                            .size(self.skin.text_size)
                            .color(self.skin.muted_text_color),
                    )
                    .padding([4.0, 8.0])
                    .into(),
                );
            }
        } else {
            for (idx, item) in flat.into_iter().enumerate() {
                let is_selected = self.selected == Some(item.id);
                let indent = Space::new().width(Length::Fixed(item.depth as f32 * self.skin.indent_px));
                let chevron: Element<'a, M, R> = if item.has_children {
                    let glyph = if item.expanded { "-" } else { "+" };
                    button(
                        text(glyph)
                            .font(self.skin.font)
                            .size(self.skin.text_size)
                            .align_x(alignment::Horizontal::Center)
                            .align_y(alignment::Vertical::Center),
                    )
                    .width(Length::Fixed(18.0))
                    .height(Length::Fixed(self.skin.row_height - 4.0))
                    .padding(0)
                    .style(flat_btn_style(&self.skin, false))
                    .on_press((self.on_toggle)(item.id))
                    .into()
                } else {
                    Space::new().width(Length::Fixed(18.0)).into()
                };

                let label_btn = button(
                    text(item.label)
                        .font(self.skin.font)
                        .size(self.skin.text_size)
                        .align_y(alignment::Vertical::Center),
                )
                .width(Length::Fill)
                .height(Length::Fixed(self.skin.row_height))
                .padding([2.0, 6.0])
                .style(row_btn_style(&self.skin, is_selected, idx % 2 == 1))
                .on_press((self.on_select)(item.id));

                let line = row![indent, chevron, label_btn]
                    .spacing(4.0)
                    .align_y(alignment::Vertical::Center)
                    .width(Length::Fill);
                rows.push(line.into());
            }
        }

        let skin = self.skin;
        let content = container(scrollable(column(rows).spacing(1.0).width(Length::Fill)).height(Length::Fill))
            .width(self.width)
            .height(self.height)
            .padding(4.0)
            .style(move |_| panel_box_style(&skin));

        ProbeWrap::new(self.key, probe_label, content).into()
    }
}

// =====================================================================================================================
// PropertyGrid
// =====================================================================================================================

/// Editable value of one [`PropertyRow`] in a [`PropertyGrid`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropertyValue {
    Text(String),
    Number { value: i32, min: i32, max: i32, step: i32 },
    Toggle(bool),
    Cycle { options: Vec<String>, selected: usize },
}

impl PropertyValue {
    /// Returns the next clamped integer value for a `Number` property, or `None` for other variants.
    pub fn stepped_number(&self, direction: i32) -> Option<i32> {
        match *self {
            PropertyValue::Number { value, min, max, step } => {
                let delta = step.max(1).saturating_mul(direction);
                Some(value.saturating_add(delta).clamp(min, max))
            }
            _ => None,
        }
    }

    /// Returns the next wrapped option index for a `Cycle` property, or `None` if empty or another variant.
    pub fn cycled_index(&self, direction: isize) -> Option<usize> {
        match self {
            PropertyValue::Cycle { options, selected } if !options.is_empty() => {
                let len = options.len() as isize;
                let cur = (*selected).min(options.len() - 1) as isize;
                Some((cur + direction).rem_euclid(len) as usize)
            }
            _ => None,
        }
    }

    /// Returns the flipped boolean for a `Toggle` property, or `None` for other variants.
    pub fn toggled(&self) -> Option<bool> {
        match *self {
            PropertyValue::Toggle(v) => Some(!v),
            _ => None,
        }
    }
}

/// One key-value row in a [`PropertyGrid`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PropertyRow {
    pub id: u32,
    pub label: String,
    pub value: PropertyValue,
}

/// Change emitted when the user edits a row in a [`PropertyGrid`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PropertyChange {
    Text(u32, String),
    Number(u32, i32),
    Toggle(u32, bool),
    Cycle(u32, usize),
}

/// Key-value inspector supporting text, number stepper, toggle, and cycle-option editors.
pub struct PropertyGrid<'a, M> {
    skin: EditorWidgetSkin,
    key: &'static str,
    rows: &'a [PropertyRow],
    on_change: Box<dyn Fn(PropertyChange) -> M + 'a>,
    label_fraction: f32,
    empty_label: String,
    width: Length,
    height: Length,
}

impl<'a, M: Clone + 'a> PropertyGrid<'a, M> {
    pub fn new(
        skin: EditorWidgetSkin,
        key: &'static str,
        rows: &'a [PropertyRow],
        on_change: impl Fn(PropertyChange) -> M + 'a,
    ) -> Self {
        Self {
            skin,
            key,
            rows,
            on_change: Box::new(on_change),
            label_fraction: 0.44,
            empty_label: String::new(),
            width: Length::Fill,
            height: Length::Fill,
        }
    }

    pub fn empty_label(mut self, label: impl Into<String>) -> Self {
        self.empty_label = label.into();
        self
    }

    pub fn label_fraction(mut self, fraction: f32) -> Self {
        self.label_fraction = fraction.clamp(0.2, 0.7);
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Builds the iced element tree for this [`PropertyGrid`], wrapped in [`ProbeWrap`].
    pub fn view<R: UiRenderer + 'a>(self) -> Element<'a, M, R> {
        let probe_label = format!("{} props", self.rows.len());
        let label_portion = (self.label_fraction * 100.0).round().max(1.0) as u16;
        let value_portion = (100u16).saturating_sub(label_portion).max(1);
        let on_change = std::rc::Rc::new(self.on_change);

        let mut items: Vec<Element<'a, M, R>> = Vec::with_capacity(self.rows.len().max(1));
        if self.rows.is_empty() {
            if !self.empty_label.is_empty() {
                items.push(
                    container(
                        text(self.empty_label)
                            .font(self.skin.font)
                            .size(self.skin.text_size)
                            .color(self.skin.muted_text_color),
                    )
                    .padding([4.0, 8.0])
                    .into(),
                );
            }
        } else {
            for (idx, prop) in self.rows.iter().enumerate() {
                let row_id = prop.id;
                let row_bg = if idx % 2 == 1 { self.skin.row_alt_background } else { self.skin.row_background };

                let key_label = text(&prop.label)
                    .font(self.skin.font)
                    .size(self.skin.text_size)
                    .color(self.skin.muted_text_color)
                    .width(Length::FillPortion(label_portion))
                    .align_y(alignment::Vertical::Center);

                let editor: Element<'a, M, R> = match &prop.value {
                    PropertyValue::Text(val) => {
                        let cb = on_change.clone();
                        let bg = self.skin.control_background;
                        let border_idle = self.skin.border_color;
                        let border_focus = self.skin.accent_color;
                        let txt_color = self.skin.text_color;
                        let muted = self.skin.muted_text_color;
                        let sel = self.skin.selected_background;
                        text_input("", val)
                            .font(self.skin.font)
                            .size(self.skin.text_size)
                            .padding([2.0, 6.0])
                            .width(Length::FillPortion(value_portion))
                            .on_input(move |s| cb(PropertyChange::Text(row_id, s)))
                            .style(move |_theme, status| {
                                let border_color = match status {
                                    text_input::Status::Focused { .. } => border_focus,
                                    _ => border_idle,
                                };
                                text_input::Style {
                                    background: Background::Color(bg),
                                    border: Border { color: border_color, width: 1.0, radius: 0.0.into() },
                                    icon: txt_color,
                                    placeholder: muted,
                                    value: txt_color,
                                    selection: sel,
                                }
                            })
                            .into()
                    }
                    PropertyValue::Number { value, .. } => {
                        let dec_val = prop.value.stepped_number(-1).unwrap_or(*value);
                        let inc_val = prop.value.stepped_number(1).unwrap_or(*value);
                        let dec_btn = button(
                            text("-")
                                .font(self.skin.font)
                                .size(self.skin.text_size)
                                .align_x(alignment::Horizontal::Center),
                        )
                        .width(Length::Fixed(22.0))
                        .padding([2.0, 4.0])
                        .style(flat_btn_style(&self.skin, false))
                        .on_press(on_change(PropertyChange::Number(row_id, dec_val)));

                        let val_label = text(value.to_string())
                            .font(self.skin.font)
                            .size(self.skin.text_size)
                            .color(self.skin.text_color)
                            .width(Length::Fill)
                            .align_x(alignment::Horizontal::Center)
                            .align_y(alignment::Vertical::Center);

                        let inc_btn = button(
                            text("+")
                                .font(self.skin.font)
                                .size(self.skin.text_size)
                                .align_x(alignment::Horizontal::Center),
                        )
                        .width(Length::Fixed(22.0))
                        .padding([2.0, 4.0])
                        .style(flat_btn_style(&self.skin, false))
                        .on_press(on_change(PropertyChange::Number(row_id, inc_val)));

                        row![dec_btn, val_label, inc_btn]
                            .spacing(4.0)
                            .align_y(alignment::Vertical::Center)
                            .width(Length::FillPortion(value_portion))
                            .into()
                    }
                    PropertyValue::Toggle(on) => {
                        let next = !*on;
                        let caption = if *on { "ON" } else { "OFF" };
                        button(
                            text(caption)
                                .font(self.skin.font)
                                .size(self.skin.text_size)
                                .align_x(alignment::Horizontal::Center),
                        )
                        .width(Length::FillPortion(value_portion))
                        .padding([2.0, 8.0])
                        .style(flat_btn_style(&self.skin, *on))
                        .on_press(on_change(PropertyChange::Toggle(row_id, next)))
                        .into()
                    }
                    PropertyValue::Cycle { options, selected } => {
                        let cur_label =
                            options.get(*selected).or_else(|| options.first()).map(String::as_str).unwrap_or("(none)");
                        let prev_idx = prop.value.cycled_index(-1).unwrap_or(0);
                        let next_idx = prop.value.cycled_index(1).unwrap_or(0);

                        let prev_btn = button(
                            text("<")
                                .font(self.skin.font)
                                .size(self.skin.text_size)
                                .align_x(alignment::Horizontal::Center),
                        )
                        .width(Length::Fixed(22.0))
                        .padding([2.0, 4.0])
                        .style(flat_btn_style(&self.skin, false))
                        .on_press(on_change(PropertyChange::Cycle(row_id, prev_idx)));

                        let opt_label = text(cur_label)
                            .font(self.skin.font)
                            .size(self.skin.text_size)
                            .color(self.skin.text_color)
                            .width(Length::Fill)
                            .align_x(alignment::Horizontal::Center)
                            .align_y(alignment::Vertical::Center);

                        let next_btn = button(
                            text(">")
                                .font(self.skin.font)
                                .size(self.skin.text_size)
                                .align_x(alignment::Horizontal::Center),
                        )
                        .width(Length::Fixed(22.0))
                        .padding([2.0, 4.0])
                        .style(flat_btn_style(&self.skin, false))
                        .on_press(on_change(PropertyChange::Cycle(row_id, next_idx)));

                        row![prev_btn, opt_label, next_btn]
                            .spacing(4.0)
                            .align_y(alignment::Vertical::Center)
                            .width(Length::FillPortion(value_portion))
                            .into()
                    }
                };

                let line = container(
                    row![key_label, editor].spacing(6.0).align_y(alignment::Vertical::Center).width(Length::Fill),
                )
                .padding([3.0, 6.0])
                .width(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(row_bg)),
                    ..container::Style::default()
                });
                items.push(line.into());
            }
        }

        let skin = self.skin;
        let content = container(scrollable(column(items).spacing(2.0).width(Length::Fill)).height(Length::Fill))
            .width(self.width)
            .height(self.height)
            .padding(4.0)
            .style(move |_| panel_box_style(&skin));

        ProbeWrap::new(self.key, probe_label, content).into()
    }
}

// =====================================================================================================================
// PaletteList
// =====================================================================================================================

/// One selectable item in a [`PaletteList`] (e.g. a terrain brush, elevation tool, or unit class).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PaletteItem {
    pub id: u32,
    pub category: String,
    pub label: String,
    pub subtitle: Option<String>,
}

impl PaletteItem {
    pub fn new(id: u32, category: impl Into<String>, label: impl Into<String>) -> Self {
        Self { id, category: category.into(), label: label.into(), subtitle: None }
    }

    pub fn with_subtitle(mut self, subtitle: impl Into<String>) -> Self {
        self.subtitle = Some(subtitle.into());
        self
    }
}

/// Returns the distinct non-empty categories present in `items` in first-seen order.
pub fn palette_categories(items: &[PaletteItem]) -> Vec<String> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    for item in items {
        if !item.category.is_empty() && seen.insert(item.category.clone()) {
            out.push(item.category.clone());
        }
    }
    out
}

/// Filters `items` by optional `active_category` (`None` = all categories) and case-insensitive substring `query`
/// matched against `label`, `category`, and `subtitle`.
pub fn filter_palette_items<'a>(
    items: &'a [PaletteItem],
    active_category: Option<&str>,
    query: &str,
) -> Vec<&'a PaletteItem> {
    let q = query.trim().to_ascii_lowercase();
    items
        .iter()
        .filter(|item| {
            let cat_ok = match active_category {
                Some(cat) if !cat.is_empty() => item.category.eq_ignore_ascii_case(cat),
                _ => true,
            };
            if !cat_ok {
                return false;
            }
            if q.is_empty() {
                return true;
            }
            item.label.to_ascii_lowercase().contains(&q)
                || item.category.to_ascii_lowercase().contains(&q)
                || item.subtitle.as_deref().is_some_and(|s| s.to_ascii_lowercase().contains(&q))
        })
        .collect()
}

/// Filterable, categorized, scrollable item selector for Terrain, Elevation, and Unit/Object palettes.
pub struct PaletteList<'a, M> {
    skin: EditorWidgetSkin,
    key: &'static str,
    items: &'a [PaletteItem],
    active_category: Option<&'a str>,
    filter_query: &'a str,
    selected: Option<u32>,
    on_select: Box<dyn Fn(u32) -> M + 'a>,
    on_category: Box<dyn Fn(Option<String>) -> M + 'a>,
    on_filter: Box<dyn Fn(String) -> M + 'a>,
    all_label: String,
    filter_placeholder: String,
    empty_label: String,
    width: Length,
    height: Length,
}

impl<'a, M: Clone + 'a> PaletteList<'a, M> {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        skin: EditorWidgetSkin,
        key: &'static str,
        items: &'a [PaletteItem],
        active_category: Option<&'a str>,
        filter_query: &'a str,
        selected: Option<u32>,
        on_select: impl Fn(u32) -> M + 'a,
        on_category: impl Fn(Option<String>) -> M + 'a,
        on_filter: impl Fn(String) -> M + 'a,
    ) -> Self {
        Self {
            skin,
            key,
            items,
            active_category,
            filter_query,
            selected,
            on_select: Box::new(on_select),
            on_category: Box::new(on_category),
            on_filter: Box::new(on_filter),
            all_label: String::new(),
            filter_placeholder: String::new(),
            empty_label: String::new(),
            width: Length::Fill,
            height: Length::Fill,
        }
    }

    pub fn all_label(mut self, label: impl Into<String>) -> Self {
        self.all_label = label.into();
        self
    }

    pub fn filter_placeholder(mut self, placeholder: impl Into<String>) -> Self {
        self.filter_placeholder = placeholder.into();
        self
    }

    pub fn empty_label(mut self, label: impl Into<String>) -> Self {
        self.empty_label = label.into();
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// Builds the iced element tree for this [`PaletteList`], wrapped in [`ProbeWrap`].
    pub fn view<R: UiRenderer + 'a>(self) -> Element<'a, M, R> {
        let categories = palette_categories(self.items);
        let filtered = filter_palette_items(self.items, self.active_category, self.filter_query);
        let probe_label = self
            .selected
            .and_then(|id| self.items.iter().find(|i| i.id == id).map(|i| i.label.clone()))
            .unwrap_or_else(|| format!("{} items", filtered.len()));

        // Filter search box
        let bg = self.skin.control_background;
        let border_idle = self.skin.border_color;
        let border_focus = self.skin.accent_color;
        let txt_color = self.skin.text_color;
        let muted = self.skin.muted_text_color;
        let sel = self.skin.selected_background;
        let on_filter = self.on_filter;
        let search = text_input(&self.filter_placeholder, self.filter_query)
            .font(self.skin.font)
            .size(self.skin.text_size)
            .padding([3.0, 6.0])
            .width(Length::Fill)
            .on_input(on_filter)
            .style(move |_theme, status| {
                let border_color = match status {
                    text_input::Status::Focused { .. } => border_focus,
                    _ => border_idle,
                };
                text_input::Style {
                    background: Background::Color(bg),
                    border: Border { color: border_color, width: 1.0, radius: 0.0.into() },
                    icon: txt_color,
                    placeholder: muted,
                    value: txt_color,
                    selection: sel,
                }
            });

        // Category strip (optional caller-supplied "All" label + discovered categories)
        let mut cat_btns: Vec<Element<'a, M, R>> = Vec::with_capacity(categories.len() + 1);
        let all_active = self.active_category.is_none();
        if !self.all_label.is_empty() {
            cat_btns.push(
                button(text(self.all_label).font(self.skin.font).size((self.skin.text_size - 1.0).max(10.0)))
                    .padding([2.0, 6.0])
                    .style(flat_btn_style(&self.skin, all_active))
                    .on_press((self.on_category)(None))
                    .into(),
            );
        }
        for cat in &categories {
            let active = self.active_category.is_some_and(|c| c.eq_ignore_ascii_case(cat));
            cat_btns.push(
                button(text(cat.clone()).font(self.skin.font).size((self.skin.text_size - 1.0).max(10.0)))
                    .padding([2.0, 6.0])
                    .style(flat_btn_style(&self.skin, active))
                    .on_press((self.on_category)(Some(cat.clone())))
                    .into(),
            );
        }
        let cat_row = row(cat_btns).spacing(3.0).width(Length::Fill);

        // Filtered item list
        let mut list_rows: Vec<Element<'a, M, R>> = Vec::with_capacity(filtered.len().max(1));
        if filtered.is_empty() {
            if !self.empty_label.is_empty() {
                list_rows.push(
                    container(
                        text(self.empty_label)
                            .font(self.skin.font)
                            .size(self.skin.text_size)
                            .color(self.skin.muted_text_color),
                    )
                    .padding([4.0, 8.0])
                    .into(),
                );
            }
        } else {
            for (idx, item) in filtered.into_iter().enumerate() {
                let is_selected = self.selected == Some(item.id);
                let label_line: Element<'a, M, R> = if let Some(sub) = &item.subtitle {
                    row![
                        text(&item.label).font(self.skin.font).size(self.skin.text_size).width(Length::Fill),
                        text(sub)
                            .font(self.skin.font)
                            .size((self.skin.text_size - 1.5).max(10.0))
                            .color(self.skin.muted_text_color),
                    ]
                    .spacing(6.0)
                    .align_y(alignment::Vertical::Center)
                    .into()
                } else {
                    text(&item.label).font(self.skin.font).size(self.skin.text_size).into()
                };

                list_rows.push(
                    button(label_line)
                        .width(Length::Fill)
                        .height(Length::Fixed(self.skin.row_height))
                        .padding([2.0, 6.0])
                        .style(row_btn_style(&self.skin, is_selected, idx % 2 == 1))
                        .on_press((self.on_select)(item.id))
                        .into(),
                );
            }
        }

        let body = column![
            search,
            cat_row,
            scrollable(column(list_rows).spacing(1.0).width(Length::Fill)).height(Length::Fill),
        ]
        .spacing(4.0)
        .width(Length::Fill)
        .height(Length::Fill);

        let skin = self.skin;
        let content =
            container(body).width(self.width).height(self.height).padding(4.0).style(move |_| panel_box_style(&skin));

        ProbeWrap::new(self.key, probe_label, content).into()
    }
}

#[cfg(test)]
#[path = "editor_tests.rs"]
mod tests;
