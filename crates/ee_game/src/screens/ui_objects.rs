//! The UI manager and the UI thread. The shared record stays alive while a
//! producer is posting, even if the game unregisters it at the same time.
//! Legacy hosts still pass the record address as an opaque identity.

#![allow(non_snake_case)]

use super::dialog::request::Answer;
use core::ffi::c_void;
use ee_base::ts::{EeTsEvent, EeTsThread, PlatHost};
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, AtomicU8, Ordering};
use std::sync::{Arc, Mutex, RwLock};

/// `EEUIManager`'s own members (ee/EEUIManager.h), in the class's order (the original's +0x12c..+0x13d).
#[repr(C)]
#[derive(Debug, Default)]
pub struct EeScreensUiManagerFields {
    /// `EEUIFMainGame*`: `GetFormByID(11)` in the constructor
    mMainGameForm: AtomicPtr<c_void>,
    /// `EEUIFScenarioEditor*`: made by `CreateScenarioEditor`, deleted by `DeleteScenarioEditor`
    mScenarioEditorForm: AtomicPtr<c_void>,
    pub mU134: u32,
    pub mU138: u32,
    /// set by `StartScenarioEditor`, cleared by the main menu's events
    mInScenarioEditor: AtomicBool,
    mB13D: AtomicBool,
}

impl EeScreensUiManagerFields {
    pub(crate) fn set_in_editor(&self, active: bool) {
        self.mInScenarioEditor.store(active, Ordering::Release);
    }

    pub(crate) fn editor_form(&self) -> *mut c_void {
        self.mScenarioEditorForm.load(Ordering::Acquire)
    }

    pub(crate) fn set_editor_form(&self, form: *mut c_void) {
        self.mScenarioEditorForm.store(form, Ordering::Release);
    }

    pub(crate) fn reset_b13d(&self) {
        self.mB13D.store(false, Ordering::Release);
    }
}

/// Keep the original two pointer slots, seed, player and four flag bytes.
/// The scheduler owns the platform thread handles. The UI owns its event.
#[repr(C)]
#[derive(Default)]
pub struct EeScreensUserInterfaceFields {
    pub(crate) mThread: Option<Arc<EeTsThread>>,
    pub(crate) mMessageQueueDone: Option<Box<EeTsEvent>>,
    mRandomSeed: AtomicU32,
    pub(crate) mLocalPlayer: AtomicI32,
    pub mB05C: bool,
    pub(crate) mIsUpdating: AtomicU8,
    pub(crate) mIconBarUpdatePosted: AtomicBool,
    pub(crate) mIsQuitting: AtomicBool,
    // The queue carries a scalar key. Abandoned replies drop with the UI.
    answers: Mutex<std::collections::BTreeMap<usize, Answer>>,
    events: Mutex<std::collections::BTreeMap<usize, Arc<super::game_event::Record>>>,
}

impl Drop for EeScreensUserInterfaceFields {
    fn drop(&mut self) {
        if let Some(event) = self.mMessageQueueDone.take() {
            event.destroy(&PlatHost);
        }
    }
}

impl EeScreensUserInterfaceFields {
    /// Each post owns an independent reference until dispatch or UI shutdown.
    pub(crate) fn queue_event(&self, handle: usize) -> Option<usize> {
        use std::sync::atomic::AtomicUsize;
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let event = super::game_event::lookup(handle)?;
        let key = NEXT.fetch_add(1, Ordering::Relaxed);
        let old = self.events.lock().unwrap_or_else(|e| e.into_inner()).insert(key, event);
        assert!(old.is_none());
        Some(key)
    }

    pub(crate) fn take_event(&self, key: usize) -> Option<Arc<super::game_event::Record>> {
        self.events.lock().unwrap_or_else(|e| e.into_inner()).remove(&key)
    }

    pub(crate) fn queue_answer(&self, answer: Answer) -> usize {
        use std::sync::atomic::AtomicUsize;
        // Keys cannot alias replies queued on a replacement UI.
        static NEXT: AtomicUsize = AtomicUsize::new(1);
        let key = NEXT.fetch_add(1, Ordering::Relaxed);
        let old = self.answers.lock().unwrap().insert(key, answer);
        assert!(old.is_none());
        key
    }

    pub(crate) fn has_answer(&self, key: usize) -> bool {
        self.answers.lock().unwrap().contains_key(&key)
    }

    pub(crate) fn take_answer(&self, key: usize) -> Option<Answer> {
        self.answers.lock().unwrap().remove(&key)
    }

