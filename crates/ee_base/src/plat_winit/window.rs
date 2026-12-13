//! One game window. Only the event loop owns the OS window. The render thread
//! reads its client extent and native handles without waiting on the UI pump.

use std::ffi::c_int;
use std::ptr;
use std::sync::{Arc, Mutex};

use raw_window_handle::{HasDisplayHandle, HasWindowHandle, RawDisplayHandle, RawWindowHandle};
use winit::dpi::{LogicalPosition, LogicalSize, PhysicalSize};
#[cfg(target_os = "macos")]
use winit::platform::macos::WindowExtMacOS;
#[cfg(not(target_os = "macos"))]
use winit::window::Fullscreen;
use winit::window::{Icon, Window, WindowAttributes, WindowLevel};

use super::{on_main, services, set_last_error};
use crate::plat_ui::window::*;

/// Opaque identity shared with game input events. The static token contains no OS
/// resources and cannot keep the window alive after the event loop drops it.
pub struct PlatWindow(Mutex<Option<Snapshot>>);

struct Snapshot {
    size: PhysicalSize<u32>,
    native: Option<Native>,
    fullscreen: bool,
    fixed: bool,
    restore_x11_topmost: bool,
}

static WINDOW: PlatWindow = PlatWindow(Mutex::new(None));

fn snapshot() -> std::sync::MutexGuard<'static, Option<Snapshot>> {
    WINDOW.0.lock().unwrap_or_else(|e| e.into_inner())
}

/// Identity of the one platform window while its snapshot exists, or null.
/// This token is opaque and does not keep native window resources alive.
pub fn token() -> *mut PlatWindow {
    if snapshot().is_some() {
        ptr::from_ref(&WINDOW).cast_mut()
    } else {
        ptr::null_mut()
    }
}

pub(super) fn reset() {
    *snapshot() = None;
}

pub(super) fn resized(size: PhysicalSize<u32>) {
    if let Some(info) = snapshot().as_mut() {
        info.size = size;
    }
}

// Capture on the event thread, including Win32 and AppKit, which restrict access
// to the window's owning thread. These addresses are borrowed until window teardown.
#[derive(Clone, Copy)]
struct Native {
    kind: i32,
    display: usize,
    window: usize,
}

impl Native {
    fn read(window: &Window) -> Option<Self> {
        let display = window.display_handle().ok()?.as_raw();
        let handle = window.window_handle().ok()?.as_raw();
        Self::from_handles(display, handle)
    }

    fn from_handles(display: RawDisplayHandle, handle: RawWindowHandle) -> Option<Self> {
        let (kind, display, window) = match (display, handle) {
            (RawDisplayHandle::Windows(_), RawWindowHandle::Win32(w)) => {
                (PLAT_NATIVE_WIN32, w.hinstance.map_or(0, |value| value.get() as usize), w.hwnd.get() as usize)
            }
            (RawDisplayHandle::Xlib(d), RawWindowHandle::Xlib(w)) if w.window != 0 => {
                (PLAT_NATIVE_X11, d.display?.as_ptr().expose_provenance(), w.window as usize)
            }
            (RawDisplayHandle::Wayland(d), RawWindowHandle::Wayland(w)) => {
                (PLAT_NATIVE_WAYLAND, d.display.as_ptr().expose_provenance(), w.surface.as_ptr().expose_provenance())
            }
            (RawDisplayHandle::AppKit(_), RawWindowHandle::AppKit(w)) => {
                (PLAT_NATIVE_APPKIT, 0, w.ns_view.as_ptr().expose_provenance())
            }
            _ => return None,
        };
        Some(Self { kind, display, window })
    }

    fn export(self) -> PlatNativeWindow {
        PlatNativeWindow {
            kind: self.kind,
            display: ptr::with_exposed_provenance_mut(self.display),
            window: ptr::with_exposed_provenance_mut(self.window),
        }
    }
}

#[cfg(not(windows))]
include!(concat!(env!("OUT_DIR"), "/game_icon.rs"));

#[cfg(not(windows))]
fn game_icon() -> Option<Icon> {
    let size = u32::try_from(GAME_ICON_SIZE).ok()?;
    let mut pixels = GAME_ICON_BGRA.to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
    }
    Icon::from_rgba(pixels, size, size).ok()
}

#[cfg(windows)]
fn game_icon() -> Option<Icon> {
    use winit::platform::windows::IconExtWindows;
    let id = u16::try_from(services::icon_resource()).ok()?;
    Icon::from_resource(id, None).ok()
}

