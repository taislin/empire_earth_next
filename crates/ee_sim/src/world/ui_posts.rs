//! Non-owning access to the UI's existing TS queue. A second staging queue would
//! reorder selection changes relative to game posts and the queue-done barrier.
use ee_base::ts::{EeTsThread, PlatHost};
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Mutex, RwLock, Weak};

/// A chat log line (`EEChatLogEntry`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChatLogEntry {
    pub colour: [f32; 3],
    /// The sender (empty: a game message).
    pub name: Vec<u8>,
    pub text: Vec<u8>,
    /// The line's kind (2: not logged; the caller filters).
    pub kind: u32,
    pub time: u32,
}

/// The chat log's display time (`gWorldTable.GetLongValue(kWorldChatLogDisplayTime)`).
pub fn chat_time() -> u32 {
    ee_data::tables::ee_data_world_entry(ee_data::world_constants::EEWorldConstant::kWorldChatLogDisplayTime as u32)
        .mLongValue as u32
}

/// Borrow the producer's bytes only until a live queue is available.
pub struct ChatMessage<'a> {
    pub colour: [f32; 3],
    pub name: &'a [u8],
    pub text: &'a [u8],
    pub time: u32,
    pub kind: u32,
}

impl<'a> ChatMessage<'a> {
    pub fn announcement(colour: [f32; 3], name: &'a [u8], text: &'a [u8]) -> Self {
        Self { colour, name, text, time: chat_time().wrapping_mul(2), kind: 0 }
    }

    pub fn insurance(colour: [f32; 3], text: &'a [u8]) -> Self {
        Self { colour, name: b"", text, time: 5000, kind: 2 }
    }
}

impl From<ChatMessage<'_>> for ChatLogEntry {
    /// UI messages originally copy C strings, including their first-NUL cutoff.
    fn from(line: ChatMessage<'_>) -> Self {
        let bytes = |v: &[u8]| v.split(|&b| b == 0).next().unwrap_or_default().to_vec();
        Self { colour: line.colour, name: bytes(line.name), text: bytes(line.text), time: line.time, kind: line.kind }
    }
}

/// The UI queue and chat producers exchange only nonzero keys. Retain the
/// payload until dispatch consumes it, even across a UI replacement.
#[derive(Debug, Default)]
struct PendingChat {
    last: usize,
    entries: std::collections::BTreeMap<usize, ChatLogEntry>,
}

impl PendingChat {
    fn insert(&mut self, line: ChatLogEntry) -> usize {
        self.last = self.last.checked_add(1).expect("chat entry IDs");
        self.entries.insert(self.last, line);
        self.last
    }
}

/// Only the game retains the endpoint for the lifetime of a UI. A post may
/// complete during teardown, but must not enter the replacement UI's queue.
#[derive(Debug, Default)]
pub struct UiRegistration {
    target: RwLock<Weak<UiPosts>>,
    pending: Mutex<PendingChat>,
    group: RwLock<Weak<PanelReset>>,
}

/// The current main group owns this flag. An old simulation update can never
/// reset the replacement group, even when both panels belong to the same UI.
#[derive(Debug, Default)]
pub struct PanelReset(AtomicBool);

impl PanelReset {
    pub fn set(&self, value: bool) {
        self.0.store(value, Ordering::Release);
    }

    pub fn pending(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

impl UiRegistration {
    pub fn register_panel(&self, reset: &Arc<PanelReset>) {
        *self.group.write().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(reset);
    }

    pub fn reset_panel(&self) {
        if let Some(flag) = self.group.read().unwrap_or_else(|e| e.into_inner()).upgrade() {
            flag.set(true);
        }
    }

    /// Consume this delivery once. The pending lock is never held while
    /// showing the line, appending it to the saved log or calling the UI.
    pub fn take_chat(&self, key: usize) -> Option<ChatLogEntry> {
        self.pending.lock().unwrap().entries.remove(&key)
    }

    pub fn post_chat(&self, message: ChatMessage<'_>) {
        let Some(ui) = self.current().filter(|ui| ui.thread.is_some()) else { return };
        let line = ChatLogEntry::from(message);
        let key = self.pending.lock().unwrap().insert(line);
        // Release all payload and registration locks before taking the queue lock.
        ui.post(0x418, key);
    }

    pub fn register(&self, posts: &Arc<UiPosts>) {
        *self.target.write().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(posts);
    }

    pub fn unregister(&self, posts: &Arc<UiPosts>) {
        let mut current = self.target.write().unwrap_or_else(|e| e.into_inner());
        if current.ptr_eq(&Arc::downgrade(posts)) {
            *current = Weak::new();
        }
    }

    /// Release the registration lock before acquiring either TS queue lock.
    pub fn current(&self) -> Option<Arc<UiPosts>> {
        self.target.read().unwrap_or_else(|e| e.into_inner()).upgrade()
    }
}
#[derive(Default)]
pub struct Endpoint<T>(RwLock<Weak<T>>);

impl<T> std::fmt::Debug for Endpoint<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("Endpoint").field(&self.0).finish()
    }
}

