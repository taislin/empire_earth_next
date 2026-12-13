//! Winit owns the process main thread. The engine coordinator retains its thread-local
//! runtime and drains ordered input while physics and presentation run independently.
#![allow(non_snake_case)]
use crate::plat_ui::event::*;
use std::collections::VecDeque;
use std::ffi::CString;
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};
use winit::application::ApplicationHandler;
use winit::event::{DeviceEvent, DeviceId, WindowEvent};
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop, EventLoopProxy};
use winit::window::{Window, WindowId};

mod keyboard;
mod mouse;
#[cfg(windows)]
mod native;
mod services;
mod window;

#[derive(Default)]
struct State {
    window: Option<Arc<Window>>,
    clipboard: Option<arboard::Clipboard>,
    keyboard: keyboard::Keyboard,
    mouse: mouse::Mouse,
    #[cfg(windows)]
    minimized: bool,
}

type Command = Box<dyn FnOnce(&ActiveEventLoop, &mut State) + Send>;
enum UserEvent {
    Command(Command),
    Finished(i32),
}

static OWNER: Mutex<Option<(std::thread::ThreadId, EventLoopProxy<UserEvent>)>> = Mutex::new(None);
static LAST_ERROR: std::sync::LazyLock<Mutex<CString>> = std::sync::LazyLock::new(Default::default);

fn set_last_error(bytes: &[u8]) {
    let text = bytes.split(|&b| b == 0).next().unwrap_or_default();
    *LAST_ERROR.lock().unwrap() = CString::new(text).unwrap();
}

fn on_main<R: Send + 'static>(f: impl FnOnce(&ActiveEventLoop, &mut State) -> R + Send + 'static) -> Option<R> {
    let (owner, proxy) = OWNER.lock().unwrap().as_ref()?.clone();
    // Native callbacks must never block the thread that consumes this queue.
    if std::thread::current().id() == owner {
        return None;
    }
    let (send, recv) = mpsc::sync_channel(1);
    proxy
        .send_event(UserEvent::Command(Box::new(move |el, state| {
            let _ = send.send(f(el, state));
        })))
        .ok()?;
    recv.recv().ok()
}

/// Some surface APIs require creation on the window's thread.
pub fn dispatch_main<R: Send + 'static>(f: impl FnOnce() -> R + Send + 'static) -> Option<R> {
    on_main(move |_, _| f())
}

// Only copy the value payload across threads. Resolve the opaque window token and
// sample the game clock on the consuming thread, as with injected fixture input.
#[derive(Default)]
struct InputQueue(VecDeque<(u32, PlatEventData)>);
impl InputQueue {
    fn push(&mut self, event: PlatInputEvent) {
        self.0.push_back((event.event_type, event.data));
    }
    #[cfg(any(windows, test))]
    fn push_minimize_change(&mut self, previous: &mut bool, current: Option<bool>) {
        let Some(minimized) = current else { return };
        if *previous == minimized {
            return;
        }
        *previous = minimized;
        let mut event = PlatInputEvent::zeroed();
        event.event_type = if minimized { PLAT_EVENT_MINIMIZED } else { PLAT_EVENT_RESTORED };
        self.push(event);
    }
    fn poll(&mut self) -> Option<PlatInputEvent> {
        let (event_type, data) = self.0.pop_front()?;
        Some(PlatInputEvent {
            event_type,
            data,
            time: crate::plat_core::time::PlatTimeMilliseconds(),
            window: window::token().cast(),
        })
    }
}
static INPUT: Mutex<InputQueue> = Mutex::new(InputQueue(VecDeque::new()));

struct App {
    state: State,
    start: Option<Box<dyn FnOnce() -> i32 + Send>>,
    worker: Option<std::thread::JoinHandle<()>>,
    code: i32,
    redraw: fn(),
    next_frame: Instant,
}