fn attributes(
    title: String,
    position: Option<LogicalPosition<i32>>,
    size: LogicalSize<i32>,
    flags: u32,
) -> WindowAttributes {
    let icon = game_icon();
    #[cfg(windows)]
    let taskbar = icon.clone();
    let mut attrs = Window::default_attributes()
        .with_title(if title.is_empty() { services::app_name() } else { title })
        .with_inner_size(size)
        .with_decorations(flags & PLAT_WINDOW_BORDERLESS == 0)
        .with_resizable(flags & PLAT_WINDOW_RESIZABLE != 0)
        .with_visible(flags & PLAT_WINDOW_HIDDEN == 0)
        .with_window_icon(icon);
    #[cfg(windows)]
    {
        use winit::platform::windows::WindowAttributesExtWindows;
        attrs = attrs.with_taskbar_icon(taskbar).with_class_name(services::app_name());
    }
    if let Some(position) = position {
        attrs = attrs.with_position(position);
    }
    if flags & PLAT_WINDOW_TOPMOST != 0 {
        attrs = attrs.with_window_level(WindowLevel::AlwaysOnTop);
    }
    #[cfg(not(target_os = "macos"))]
    if flags & PLAT_WINDOW_FULLSCREEN != 0 {
        attrs = attrs.with_fullscreen(Some(Fullscreen::Borderless(None)));
    }
    attrs
}

fn create(
    title: String,
    position: Option<LogicalPosition<i32>>,
    size: LogicalSize<i32>,
    flags: u32,
) -> *mut PlatWindow {
    if size.width <= 0 || size.height <= 0 {
        set_last_error(b"window dimensions must be positive");
        return ptr::null_mut();
    }
    let fullscreen = flags & PLAT_WINDOW_FULLSCREEN != 0;
    if crate::plat_core::sim::sim_display_size().is_some() {
        // EE-SIM opens a hidden client for layout. It has no desktop, event loop
        // or graphics surface, and its display scale is always one.
        *snapshot() = Some(Snapshot {
            size: size.to_physical(1.0),
            native: None,
            fullscreen,
            fixed: false,
            restore_x11_topmost: false,
        });
        return token();
    }
    let created = on_main(move |el, state| {
        if state.window.is_some() {
            set_last_error(b"the game window already exists");
            return false;
        }
        let window = match el.create_window(attributes(title, position, size, flags)) {
            Ok(window) => Arc::new(window),
            Err(error) => {
                set_last_error(error.to_string().as_bytes());
                return false;
            }
        };
        #[cfg(target_os = "macos")]
        if fullscreen {
            window.set_simple_fullscreen(true);
        }
        #[cfg(windows)]
        super::native::attach(&window);
        let native = Native::read(&window);
        *snapshot() = Some(Snapshot {
            size: window.inner_size(),
            native,
            fullscreen,
            fixed: false,
            restore_x11_topmost: flags & PLAT_WINDOW_TOPMOST != 0
                && native.is_some_and(|handle| handle.kind == PLAT_NATIVE_X11),
        });
        state.window = Some(window);
        true
    });
    if created == Some(true) {
        token()
    } else {
        if created.is_none() {
            set_last_error(b"the window event loop is unavailable");
        }
        ptr::null_mut()
    }
}

pub fn PlatWindowCreate(title: &str, width: i32, height: i32, flags: u32) -> *mut PlatWindow {
    create(title.to_owned(), None, LogicalSize::new(width, height), flags)
}

pub fn PlatWindowCreateAt(title: &str, x: i32, y: i32, width: i32, height: i32, flags: u32) -> *mut PlatWindow {
    create(title.to_owned(), Some(LogicalPosition::new(x, y)), LogicalSize::new(width, height), flags)
}

/// Release any graphics surface before destroying its window. A null token is accepted.
pub fn PlatWindowDestroy(window: *mut PlatWindow) {
    if !window.is_null() && window == token() {
        if crate::plat_core::sim::sim_display_size().is_some() {
            reset();
            return;
        }
        on_main(|_, state| {
            reset();
            state.window = None;
        });
    }
}

fn with_window<R: Send + 'static>(f: impl FnOnce(&Window) -> R + Send + 'static) -> Option<R> {
    if crate::plat_core::sim::sim_display_size().is_some() {
        return None;
    }
    on_main(move |_, state| state.window.as_deref().map(f)).flatten()
}

pub fn PlatWindowShow(_window: *mut PlatWindow, show: c_int) {
    with_window(move |window| {
        window.set_visible(show != 0);
        // X11 window managers may forget the above hint on unmap. An initially
        // hidden window also needs the hint after its first map.
        if show != 0 && snapshot().as_ref().is_some_and(|info| info.restore_x11_topmost) {
            window.set_window_level(WindowLevel::AlwaysOnTop);
        }
    });
}

