//! The UI and graphics threads share this recursive lock while copying a frame. Input callbacks
//! can enter it again while processing an event. Acquire it before the world read lock.

use std::cell::Cell;
use std::marker::PhantomData;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::OnceLock;

use ee_base::ts::{EeTsSection, PlatHost};

fn section() -> &'static EeTsSection {
    // The frame boundary lives for the process, independent of the UI manager and its forms.
    static COPY: OnceLock<EeTsSection> = OnceLock::new();
    COPY.get_or_init(|| EeTsSection::new(&PlatHost))
}

/// A single acquisition. The thread that entered the section must also release it.
#[must_use = "keep the guard alive while accessing UI data"]
pub struct FrameGuard(PhantomData<*mut ()>);

impl FrameGuard {
    pub fn hold() -> Self {
        enter();
        Self(PhantomData)
    }

    /// A render callback must not wait for a UI event that may itself be waiting for this frame.
    pub fn try_hold() -> Option<Self> {
        if section().try_enter(&PlatHost) {
            DEPTH.set(DEPTH.get() + 1);
            Some(Self(PhantomData))
        } else {
            None
        }
    }
}

impl Drop for FrameGuard {
    fn drop(&mut self) {
        leave();
    }
}

thread_local! {
    // The editor temporarily releases and retakes the current acquisition while pausing graphics.
    // Scoped guards and split callbacks must therefore share the same depth.
    static DEPTH: Cell<u32> = const { Cell::new(0) };
}

/// Begin a copy that finishes in another callback on this thread.
pub fn enter() {
    section().enter(&PlatHost);
    DEPTH.set(DEPTH.get() + 1);
}

/// End one acquisition on this thread.
pub fn leave() {
    let depth = DEPTH.get();
    assert!(depth != 0, "unpaired UI frame unlock");
    DEPTH.set(depth - 1);
    section().leave(&PlatHost);
}

static REDRAW: AtomicBool = AtomicBool::new(false);

/// Invalidate the current UI. The graphics thread copies once per frame, so requests coalesce.
pub fn request_redraw() {
    REDRAW.store(true, Ordering::Release);
}

/// Consume requests before copying the visible controls. Requests arriving during the copy
/// stay pending for the next frame.
pub fn take_redraw() -> bool {
    REDRAW.swap(false, Ordering::Acquire)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn requests_coalesce_and_a_request_during_copy_survives() {
        assert!(!take_redraw());
        request_redraw();
        request_redraw();
        assert!(take_redraw());
        assert!(!take_redraw());
        std::thread::spawn(request_redraw).join().unwrap();
        assert!(take_redraw());
        assert!(!take_redraw());
    }

    fn another_thread_can_enter() -> bool {
        std::thread::spawn(|| FrameGuard::try_hold().is_some()).join().unwrap()
    }

    #[test]
    fn frame_actions_and_nonblocking_reads_share_one_recursive_lock() {
        enter();
        let action = FrameGuard::hold();
        assert!(FrameGuard::try_hold().is_some());
        enter();
        leave();
        assert!(!another_thread_can_enter());
        drop(action);
        assert!(!another_thread_can_enter());
        leave();
        assert!(another_thread_can_enter());

        // Pausing graphics releases the lock inside the action, then retakes it before returning.
        let editor_action = FrameGuard::hold();
        leave();
        assert!(another_thread_can_enter());
        enter();
        assert!(!another_thread_can_enter());
        drop(editor_action);
        assert!(another_thread_can_enter());
    }
}