    pub fn seed(&self) -> u32 {
        self.mRandomSeed.load(Ordering::Relaxed)
    }

    pub fn set_seed(&self, seed: u32) {
        self.mRandomSeed.store(seed, Ordering::Relaxed);
    }

    pub(crate) fn post(&self, message: u32, p1: *mut c_void, p2: *mut c_void, queue: bool) -> i32 {
        self.mThread.as_ref().map_or(0, |thread| thread.post(&PlatHost, message, p1, p2, queue))
    }
}

static MANAGER: UiRegistry<EeScreensUiManagerFields> = UiRegistry(RwLock::new(None));
/// A producer retaining an owner may finish its operation after unregistration.
/// Neither callbacks nor the event destructor run under the registry lock.
pub(crate) struct UiRegistry<T = EeScreensUserInterfaceFields>(RwLock<Option<Arc<T>>>);

pub(crate) static UI: UiRegistry = UiRegistry(RwLock::new(None));

impl<T> UiRegistry<T> {
    pub(crate) fn register(&self, rec: T) -> *mut T {
        let owner = Arc::new(rec);
        let ptr = Arc::as_ptr(&owner).cast_mut();
        let old = self.0.write().unwrap_or_else(|e| e.into_inner()).replace(owner);
        drop(old);
        ptr
    }

    pub(crate) fn forget(&self, rec: *mut T) {
        let old =
            self.0.write().unwrap_or_else(|e| e.into_inner()).take_if(|owner| std::ptr::eq(Arc::as_ptr(owner), rec));
        drop(old);
    }

    fn owner(&self) -> Option<Arc<T>> {
        self.0.read().unwrap_or_else(|e| e.into_inner()).clone()
    }

    pub(crate) fn matching(&self, rec: *const T) -> Option<Arc<T>> {
        self.owner().filter(|owner| std::ptr::eq(Arc::as_ptr(owner), rec))
    }
}

/// The live manager's record (None before the manager is made and after it is destroyed).
pub(crate) fn manager() -> Option<Arc<EeScreensUiManagerFields>> {
    MANAGER.owner()
}

pub(crate) fn manager_for(identity: usize) -> Option<Arc<EeScreensUiManagerFields>> {
    MANAGER.matching(core::ptr::with_exposed_provenance(identity))
}

/// The render loop holds the frame lock. Release the stack lock before calling
/// into a form, since its copy handler may change the active screen.
pub(crate) fn copy_forms() {
    crate::frame::take_redraw();
    #[cfg(not(test))]
    for address in super::world_stack::visible_forms() {
        let form = core::ptr::with_exposed_provenance_mut(address);
        if let Some(state) = super::world_form::get(form) {
            state.dispatch(super::world_form::Slot::CopyData);
        }
    }
}

/// Clone the owner under the registry lock. Never post or invoke callbacks under it.
pub(crate) fn ui() -> Option<Arc<EeScreensUserInterfaceFields>> {
    UI.owner()
}

/// UI notifications with scalar arguments only. The queue retains its original
/// message IDs and pointer-sized integer encoding.
#[derive(Clone, Copy)]
pub(crate) enum UiSignal {
    BackgroundMedia,
    SavedGroup(i64),
    PauseInformation(bool),
    HideMessages,
    SaveAndTest,
    CloseEditor,
    TestScenario,
    RefreshGroup,
}

impl UiSignal {
    fn words(self) -> (u32, usize) {
        match self {
            Self::BackgroundMedia => (0x403, 0),
            Self::SavedGroup(group) => (0x435, group as usize),
            Self::PauseInformation(paused) => (0x427, usize::from(paused)),
            Self::HideMessages => (0x432, 0),
            Self::SaveAndTest => (0x40f, 0),
            Self::CloseEditor => (0x410, 0),
            Self::TestScenario => (0x415, 0),
            Self::RefreshGroup => (0x416, 0),
        }
    }

    pub(crate) fn post(self) {
        let (message, arg) = self.words();
        ui_post(message, core::ptr::without_provenance_mut(arg), core::ptr::null_mut());
    }
}

#[cfg(not(test))]
pub(crate) fn post_icon_bar_once() {
    if let Some(ui) = ui().filter(|ui| icon_bar_once(ui)) {
        ui.post(EE_SCREENS_UI_POST_ICON_BAR, core::ptr::null_mut(), core::ptr::null_mut(), true);
    }
}

