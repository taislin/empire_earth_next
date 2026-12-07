//! One iced screen's runtime over the game's frame: [`Overlay::frame`] once a frame on the graphics thread.

use iced_core::{mouse, Event, Point, Size};
use iced_runtime::user_interface::{self, UserInterface};

use crate::probe::{Probe, Probed};
use crate::{Element, Renderer};

/// What a frame draws into (GX's back buffer; see `ee_render::gx::gx::OverlayTarget`).
pub struct Target<'a> {
    pub adapter: &'a wgpu::Adapter,
    pub device: &'a wgpu::Device,
    pub queue: &'a wgpu::Queue,
    pub view: &'a wgpu::TextureView,
    pub format: wgpu::TextureFormat,
    /// texels
    pub physical: (u32, u32),
    /// the game's pixels: the screen's layout size and the cursor's space
    pub logical: (u32, u32),
}

struct Gpu {
    device: wgpu::Device,
    format: wgpu::TextureFormat,
    renderer: Renderer,
}

/// A screen's runtime. `M` is its message.
pub struct Overlay<M> {
    gpu: Option<Gpu>,
    cache: Option<user_interface::Cache>,
    /// events since the last frame, each with the cursor to apply it at (`None`: the pointer's)
    events: Vec<(Event, Option<Point>)>,
    last_cursor: Option<Point>,
    probed: Vec<Probed>,
    default_font: iced_core::Font,
    default_text_size: f32,
    _message: std::marker::PhantomData<fn() -> M>,
}

impl<M> Overlay<M> {
    pub fn new(default_font: iced_core::Font, default_text_size: f32) -> Self {
        Overlay {
            gpu: None,
            cache: None,
            events: Vec::new(),
            last_cursor: None,
            probed: Vec::new(),
            default_font,
            default_text_size,
            _message: std::marker::PhantomData,
        }
    }

    /// Queues a platform event for the next frame, at the pointer.
    pub fn push(&mut self, event: Event) {
        self.events.push((event, None));
    }

    /// Queues events at `cursor` (the fixture's synthetic clicks), not at the pointer.
    pub fn push_at(&mut self, events: impl IntoIterator<Item = Event>, cursor: Point) {
        self.events.extend(events.into_iter().map(|e| (e, Some(cursor))));
    }

    /// The probed widgets of the last frame (the fixture's listing).
    pub fn probed(&self) -> &[Probed] {
        &self.probed
    }

    /// Forgets the widget tree's state (a screen that closes and opens again starts fresh).
    pub fn reset(&mut self) {
        self.cache = None;
        self.events.clear();
        self.last_cursor = None;
        self.probed.clear();
    }

    /// One frame: the screen (`view`, laid out at the target's logical size) gets the queued events, at `pointer`
    /// (the game's pointer in its pixels), and is drawn into the target. Returns the screen's messages.
    pub fn frame<'a>(
        &mut self,
        target: &Target<'_>,
        pointer: Point,
        view: impl FnOnce(Size) -> Element<'a, M>,
    ) -> Vec<M> {
        if self.gpu.as_ref().is_none_or(|g| g.device != *target.device || g.format != target.format) {
            let engine = iced_wgpu::Engine::new(
                target.adapter,
                target.device.clone(),
                target.queue.clone(),
                target.format,
                None,
                iced_graphics::Shell::headless(),
            );
            let renderer = Renderer::new(engine, self.default_font, iced_core::Pixels(self.default_text_size));
            self.gpu = Some(Gpu { device: target.device.clone(), format: target.format, renderer });
            self.cache = None;
        }
        let gpu = self.gpu.as_mut().expect("made above");
        let logical = Size::new(target.logical.0 as f32, target.logical.1 as f32);
        let scale = if target.logical.0 > 0 { target.physical.0 as f32 / target.logical.0 as f32 } else { 1.0 };

        let mut events = std::mem::take(&mut self.events);
        if self.last_cursor != Some(pointer) {
            events.insert(0, (Event::Mouse(mouse::Event::CursorMoved { position: pointer }), None));
            self.last_cursor = Some(pointer);
        }

        let cache = self.cache.take().unwrap_or_default();
        let mut ui = UserInterface::build(view(logical), logical, cache, &mut gpu.renderer);
        let mut messages = Vec::new();
        let mut clipboard = iced_core::clipboard::Null;
        // runs of events at the same cursor (a synthetic click is at its own)
        let mut start = 0;
        while start < events.len() {
            let at = events[start].1;
            let end = events[start..].iter().position(|e| e.1 != at).map_or(events.len(), |n| start + n);
            let run: Vec<Event> = events[start..end].iter().map(|e| e.0.clone()).collect();
            let cursor = mouse::Cursor::Available(at.unwrap_or(pointer));
            ui.update(&run, cursor, &mut gpu.renderer, &mut clipboard, &mut messages);
            start = end;
        }
        let mut probe = Probe::default();
        ui.operate(&gpu.renderer, &mut probe);
        self.probed = probe.found;
        let theme = iced_core::Theme::Dark;
        let style = iced_core::renderer::Style { text_color: iced_core::Color::WHITE };
        ui.draw(&mut gpu.renderer, &theme, &style, mouse::Cursor::Available(pointer));
        self.cache = Some(ui.into_cache());

        let viewport =
            iced_graphics::Viewport::with_physical_size(Size::new(target.physical.0, target.physical.1), scale);
        gpu.renderer.present(None, target.format, target.view, &viewport);
        messages
    }
}
