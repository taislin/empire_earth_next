use super::*;
use std::sync::Mutex as TestMutex;

/// The calls the stand-in socket threads saw, in order ("<thread> <call>").
static LOG: TestMutex<Vec<String>> = TestMutex::new(Vec::new());
static NEXT: AtomicUsize = AtomicUsize::new(1);
/// The core tests share the one instance: one at a time.
static SERIAL: TestMutex<()> = TestMutex::new(());

fn log(s: String) {
    LOG.lock().unwrap().push(s);
}
fn take() -> Vec<String> {
    std::mem::take(&mut *LOG.lock().unwrap())
}
struct FakeApiSocketHost;

impl ApiSocketHost for FakeApiSocketHost {
    fn new_socket(&self) -> usize {
        let t = NEXT.fetch_add(1, Ordering::Relaxed) * 16;
        log(format!("new {t}"));
        t
    }
    fn delete(&self, t: usize) {
        log(format!("{t} delete"));
    }
    fn set_single(&self, t: usize, on: bool) {
        log(format!("{t} single {on}"));
    }
    fn need_thread(&self, t: usize) -> bool {
        log(format!("{t} need"));
        true
    }
    fn start(&self, t: usize) {
        log(format!("{t} start"));
    }
    fn stop(&self, t: usize, wait: bool) {
        log(format!("{t} stop {wait}"));
    }
    fn wait_for_stop(&self, t: usize) {
        log(format!("{t} wait"));
    }
    fn purge(&self, t: usize) {
        log(format!("{t} purge"));
    }
    fn pump(&self, t: usize, wait: u32) {
        log(format!("{t} pump {}", wait.min(1)));
    }
    fn add(&self, t: usize, op: OpHandle) {
        log(format!("{t} add {op}"));
    }
    fn remove(&self, t: usize, op: OpHandle) {
        log(format!("{t} remove {op}"));
    }
}

static FAKE_HOST: FakeApiSocketHost = FakeApiSocketHost;
static HOOKS: EeWonApiHooks = EeWonApiHooks { host: &FAKE_HOST };

fn core() -> ApiOwner {
    ApiOwner::new(&HOOKS)
}

#[test]
fn startup_makes_the_socket_thread_once_and_shutdown_stops_it() {
    let _s = SERIAL.lock().unwrap();
    take();
    let c = core();
    assert!(Arc::ptr_eq(&instance().unwrap(), &c.0));
    assert!(!ee_won_api_is_started());
    {
        c.set_socket_and_timer_threads(false);
        c.startup();
        c.startup();
    }
    assert!(ee_won_api_is_started());
    let l = take();
    let t = l[0].strip_prefix("new ").unwrap().to_string();
    assert_eq!(l, vec![format!("new {t}"), format!("{t} single true")]);
    {
        c.pump(0, 0);
        c.shutdown();
        c.shutdown();
    }
    assert!(!ee_won_api_is_started());
    assert_eq!(
        take(),
        vec![format!("{t} pump 0"), format!("{t} stop false"), format!("{t} wait"), format!("{t} purge")]
    );
    drop(c);
    assert_eq!(take(), vec![format!("{t} delete")]);
    assert!(instance().is_none());
}

#[test]
fn with_threads_the_socket_thread_starts_when_it_needs_one() {
    let _s = SERIAL.lock().unwrap();
    take();
    let c = core();
    {
        c.startup();
        // after start-up the settings do not change
        c.set_socket_and_timer_threads(false);
        c.shutdown();
        drop(c);
    }
    let l = take();
    let t = l[0].strip_prefix("new ").unwrap().to_string();
    let want: Vec<String> = ["single false", "need", "start", "stop false", "wait", "purge", "delete"]
        .iter()
        .map(|x| format!("{t} {x}"))
        .collect();
    assert_eq!(&l[1..], &want[..]);
}

#[test]
fn a_socket_thread_set_before_start_up_replaces_the_old_one_and_after_is_deleted() {
    let _s = SERIAL.lock().unwrap();
    take();
    let c = core();
    {
        c.set_socket_and_timer_threads(false);
        ee_won_api_set_socket_thread(&c, 0x500);
        ee_won_api_set_socket_thread(&c, 0x600);
        c.startup();
        ee_won_api_set_socket_thread(&c, 0x700);
        ee_won_api_socket_op(0x99 as *mut c_void, true);
        ee_won_api_socket_op(0x99 as *mut c_void, false);
        drop(c);
    }
    assert_eq!(
        take(),
        vec![
            "1280 delete",
            "1536 single true",
            "1792 delete",
            "1536 add 153",
            "1536 remove 153",
            "1536 stop false",
            "1536 wait",
            "1536 purge",
            "1536 delete"
        ]
    );
}

#[test]
fn the_static_calls_do_nothing_without_a_started_core() {
    let _s = SERIAL.lock().unwrap();
    take();
    // no core: nothing is called (a NULL op is never killed)
    // SAFETY: NULL ops are not touched without a core
    ee_won_api_socket_op(std::ptr::null_mut(), false);
    ee_won_api_remove_timer_op(std::ptr::null_mut());
    ee_won_api_queue_op(std::ptr::null_mut());
    assert!(take().is_empty());
    assert!(!ee_won_api_is_started());
}

#[test]
fn shutdown_unpublishes_the_core_while_an_existing_reader_keeps_its_reference() {
    let _s = SERIAL.lock().unwrap();
    take();
    let owner = core();
    owner.set_pump_thread(true);
    owner.startup();
    let reader = instance().unwrap();
    assert!(reader.is_started());
    drop(owner);
    assert!(instance().is_none());
    assert!(!reader.is_started());
    assert!(!reader.pump_running.load(Ordering::SeqCst));
    assert!(!reader.timer.is_running());
    assert_eq!(reader.socket(), 0);
    drop(reader);
    assert_eq!(take().iter().filter(|line| line.ends_with(" delete")).count(), 1);
}

#[test]
fn dropping_a_replaced_owner_preserves_the_active_core() {
    let _s = SERIAL.lock().unwrap();
    let old = core();
    let active = core();
    drop(old);
    assert!(Arc::ptr_eq(&instance().unwrap(), &active.0));
    drop(active);
    assert!(instance().is_none());
}