pub(crate) fn ui_set_load_progress(fraction: f32) {
    #[cfg(not(test))]
    if let Some(rec) = ui() {
        super::ui_objects_ffi::ee_screens_ui_set_load_progress(&rec, fraction);
    }
    #[cfg(test)]
    let _ = fraction;
}

pub(crate) fn ui_set_loading_text(id: i32) {
    ui_post(0x40b, id as isize as *mut c_void, core::ptr::null_mut());
}

pub(crate) fn ui_post(message: u32, p1: *mut c_void, p2: *mut c_void) -> i32 {
    ui().map_or(0, |rec| rec.post(message, p1, p2, true))
}

/// Make the payload only when a registered UI can receive it.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn ui_post_with(message: u32, make: impl FnOnce() -> *mut c_void) -> i32 {
    let Some(rec) = ui() else { return 0 };
    let Some(thread) = &rec.mThread else { return 0 };
    thread.post(&PlatHost, message, make(), core::ptr::null_mut(), true)
}

pub(crate) fn ui_post_event(event: usize) -> i32 {
    #[cfg(not(test))]
    {
        let Some(ui) = ui().filter(|ui| ui.mThread.is_some()) else { return 0 };
        let Some(key) = ui.queue_event(event) else { return 0 };
        ui.post(0x40e, core::ptr::without_provenance_mut(key), core::ptr::null_mut(), true)
    }
    #[cfg(test)]
    {
        let _ = event;
        0
    }
}

pub(crate) fn ui_post_start_loading() {
    #[cfg(not(test))]
    if let Some(rec) = ui() {
        rec.post(start_loading_message(in_scenario_editor()), core::ptr::null_mut(), core::ptr::null_mut(), true);
    }
}

pub(crate) fn ui_resume_graphics() {
    #[cfg(not(test))]
    super::ui_objects_ffi::ee_screens_ui_resume_graphics();
}

/// Form addresses are identities. The world form registry owns their lifetimes.
pub(crate) fn main_game_form() -> *mut c_void {
    manager().map_or(core::ptr::null_mut(), |m| m.mMainGameForm.load(Ordering::Acquire))
}

pub(crate) fn editor_form() -> *mut c_void {
    manager().map_or(core::ptr::null_mut(), |m| m.editor_form())
}

pub(crate) fn in_scenario_editor() -> bool {
    manager().is_some_and(|m| m.mInScenarioEditor.load(Ordering::Acquire))
}

pub fn ee_screens_ui_in_scenario_editor() -> bool {
    in_scenario_editor()
}

#[cfg(not(test))]
pub(super) fn new_manager() -> *mut EeScreensUiManagerFields {
    MANAGER.register(EeScreensUiManagerFields::default())
}

/// The game keeps its own reference until form teardown returns. Reentrant
/// callbacks must not unregister a manager installed in the meantime.
#[cfg(not(test))]
pub(super) fn forget_manager(rec: &EeScreensUiManagerFields) {
    rec.mMainGameForm.store(core::ptr::null_mut(), Ordering::Release);
    crate::iced_ui::drop_form_managers();
    MANAGER.forget(core::ptr::from_ref(rec).cast_mut());
}

pub(crate) fn set_forms(rec: &EeScreensUiManagerFields, main_game: *mut c_void) {
    rec.mMainGameForm.store(main_game, Ordering::Release);
    rec.set_in_editor(false);
    rec.set_editor_form(core::ptr::null_mut());
    rec.reset_b13d();
}

/// The thread messages' ids the posts use (the UI thread's, `ui_thread.rs`' switch).
pub const EE_SCREENS_UI_POST_START_LOADING: u32 = 0x407;
pub const EE_SCREENS_UI_POST_START_LOADING_EDITOR: u32 = 0x413;
pub const EE_SCREENS_UI_POST_ICON_BAR: u32 = 0x424;
pub const EE_SCREENS_UI_POST_LOAD_PERCENT: u32 = 0x40a;

/// The constructor's stores (0x276631): the thread, the flags, the seed; the event is the caller's
/// (`TSScheduler::CreateEvent`).
pub(crate) fn construct(thread: Option<Arc<EeTsThread>>, time: u32) -> EeScreensUserInterfaceFields {
    EeScreensUserInterfaceFields {
        mThread: thread,
        mIsUpdating: 1.into(),
        mRandomSeed: time.into(),
        mMessageQueueDone: None,
        mB05C: false,
        mIconBarUpdatePosted: false.into(),
        mLocalPlayer: 0.into(),
        mIsQuitting: false.into(),
        answers: Default::default(),
        events: Default::default(),
    }
}