pub fn PlatWindowSetFullscreen(_window: *mut PlatWindow, fullscreen: c_int) -> c_int {
    let enabled = fullscreen != 0;
    if crate::plat_core::sim::sim_display_size().is_some() {
        if let Some(info) = snapshot().as_mut() {
            info.fullscreen = enabled;
            return 1;
        }
        return 0;
    }
    with_window(move |window| {
        // Use a desktop-sized window without changing the display mode. On macOS
        // simple fullscreen avoids switching Spaces while initializing the renderer.
        #[cfg(target_os = "macos")]
        if window.simple_fullscreen() != enabled && !window.set_simple_fullscreen(enabled) {
            return 0;
        }
        #[cfg(not(target_os = "macos"))]
        window.set_fullscreen(enabled.then_some(Fullscreen::Borderless(None)));
        if let Some(info) = snapshot().as_mut() {
            info.fullscreen = enabled;
        }
        1
    })
    .unwrap_or(0)
}

pub fn PlatWindowSetFixedSize(_window: *mut PlatWindow, fixed: c_int) {
    if let Some(info) = snapshot().as_mut() {
        info.fixed = fixed != 0;
    }
}

pub fn PlatWindowSetSize(_window: *mut PlatWindow, width: i32, height: i32) {
    if width <= 0 || height <= 0 {
        return;
    }
    // Mode changes affect only the render resolution while the user owns
    // the window size or a fullscreen transition is still in flight.
    let size = LogicalSize::new(width, height);
    {
        let mut current = snapshot();
        let Some(info) = current.as_mut() else { return };
        if info.fixed || info.fullscreen {
            return;
        }
        if crate::plat_core::sim::sim_display_size().is_some() {
            info.size = size.to_physical(1.0);
            return;
        }
    }
    with_window(move |window| {
        if window.fullscreen().is_some() {
            return;
        }
        if let Some(size) = window.request_inner_size(size) {
            resized(size);
        }
    });
}

pub fn PlatWindowGetPosition(_window: *mut PlatWindow) -> (i32, i32) {
    let pos = with_window(|w| w.inner_position().ok().map(|p| p.to_logical::<i32>(w.scale_factor())))
        .flatten()
        .unwrap_or_default();
    (pos.x, pos.y)
}

pub fn PlatWindowMinimize(_window: *mut PlatWindow) {
    with_window(|window| window.set_minimized(true));
}

pub fn PlatWindowRaise(_window: *mut PlatWindow) {
    with_window(|window| {
        window.set_minimized(false);
        window.focus_window();
    });
}

pub fn PlatWindowGetClientSize(_window: *mut PlatWindow) -> (i32, i32) {
    let size = snapshot().as_ref().map(|info| info.size).unwrap_or_default();
    (size.width as i32, size.height as i32)
}

fn display_size(primary: bool, logical: bool) -> Option<(i32, i32)> {
    if let Some(size) = crate::plat_core::sim::sim_display_size() {
        return Some(size);
    }
    on_main(move |el, state| {
        let monitor = if primary { None } else { state.window.as_ref().and_then(|window| window.current_monitor()) }
            .or_else(|| el.primary_monitor())
            .or_else(|| el.available_monitors().next())?;
        let size = monitor.size();
        if logical {
            let size = size.to_logical::<i32>(monitor.scale_factor());
            Some((size.width, size.height))
        } else {
            Some((size.width as i32, size.height as i32))
        }
    })
    .flatten()
}

/// A null window selects the primary display.
pub fn PlatWindowGetDisplaySize(window: *mut PlatWindow) -> Option<(i32, i32)> {
    display_size(window.is_null(), false)
}

/// A null window selects the primary display.
pub fn PlatWindowGetDisplayLogicalSize(window: *mut PlatWindow) -> Option<(i32, i32)> {
    display_size(window.is_null(), true)
}

/// The renderer borrows these handles for the lifetime of the active window.
pub fn PlatWindowGetNative(window: *mut PlatWindow) -> Option<PlatNativeWindow> {
    let native = snapshot().as_ref().and_then(|info| info.native);
    if window.is_null() || native.is_none() {
        set_last_error(b"no native handle for this window");
        return None;
    }
    native.map(Native::export)
}

#[cfg(test)]
mod tests {
    use super::*;
    use raw_window_handle::{
        AppKitDisplayHandle, AppKitWindowHandle, WaylandDisplayHandle, WaylandWindowHandle, Win32WindowHandle,
        WindowsDisplayHandle, XlibDisplayHandle, XlibWindowHandle,
    };
    use std::num::NonZeroIsize;
    use std::ptr::NonNull;