impl<T> Endpoint<T> {
    pub fn register(&self, owner: &Arc<T>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(owner);
    }

    pub fn unregister(&self, owner: &Arc<T>) {
        let mut current = self.0.write().unwrap_or_else(|e| e.into_inner());
        if current.ptr_eq(&Arc::downgrade(owner)) {
            *current = Weak::new();
        }
    }

    /// Release the registration lock before using the endpoint.
    pub fn current(&self) -> Option<Arc<T>> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).upgrade()
    }
}

/// The UI manager and the scenario editor's Units tab have different lifetimes.
/// Read their actual flags even when the arena is already borrowed.
#[derive(Debug, Default)]
pub struct EditorRegistration {
    pub mode: Endpoint<AtomicBool>,
    pub hover: Endpoint<AtomicI32>,
}

impl EditorRegistration {
    pub fn in_editor(&self) -> bool {
        self.mode.current().is_some_and(|active| active.load(Ordering::Acquire))
    }
    pub fn unit_under_mouse(&self) -> i32 {
        self.hover.current().map_or(-1, |id| id.load(Ordering::Acquire))
    }
}

#[derive(Default)]
pub struct UiPosts {
    thread: Option<Arc<EeTsThread>>,
    icon_pending: AtomicBool,
}

impl UiPosts {
    pub fn new(thread: Option<Arc<EeTsThread>>) -> Self {
        Self { thread, icon_pending: AtomicBool::new(false) }
    }

    fn post(&self, message: u32, arg: usize) {
        if let Some(thread) = &self.thread {
            thread.post(&PlatHost, message, core::ptr::without_provenance_mut(arg), core::ptr::null_mut(), true);
        }
    }

    /// JIT manufacturing and player changes post group refreshes in queue order.
    pub fn refresh_group(&self) {
        self.post(0x416, 0);
    }

    pub fn saved_group(&self, group: i64) {
        self.post(0x435, group as usize);
    }

    pub fn background_media(&self) {
        self.post(0x403, 0);
    }

    /// The game and all simulation producers compete for one outstanding refresh.
    pub fn icon_bar_once(&self) -> bool {
        if self.icon_pending.swap(true, Ordering::AcqRel) {
            return false;
        }
        self.post(0x424, 0);
        true
    }