impl ApplicationHandler<UserEvent> for App {
    fn resumed(&mut self, el: &ActiveEventLoop) {
        let Some(start) = self.start.take() else { return };
        let proxy = OWNER.lock().unwrap().as_ref().unwrap().1.clone();
        el.listen_device_events(winit::event_loop::DeviceEvents::WhenFocused);
        match std::thread::Builder::new().name("game".into()).stack_size(16 * 1024 * 1024).spawn(move || {
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(start));
            let _ = proxy.send_event(UserEvent::Finished(result.unwrap_or(1)));
        }) {
            Ok(worker) => self.worker = Some(worker),
            Err(error) => {
                eprintln!("Cannot start game thread: {error}");
                el.exit();
            }
        }
    }
    fn user_event(&mut self, el: &ActiveEventLoop, event: UserEvent) {
        match event {
            UserEvent::Command(cmd) => cmd(el, &mut self.state),
            UserEvent::Finished(code) => {
                self.code = code;
                el.exit();
            }
        }
    }
    fn window_event(&mut self, _: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
        if self.state.window.as_ref().is_none_or(|w| w.id() != id) {
            return;
        }
        let mut out = PlatInputEvent::zeroed();
        out.event_type = match event {
            WindowEvent::RedrawRequested => {
                (self.redraw)();
                return;
            }
            WindowEvent::CloseRequested => PLAT_EVENT_CLOSE,
            WindowEvent::Focused(true) => PLAT_EVENT_FOCUS_GAINED,
            WindowEvent::Focused(false) => PLAT_EVENT_FOCUS_LOST,
            #[cfg(not(windows))]
            WindowEvent::Occluded(true) => PLAT_EVENT_MINIMIZED,
            #[cfg(not(windows))]
            WindowEvent::Occluded(false) => PLAT_EVENT_RESTORED,
            WindowEvent::Resized(size) => {
                window::resized(size);
                out.data = PlatSizeData { width: size.width as i32, height: size.height as i32 }.into();
                PLAT_EVENT_RESIZED
            }
            _ => PLAT_EVENT_NONE,
        };
        // Win32 delivers WM_SIZE as Resized, including minimize and restore.
        // Query IsIconic on the window thread before locking the input queue.
        #[cfg(windows)]
        let minimized = if out.event_type == PLAT_EVENT_RESIZED {
            self.state.window.as_ref().and_then(|w| w.is_minimized())
        } else {
            None
        };
        let keys = self.state.keyboard.event(&event);
        let mouse = self.state.mouse.event(&event, self.state.keyboard.modifiers());
        let mut q = INPUT.lock().unwrap();
        if out.event_type != PLAT_EVENT_NONE {
            q.push(out)
        }
        #[cfg(windows)]
        q.push_minimize_change(&mut self.state.minimized, minimized);
        for e in keys.into_iter().chain(mouse) {
            q.push(e)
        }
    }
    fn device_event(&mut self, _: &ActiveEventLoop, _: DeviceId, event: DeviceEvent) {
        if self.state.window.is_none() {
            return;
        }
        for e in self.state.mouse.device(&event, self.state.keyboard.modifiers()) {
            INPUT.lock().unwrap().push(e);
        }
    }
    fn about_to_wait(&mut self, el: &ActiveEventLoop) {
        if let Some(w) = &self.state.window {
            let now = Instant::now();
            if now >= self.next_frame {
                w.request_redraw();
                self.next_frame = now + Duration::from_millis(4);
            }
            el.set_control_flow(ControlFlow::WaitUntil(self.next_frame));
        } else {
            el.set_control_flow(ControlFlow::Wait)
        }
    }
}

/// Enter once for a desktop game. Headless simulations bypass the event loop.
pub fn run(start: impl FnOnce() -> i32 + Send + 'static, redraw: fn()) -> i32 {
    let mut builder = EventLoop::<UserEvent>::with_user_event();
    #[cfg(windows)]
    native::configure(&mut builder);
    let el = match builder.build() {
        Ok(el) => el,
        Err(e) => {
            eprintln!("Window system unavailable: {e}");
            return 1;
        }
    };
    *OWNER.lock().unwrap() = Some((std::thread::current().id(), el.create_proxy()));
    let mut app = App {
        state: State::default(),
        start: Some(Box::new(start)),
        worker: None,
        code: 1,
        redraw,
        next_frame: Instant::now(),
    };
    let result = el.run_app(&mut app);
    OWNER.lock().unwrap().take();
    window::reset();
    if let Err(error) = result {
        eprintln!("Window loop failed: {error}");
        return 1;
    }
    if let Some(worker) = app.worker {
        let _ = worker.join();
    }
    app.code
}