    #[test]
    fn desktop_modes_preserve_logical_bounds_visibility_and_window_level() {
        let size = LogicalSize::new(1024, 768);
        let origin = LogicalPosition::new(-1024, 40);
        let popup = attributes(
            "Game".into(),
            Some(origin),
            size,
            PLAT_WINDOW_BORDERLESS | PLAT_WINDOW_TOPMOST | PLAT_WINDOW_HIDDEN,
        );
        assert_eq!(popup.title, "Game");
        assert_eq!(popup.position, Some(origin.into()));
        assert_eq!(popup.inner_size, Some(size.into()));
        assert_eq!(popup.window_level, WindowLevel::AlwaysOnTop);
        assert!(!popup.decorations && !popup.visible && !popup.resizable);
        assert!(popup.fullscreen.is_none());

        let desktop = attributes("Game".into(), None, size, PLAT_WINDOW_RESIZABLE);
        assert!(desktop.position.is_none());
        assert!(desktop.visible && desktop.decorations && desktop.resizable);
        assert_eq!(desktop.window_level, WindowLevel::Normal);
        #[cfg(not(target_os = "macos"))]
        assert!(matches!(
            attributes("Game".into(), None, size, PLAT_WINDOW_FULLSCREEN).fullscreen,
            Some(Fullscreen::Borderless(None))
        ));
    }

    #[test]
    fn native_handles_keep_the_display_and_surface_distinct() {
        let (mut a, mut b) = (0u8, 0u8);
        let display = NonNull::from(&mut a).cast();
        let surface = NonNull::from(&mut b).cast();
        let export = |d, w| Native::from_handles(d, w).unwrap().export();
        let wayland = export(WaylandDisplayHandle::new(display).into(), WaylandWindowHandle::new(surface).into());
        assert_eq!(wayland.kind, PLAT_NATIVE_WAYLAND);
        assert_eq!(wayland.display, display.as_ptr());
        assert_eq!(wayland.window, surface.as_ptr());

        let x11 = export(XlibDisplayHandle::new(Some(display), 0).into(), XlibWindowHandle::new(42).into());
        assert_eq!(x11.kind, PLAT_NATIVE_X11);
        assert_eq!(x11.display, display.as_ptr());
        assert_eq!(x11.window.addr(), 42);
        assert!(
            Native::from_handles(XlibDisplayHandle::new(None, 0).into(), XlibWindowHandle::new(42).into()).is_none()
        );
        assert!(
            Native::from_handles(WaylandDisplayHandle::new(display).into(), XlibWindowHandle::new(42).into()).is_none()
        );

        let mut handle = Win32WindowHandle::new(NonZeroIsize::new(99).unwrap());
        handle.hinstance = NonZeroIsize::new(37);
        let win32 = export(WindowsDisplayHandle::new().into(), handle.into());
        assert_eq!((win32.kind, win32.display.addr(), win32.window.addr()), (PLAT_NATIVE_WIN32, 37, 99));

        let apple = export(AppKitDisplayHandle::new().into(), AppKitWindowHandle::new(surface).into());
        assert_eq!(apple.kind, PLAT_NATIVE_APPKIT);
        assert!(apple.display.is_null());
        assert_eq!(apple.window, surface.as_ptr());
    }

    #[test]
    fn headless_client_tracks_size_without_a_display_or_event_loop() {
        use crate::plat_core::sim::{gPlatSimMode, SIM_DISPLAY_SIZE};

        let _guard = crate::plat_core::test_globals();
        gPlatSimMode.set(1);
        let window = PlatWindowCreate("", 800, 600, PLAT_WINDOW_HIDDEN);
        assert!(!window.is_null());
        assert_eq!(token(), window);
        assert_eq!(PlatWindowGetDisplaySize(ptr::null_mut()), Some(SIM_DISPLAY_SIZE));
        assert_eq!(PlatWindowGetDisplayLogicalSize(window), Some(SIM_DISPLAY_SIZE));
        PlatWindowSetFixedSize(window, 1);
        PlatWindowSetSize(window, 320, 200);
        assert_eq!(PlatWindowGetClientSize(window), (800, 600));
        PlatWindowSetFixedSize(window, 0);
        assert_eq!(PlatWindowSetFullscreen(window, 1), 1);
        PlatWindowSetSize(window, 640, 480);
        assert_eq!(PlatWindowGetClientSize(window), (800, 600));
        PlatWindowSetFullscreen(window, 0);
        PlatWindowSetSize(window, 1024, 768);
        assert_eq!(PlatWindowGetClientSize(window), (1024, 768));
        PlatWindowDestroy(window);
        assert!(token().is_null());
        gPlatSimMode.set(0);
    }
}