    pub fn acknowledge_icon_bar(&self) {
        self.icon_pending.store(false, Ordering::Release);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::ts::{Scheduler, EE_TS_OK};

    #[test]
    fn editor_reads_live_owners_and_ignores_stale_teardown() {
        let editor = EditorRegistration::default();
        assert!(!editor.in_editor());
        assert_eq!(editor.unit_under_mouse(), -1);
        let mode = Arc::new(AtomicBool::new(false));
        let first = Arc::new(AtomicI32::new(-1));
        editor.mode.register(&mode);
        editor.hover.register(&first);
        mode.store(true, Ordering::Release);
        first.store(73, Ordering::Release);
        assert!(editor.in_editor());
        assert_eq!(editor.unit_under_mouse(), 73);
        let next = Arc::new(AtomicI32::new(0));
        editor.hover.register(&next);
        editor.hover.unregister(&first);
        assert_eq!(editor.unit_under_mouse(), 0);
        editor.hover.unregister(&next);
        assert_eq!(editor.unit_under_mouse(), -1);
        assert!(editor.in_editor());
        drop(mode);
        assert!(!editor.in_editor());
    }
    #[test]
    fn reset_follows_the_panel_and_never_keeps_it_alive() {
        let ui = UiRegistration::default();
        let old = Arc::new(PanelReset::default());
        let current = Arc::new(PanelReset::default());
        ui.register_panel(&old);
        ui.reset_panel();
        assert!(old.pending());
        old.set(false);
        ui.register_panel(&current);
        std::thread::scope(|s| s.spawn(|| ui.reset_panel()).join().unwrap());
        assert!(current.pending());
        assert!(!old.pending());
        drop(current);
        assert!(ui.group.read().unwrap().upgrade().is_none());
        ui.reset_panel();
    }

    #[test]
    fn posts_share_game_order_parameter_width_and_acknowledgement() {
        let scheduler = Scheduler::new();
        assert_eq!(scheduler.initialize(&PlatHost), EE_TS_OK);
        let thread = scheduler.current_arc(&PlatHost).unwrap();
        let game = Arc::new(UiPosts::new(Some(thread.clone())));
        let ui = UiRegistration::default();
        ui.register(&game);
        let sim = ui.current().unwrap();
        sim.saved_group(-1);
        thread.post(&PlatHost, 0x427, core::ptr::null_mut(), core::ptr::null_mut(), true);
        sim.refresh_group();
        sim.refresh_group();
        sim.background_media();
        assert!(sim.icon_bar_once());
        assert!(!game.icon_bar_once());
        sim.saved_group(7);
        for (id, arg) in [(0x435, usize::MAX), (0x427, 0), (0x416, 0), (0x416, 0), (0x403, 0), (0x424, 0), (0x435, 7)] {
            let (result, posted) = thread.receive(&PlatHost, &scheduler);
            assert_eq!(result, EE_TS_OK);
            let posted = posted.unwrap();
            assert_eq!((posted.message, posted.parameter1 as usize), (id, arg));
            assert!(posted.parameter2.is_null());
        }
        game.acknowledge_icon_bar();
        assert!(sim.icon_bar_once());
        assert_eq!(thread.receive(&PlatHost, &scheduler).1.unwrap().message, 0x424);
        scheduler.shutdown(&PlatHost);
    }

    #[test]
    fn posted_chat_is_owned_until_dispatch_and_not_allocated_without_a_thread() {
        let ui = UiRegistration::default();
        ui.post_chat(ChatMessage::insurance([1.0; 3], b"unregistered"));
        let inactive = Arc::new(UiPosts::default());
        ui.register(&inactive);
        ui.post_chat(ChatMessage::insurance([1.0; 3], b"no thread"));
        assert!(ui.pending.lock().unwrap().entries.is_empty());

        let scheduler = Scheduler::new();
        assert_eq!(scheduler.initialize(&PlatHost), EE_TS_OK);
        let thread = scheduler.current_arc(&PlatHost).unwrap();
        let game = Arc::new(UiPosts::new(Some(thread.clone())));
        ui.register(&game);
        let colour = [0.1, 0.2, 0.3];
        std::thread::scope(|scope| {
            scope.spawn(|| {
                ui.post_chat(ChatMessage { colour, name: b"Ann\0skip", text: b"adapted\0skip", time: 12000, kind: 0 });
                ui.post_chat(ChatMessage::insurance(colour, b"insurance"));
            });
        });
        // A replacement endpoint must neither discard the old queue's
        // payload nor allow an already consumed key to be replayed.
        let replacement = Arc::new(UiPosts::default());
        ui.register(&replacement);
        assert!(ui.take_chat(0).is_none());
        for expected in [
            ChatLogEntry { colour, name: b"Ann".to_vec(), text: b"adapted".to_vec(), time: 12000, kind: 0 },
            ChatLogEntry { colour, name: Vec::new(), text: b"insurance".to_vec(), time: 5000, kind: 2 },
        ] {
            let post = thread.receive(&PlatHost, &scheduler).1.unwrap();
            assert_eq!(post.message, 0x418);
            assert!(post.parameter2.is_null());
            let key = post.parameter1 as usize;
            assert_ne!(key, 0);
            assert_eq!(ui.take_chat(key), Some(expected));
            assert!(ui.take_chat(key).is_none());
        }
        assert!(ui.pending.lock().unwrap().entries.is_empty());
        scheduler.shutdown(&PlatHost);
    }

    #[test]
    fn replacing_a_ui_does_not_inherit_pending_posts_or_retain_it() {
        let ui = UiRegistration::default();
        let first = Arc::new(UiPosts::default());
        ui.register(&first);
        assert!(ui.current().unwrap().icon_bar_once());
        let second = Arc::new(UiPosts::default());
        ui.register(&second);
        ui.unregister(&first);
        assert!(ui.current().unwrap().icon_bar_once());
        assert!(!second.icon_bar_once());
        drop(second);
        assert!(ui.current().is_none());
        ui.register(&first);
        ui.unregister(&first);
        assert!(ui.current().is_none());
    }
}