/// Entry points used by the engine and renderer.
pub mod exports {
    pub use super::mouse::*;
    pub use super::services::{clipboard_text, open_url, set_clipboard_text, PlatWindowSetAppName};
    pub use super::window::*;
    use super::*;
    use crate::plat_core::message::PlatMessageSetHandler;
    pub fn PlatWindowSystemStart() -> i32 {
        PlatMessageSetHandler(Some(services::show_message));
        1
    }
    pub fn PlatWindowSystemStop() {
        PlatMessageSetHandler(None);
        INPUT.lock().unwrap().0.clear();
    }
    pub fn PlatWindowLastError() -> CString {
        LAST_ERROR.lock().unwrap().clone()
    }
    pub fn PlatWindowPollEvent(out: &mut PlatInputEvent) -> i32 {
        if let Some(e) = INPUT.lock().unwrap().poll() {
            *out = e;
            1
        } else {
            0
        }
    }
    pub fn PlatKeyIsToggled(key: u32) -> i32 {
        on_main(move |_, s| i32::from(s.keyboard.toggled(key))).unwrap_or_default()
    }
    pub fn PlatTextInputStart(_: *mut PlatWindow, x: i32, y: i32, width: i32, height: i32) {
        on_main(move |_, s| {
            if let Some(w) = &s.window {
                w.set_ime_allowed(true);
                if width > 0 && height > 0 {
                    w.set_ime_cursor_area(
                        winit::dpi::PhysicalPosition::new(x, y),
                        winit::dpi::PhysicalSize::new(width as u32, height as u32),
                    );
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn input_order_survives_ime_fragments_focus_and_close() {
        let mut queue = InputQueue::default();
        let mut keyboard = keyboard::Keyboard::default();
        let commit = WindowEvent::Ime(winit::event::Ime::Commit("界".repeat(22)));
        for event in keyboard.event(&commit) {
            queue.push(event);
        }
        for tag in [PLAT_EVENT_FOCUS_LOST, PLAT_EVENT_CLOSE] {
            let mut event = PlatInputEvent::zeroed();
            event.event_type = tag;
            queue.push(event);
        }
        for expected in [PLAT_EVENT_TEXT, PLAT_EVENT_TEXT, PLAT_EVENT_FOCUS_LOST, PLAT_EVENT_CLOSE] {
            assert_eq!(queue.poll().unwrap().event_type, expected);
        }
        assert!(queue.poll().is_none());
    }

    #[test]
    fn windows_resize_preserves_size_events_and_emits_each_minimize_and_restore_once() {
        let mut queue = InputQueue::default();
        let mut minimized = false;
        for state in [Some(false), Some(true), Some(true), None, Some(false), Some(false)] {
            let mut resize = PlatInputEvent::zeroed();
            resize.event_type = PLAT_EVENT_RESIZED;
            queue.push(resize);
            queue.push_minimize_change(&mut minimized, state);
        }
        for tag in [
            PLAT_EVENT_RESIZED,
            PLAT_EVENT_RESIZED,
            PLAT_EVENT_MINIMIZED,
            PLAT_EVENT_RESIZED,
            PLAT_EVENT_RESIZED,
            PLAT_EVENT_RESIZED,
            PLAT_EVENT_RESTORED,
            PLAT_EVENT_RESIZED,
        ] {
            assert_eq!(queue.poll().unwrap().event_type, tag);
        }
        assert!(queue.poll().is_none());
        assert!(!minimized);
    }

    #[test]
    fn headless_dispatch_has_no_window_owner() {
        assert_eq!(dispatch_main(|| 42), None);
        assert_eq!(exports::PlatKeyIsToggled(0), 0);
    }
}