/// `PostStartLoading`'s message: 0x407, 0x413 from the scenario editor.
pub(crate) fn start_loading_message(in_editor: bool) -> u32 {
    if in_editor {
        EE_SCREENS_UI_POST_START_LOADING_EDITOR
    } else {
        EE_SCREENS_UI_POST_START_LOADING
    }
}

/// `PostMessage424Once`: whether to post (the guard set when it does).
pub(crate) fn icon_bar_once(rec: &EeScreensUserInterfaceFields) -> bool {
    !rec.mIconBarUpdatePosted.swap(true, Ordering::AcqRel)
}

/// `SetLoadProgress`'s last percentage (0x565370).
static LAST_LOAD_PERCENT: AtomicU32 = AtomicU32::new(0);

/// `SetLoadProgress(fraction)`: the percentage (the fraction clamped to [0, 1], times 100, truncated) and whether
/// the others are told (a new 20 percent step), the last percentage updated.
pub(crate) fn load_progress(fraction: f32) -> (u32, bool) {
    let percent = (fraction.clamp(0.0, 1.0) * 100.0) as u32;
    let last = LAST_LOAD_PERCENT.swap(percent, Ordering::Relaxed);
    (percent, last / 20 < percent / 20)
}

#[cfg(test)]
pub(crate) fn reset_load_progress() {
    LAST_LOAD_PERCENT.store(0, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn records_keep_the_classes_layouts() {
        let p = core::mem::size_of::<*mut c_void>();
        let l = core::mem::size_of::<i32>();
        assert_eq!(core::mem::offset_of!(EeScreensUiManagerFields, mScenarioEditorForm), p);
        assert_eq!(core::mem::offset_of!(EeScreensUiManagerFields, mInScenarioEditor), 2 * p + 2 * l);
        assert_eq!(core::mem::offset_of!(EeScreensUiManagerFields, mB13D), 2 * p + 2 * l + 1);
        assert_eq!(core::mem::offset_of!(EeScreensUserInterfaceFields, mThread), 0);
        assert_eq!(core::mem::offset_of!(EeScreensUserInterfaceFields, mMessageQueueDone), p);
        assert_eq!(core::mem::offset_of!(EeScreensUserInterfaceFields, mRandomSeed), 2 * p);
        assert_eq!(core::mem::offset_of!(EeScreensUserInterfaceFields, mLocalPlayer), 2 * p + l);
        assert_eq!(core::mem::offset_of!(EeScreensUserInterfaceFields, mIconBarUpdatePosted), 2 * p + 2 * l + 2);
        assert_eq!(core::mem::offset_of!(EeScreensUserInterfaceFields, mIsQuitting), 2 * p + 2 * l + 3);
    }

    #[test]
    fn construct_sets_the_thread_flags_and_seed() {
        let r = construct(None, 1234);
        assert!(r.mThread.is_none());
        assert_eq!(r.seed(), 1234);
        assert_eq!(r.mIsUpdating.load(Ordering::Relaxed), 1);
        assert!(!r.mIsQuitting.load(Ordering::Relaxed) && !r.mB05C && !r.mIconBarUpdatePosted.load(Ordering::Relaxed));
        assert_eq!(r.mLocalPlayer.load(Ordering::Relaxed), 0);
        assert!(r.mMessageQueueDone.is_none());
    }

    #[test]
    fn unregister_keeps_inflight_event_alive_and_ignores_stale_teardown() {
        let registry = UiRegistry(RwLock::new(None));
        let mut first = construct(None, 42);
        first.mMessageQueueDone = Some(EeTsEvent::create(&PlatHost, true).unwrap());
        let identity = registry.register(first);
        let sender = registry.matching(identity).unwrap();
        let weak = Arc::downgrade(&sender);
        registry.forget(identity);
        assert!(registry.owner().is_none());
        let next = registry.register(construct(None, 43));
        registry.forget(identity);
        assert!(registry.matching(identity).is_none());
        assert_eq!(registry.matching(next).unwrap().seed(), 43);
        std::thread::spawn(move || {
            let event = sender.mMessageQueueDone.as_ref().unwrap();
            assert_eq!(event.set(&PlatHost), ee_base::ts::EE_TS_OK);
            assert_eq!(event.wait(&PlatHost, 10), ee_base::ts::EE_TS_OK);
        })
        .join()
        .unwrap();
        assert!(weak.upgrade().is_none());
        registry.forget(next);
    }

    #[test]
    fn scalar_ui_signals_preserve_message_ids_and_parameter_width() {
        use UiSignal::*;
        assert_eq!(SavedGroup(-1).words(), (0x435, usize::MAX));
        assert_eq!(SavedGroup(7).words(), (0x435, 7));
        assert_eq!(PauseInformation(true).words(), (0x427, 1));
        assert_eq!(PauseInformation(false).words(), (0x427, 0));
        for (signal, message) in [
            (BackgroundMedia, 0x403),
            (HideMessages, 0x432),
            (SaveAndTest, 0x40f),
            (CloseEditor, 0x410),
            (TestScenario, 0x415),
            (RefreshGroup, 0x416),
        ] {
            assert_eq!(signal.words(), (message, 0));
        }
    }

    #[test]
    fn manager_forms_and_registry() {
        let registry = UiRegistry(RwLock::new(None));
        let first = registry.register(EeScreensUiManagerFields { mU138: 7, ..Default::default() });
        let m = registry.matching(first).unwrap();
        m.set_in_editor(true);
        m.set_editor_form(0x30 as *mut c_void);
        m.mB13D.store(true, Ordering::Release);
        set_forms(&m, 0x20 as *mut c_void);
        assert_eq!(m.mMainGameForm.load(Ordering::Acquire), 0x20 as *mut c_void);
        assert!(!m.mInScenarioEditor.load(Ordering::Acquire));
        assert!(!m.mB13D.load(Ordering::Acquire));
        assert!(m.editor_form().is_null());
        let next = registry.register(EeScreensUiManagerFields::default());
        registry.forget(first);
        assert!(registry.matching(first).is_none());
        assert!(registry.matching(next).is_some());
        assert_eq!(m.mU138, 7);
    }

    #[test]
    fn queued_dialog_replies_belong_to_one_ui_and_are_consumed_once() {
        use crate::gamecpp::game_actions_cpp_host::{with_fields, GameAction};
        use crate::screens::dialog::request::PendingSave;
        let answer = || {
            let a = GameAction::new(crate::screens::game_actions::EE_SCREENS_GA_SAVE_GAME);
            (a.handle(), Answer::Save(PendingSave::Action(a)))
        };
        let first = construct(None, 1);
        let second = construct(None, 2);
        let (first_handle, first_answer) = answer();
        let (second_handle, second_answer) = answer();
        let id = first.queue_answer(first_answer);
        let other = second.queue_answer(second_answer);
        assert!(first.has_answer(id));
        assert!(second.take_answer(id).is_none());
        let selected = first.take_answer(id).unwrap();
        assert!(first.take_answer(id).is_none());
        drop(first);
        assert!(with_fields(first_handle, |_| ()).is_some());
        drop(selected);
        assert!(with_fields(first_handle, |_| ()).is_none());
        assert!(with_fields(second_handle, |_| ()).is_some());
        assert!(second.has_answer(other));
        drop(second);
        assert!(with_fields(second_handle, |_| ()).is_none());
    }

    #[test]
    fn posts_decisions() {
        assert_eq!(start_loading_message(false), 0x407);
        assert_eq!(start_loading_message(true), 0x413);
        let r = EeScreensUserInterfaceFields::default();
        assert!(icon_bar_once(&r));
        assert!(!icon_bar_once(&r));
        r.mIconBarUpdatePosted.store(false, Ordering::Release);
        assert!(icon_bar_once(&r));
    }

    #[test]
    fn concurrent_posts_claim_one_icon_update_until_acknowledged() {
        let ui = EeScreensUserInterfaceFields::default();
        let claims = AtomicU32::new(0);
        std::thread::scope(|scope| {
            for _ in 0..4 {
                scope.spawn(|| {
                    if icon_bar_once(&ui) {
                        claims.fetch_add(1, Ordering::Relaxed);
                    }
                });
            }
        });
        assert_eq!(claims.into_inner(), 1);
        ui.mIconBarUpdatePosted.store(false, Ordering::Release);
        assert!(icon_bar_once(&ui));
    }

    #[test]
    fn load_progress_clamps_and_steps() {
        reset_load_progress();
        assert_eq!(load_progress(-1.0), (0, false));
        assert_eq!(load_progress(0.19), (19, false));
        assert_eq!(load_progress(0.2), (20, true));
        assert_eq!(load_progress(0.39), (39, false));
        assert_eq!(load_progress(2.0), (100, true));
        assert_eq!(load_progress(0.5), (50, false));
        assert_eq!(load_progress(0.61), (61, true));
    }
}
