//! The fixture's switches, its thread and its poll (TEST ONLY): the ui-state file, the frame request, the commands.

use std::sync::atomic::{AtomicBool, AtomicI64, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use ee_sim::world::WorldView;

use super::host::{self, Call, EeFixtureOp as Op};
use super::text;

// the renderer's TEST ONLY frame hook and read-back (ee_render gx ffi.rs)
use ee_render::gx::ffi::test_read_frame;
use ee_render::gx::ffi::test_set_present_hook;

static DIRECTORY: OnceLock<String> = OnceLock::new();
static FRAME_WANTED: AtomicBool = AtomicBool::new(false);
static FRAMES_WRITTEN: AtomicU64 = AtomicU64::new(0);

/// The test switches (EETestFixtureConfigure): the harness clock, the seed, the idle human, the port offset; the
/// debug output to stderr. A malformed one stops the game.
pub fn configure() {
    let Some(dir) = std::env::var_os("EE_TEST_UI") else { return };
    if dir.is_empty() {
        return;
    }
    Call::new(Op::Install).i(&[0]).go();
    let var = |name: &str| std::env::var(name).ok();
    if let Some(factor) = var("EE_TEST_TIME_FACTOR") {
        let parsed = text::time_factor(&factor);
        let (num, den) = parsed.unwrap_or((0, 1));
        // `as _`: C unsigned longs (u32 on Windows, u64 on LP64)
        if parsed.is_none() || ee_base::plat_core::time::PlatSimSetTimeFactor(num as _, den as _) == 0 {
            host::stderr(&format!("TEST UI EE_TEST_TIME_FACTOR={factor} is not a factor in 1/1000..4096\n"));
            host::exit(3);
        }
        host::stderr(&format!("TEST UI clock factor {num}/{den}\n"));
    }
    if let Some(seed) = var("EE_TEST_SEED") {
        let (value, whole) = text::strtoull0(&seed);
        if seed.is_empty() || !whole || value > 0xffff_ffff {
            host::stderr(&format!("TEST UI EE_TEST_SEED={seed} is not a 32-bit number\n"));
            host::exit(3);
        }
        Call::new(Op::SetSwitch).i(&[0, value as i64]).go();
        host::stderr(&format!("TEST UI seed {}\n", value as u32));
    }
    if let Some(flag) = var("EE_TEST_NO_HUMAN_DEFEAT") {
        let on = i64::from(crate::sim_driver::options::c_atol(&flag) != 0);
        Call::new(Op::SetSwitch).i(&[1, on]).go();
        host::stderr(&format!("TEST UI no human defeat {on}\n"));
    }
    if let Some(offset) = var("EE_TEST_PORT_OFFSET") {
        let (value, whole) = text::strtol10(&offset);
        if offset.is_empty() || !whole || !(0..=4095).contains(&value) {
            host::stderr(&format!("TEST UI EE_TEST_PORT_OFFSET={offset} is not a port offset in 0..4095\n"));
            host::exit(3);
        }
        Call::new(Op::SetSwitch).i(&[2, value]).go();
        host::stderr(&format!(
            "TEST UI port offset {value} (TCP {}/{}, LAN broadcast {}, lobby {})\n",
            33334 + value,
            33335 + value,
            8585 + value,
            8888 + value
        ));
    }
}

/// The fixture's start (EETestFixtureStart): the frame hook, the game's test hooks, the poll thread.
pub fn start() {
    let Some(dir) = std::env::var("EE_TEST_UI").ok().filter(|d| !d.is_empty()) else { return };
    let _ = DIRECTORY.set(dir.clone());
    test_set_present_hook(Some(present_hook));
    Call::new(Op::Install).i(&[1]).go();
    host::stderr(&format!("TEST UI fixture on {dir}\n"));
    std::thread::spawn(move || {
        let mut last = 0u64;
        loop {
            poll(&dir, &mut last);
            host::sleep_ms(250);
        }
    });
}

/// Before every presented frame (the render thread): when a frame was asked for, writes it to <dir>/frame.bmp
/// (atomically: .tmp + rename), a top-down 32-bit BMP.
extern "C" fn present_hook(_window: *mut std::ffi::c_void, frame: *mut std::ffi::c_void) {
    if !FRAME_WANTED.swap(false, Ordering::SeqCst) {
        return;
    }
    let Some(dir) = DIRECTORY.get() else { return };
    let (mut width, mut height) = (0, 0);
    // SAFETY: the renderer's frame, inside its present
    unsafe { test_read_frame(frame, std::ptr::null_mut(), 0, &mut width, &mut height) };
    if width == 0 || height == 0 || width > 16384 || height > 16384 {
        return;
    }
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // SAFETY: as above; the buffer holds the frame
    let read =
        unsafe { test_read_frame(frame, pixels.as_mut_ptr().cast(), pixels.len() as _, &mut width, &mut height) };
    if read != 0 {
        return;
    }
    let temporary = format!("{dir}/frame.tmp");
    let mut bytes = text::bmp_header(u64::from(width), u64::from(height)).to_vec();
    bytes.extend_from_slice(&pixels);
    if std::fs::write(&temporary, &bytes).is_ok() && text::replace_with(&temporary, &format!("{dir}/frame.bmp")) {
        FRAMES_WRITTEN.fetch_add(1, Ordering::SeqCst);
    }
}

// ---- the pointer hold: "pointer ... <ms>" keeps the game's pointer at the commanded position for ms milliseconds
// (the game moves its pointer on its own events too: a thread puts it back every 2 ms while the hold lasts); any
// later pointer, lclick, boxselect or order command ends it. Its end: "TEST UI pointer hold seq N done: K corrections".

static HOLD_UNTIL: AtomicI64 = AtomicI64::new(0);
static HOLD_SEQ: AtomicU64 = AtomicU64::new(0);
static HOLD_THREAD: AtomicBool = AtomicBool::new(false);
static HOLD_AT: Mutex<(f32, f32)> = Mutex::new((0.0, 0.0));

fn now_ms() -> i64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_millis() as i64 + 1
}

fn hold_loop() {
    let (mut reported, mut fixes, mut seq) = (0u64, 0u64, 0u64);
    let report = |reported: &mut u64, fixes: u64, seq: u64| {
        if seq != 0 && *reported != seq {
            host::stderr(&format!("TEST UI pointer hold seq {seq} done: {fixes} corrections\n"));
        }
        *reported = seq;
    };
    loop {
        let until = HOLD_UNTIL.load(Ordering::SeqCst);
        let now_seq = HOLD_SEQ.load(Ordering::SeqCst);
        if now_seq != seq {
            report(&mut reported, fixes, seq);
            seq = now_seq;
            fixes = 0;
        }
        let at = *HOLD_AT.lock().unwrap_or_else(|e| e.into_inner());
        let fixed = if until == 0 || now_ms() >= until { -1 } else { Call::new(Op::MouseFix).f(&[at.0, at.1]).go() };
        if fixed < 0 {
            report(&mut reported, fixes, seq);
            host::sleep_ms(10);
            continue;
        }
        fixes += fixed as u64;
        host::sleep_ms(2);
    }
}

/// Ends a hold (a command that moves the pointer itself); the hold thread reports it.
pub fn hold_release() {
    HOLD_UNTIL.store(0, Ordering::SeqCst);
}

/// The pointer at (x, y) (clamped as the game clamps it), held for `ms` milliseconds when `ms` > 0.
fn hold_pointer(seq: u64, x: f32, y: f32, ms: u64) {
    hold_release();
    let Some(at) = host::mouse_set(x, y) else { return };
    if ms == 0 {
        return;
    }
    *HOLD_AT.lock().unwrap_or_else(|e| e.into_inner()) = at;
    HOLD_UNTIL.store(now_ms() + ms as i64, Ordering::SeqCst); // before the sequence: the thread reads it first
    HOLD_SEQ.store(seq, Ordering::SeqCst);
    if !HOLD_THREAD.swap(true, Ordering::SeqCst) {
        std::thread::spawn(hold_loop);
    }
}

// ---- the poll

/// The game's telemetry lines (plain reads: the scroll check compares polls a second apart).
fn telemetry(out: &mut String) {
    let _world = crate::gamecpp::WorldReadGuard::acquire();
    let t = crate::gamecpp::records::world_read();
    let world = WorldView::global(&t);
    let players = world.map_or(0, |w| w.num_players());
    let physics = Call::new(Op::Physics).run();
    let (ms, ticks, over) = if physics.result != 0 { (physics.i(0), physics.i(1), physics.i(2)) } else { (-1, 0, 0) };
    out.push_str(&format!(
        "game ms {ms} ticks {ticks} over {over} players {players} map {} local {}\n",
        i32::from(world.and_then(|w| w.map()).is_some()),
        world.map_or(0, |w| w.current_player_index())
    ));
    let comms = Call::new(Op::Comms).run();
    if comms.result != 0 {
        out.push_str(&format!(
            "comm ct {} last {} paused {} multiplayer {}\n",
            comms.i(0),
            comms.i(1),
            comms.i(2),
            comms.i(3)
        ));
    }
    // the pace (the harness's PT milestones depend on it): the physics' average tick work (ms) and PTs a second, the
    // local server's physics tick and PTs a communications tick (-1 on a client)
    if physics.result != 0 && comms.result != 0 {
        out.push_str(&format!(
            "pace tick_ms {} rate {} server_pt {} per_ct {}\n",
            physics.i(3),
            physics.i(4),
            comms.i(4),
            comms.i(5)
        ));
    }
    for i in 0..players.min(17) as usize {
        let Some(p) = world.and_then(|w| w.player(i)) else { continue };
        let saved = &p.player().saved;
        let s: [i32; 7] = saved.mResourceCaps;
        out.push_str(&format!(
            "player {i} observer {} result {} population {} victory {} civ {} {} stock {}/{}/{}/{}/{}\n",
            i32::from(p.observer()),
            saved.mGameResult,
            saved.mPopulationCount,
            saved.mEndOfGameCount,
            i32::from(saved.mCivilizationLocked),
            i32::from(saved.mCivilizationChosen),
            s[2],
            s[3],
            s[4],
            s[5],
            s[6]
        ));
    }
    let clock = Call::new(Op::Clock).run();
    out.push_str(&format!(
        "clock {}/{} ms {} frames {}\n",
        clock.i(0),
        clock.i(1),
        clock.i(2),
        FRAMES_WRITTEN.load(Ordering::SeqCst)
    ));
    let camera = Call::new(Op::Camera).run();
    if camera.result != 0 {
        out.push_str(&format!(
            "camera {:.3} {:.3} {:.3} target {:.3} {:.3} zoom {:.4} mode {} valid {} {} size {}\n",
            camera.f(0),
            camera.f(1),
            camera.f(2),
            camera.f(3),
            camera.f(4),
            camera.f(5),
            camera.i(0),
            camera.i(2),
            camera.i(3),
            camera.i(1)
        ));
    }
}

/// How long a UI-changing command's poll waits for the UI thread's next pump of the iced screens.
const PUMP_WAIT: std::time::Duration = std::time::Duration::from_secs(2);

/// Only a HUD at the top of the published stack may report a HUD hit.
fn mouseover(form: u32, hit: impl FnOnce() -> Option<i64>) -> i64 {
    if form == crate::iced_ui::FORM_MAIN_GAME {
        hit().unwrap_or(-1)
    } else {
        -1
    }
}

/// Translate fixture values into typed actions for the visible model.
fn model_action(op: &str, value: u64) -> Option<crate::iced_ui::FixtureAct> {
    use crate::iced_ui::FixtureAct;
    match op {
        "mselect" => Some(FixtureAct::Pick(u32::try_from(value).ok()?)),
        "mcheck" => Some(FixtureAct::Check(value != 0)),
        "mclick" => Some(FixtureAct::Click),
        "mrange" => Some(FixtureAct::Range(value as i32)),
        "medit" => Some(FixtureAct::Number(u32::try_from(value).ok()?)),
        _ => None,
    }
}

/// Every 250 ms: the ui-state file (under the UI's copy lock), the frame request, the newest command.
fn poll(dir: &str, last: &mut u64) {
    if host::state() & host::EE_FIXTURE_STATE_UI_MANAGER == 0 {
        return;
    }
    let mut telem = String::new();
    let _ = host::with_read_lock(|| telemetry(&mut telem));
    let mut selection = super::boxsel::snapshot(); // before the UI lock (the world's read lock inside)
    selection.push_str(&super::orders::snapshot());
    let pump = host::with_ui_lock(|| {
        let stack = crate::iced_ui::fixture_navigation();
        let top = stack.last().copied();
        let form_id = top.unwrap_or_default();
        let mouseover = mouseover(form_id, crate::iced_ui::fixture_mouseover);
        let mut out = format!("form {form_id}\ncommand {last}\npid {}\nstack", std::process::id());
        for id in stack {
            out.push_str(&format!(" {id}"));
        }
        out.push_str(&format!("\nmouseover {mouseover}\n"));
        let window = Call::new(Op::Window).run();
        if window.result != 0 {
            out.push_str(&format!("window {} {}\n", window.i(0), window.i(1)));
        }
        // Publish only the visible screen's own model. HUD controls are exposed by widget probes.
        if let Some((combos, checks)) = crate::iced_ui::fixture_lobby_view(form_id) {
            for (i, sel, lines) in combos {
                out.push_str(&format!("combo {i} sel {} lines {}", sel.map_or(-1, i64::from), lines.len()));
                out.push_str(&text::lines(&lines));
            }
            for (i, checked) in checks {
                out.push_str(&format!("check {i} {}\n", checked as u32));
            }
        }
        // Publish the campaign and file picker lists in the fixture's original wire format.
        for (i, sel, lines) in crate::iced_ui::fixture_nav_lists(form_id).unwrap_or_default() {
            out.push_str(&format!("list {i} sel {} lines {}", sel.map_or(-1, i64::from), lines.len()));
            out.push_str(&text::lines(&lines));
        }
        // the settings form's too (iced_ui::fixture_settings_view), and its sliders' values
        if let Some(view) = crate::iced_ui::fixture_settings_view(form_id) {
            for (i, sel, lines) in view.combos {
                out.push_str(&format!("combo {i} sel {} lines {}", sel.map_or(-1, i64::from), lines.len()));
                out.push_str(&text::lines(&lines));
            }
            for (i, checked) in view.checks {
                out.push_str(&format!("check {i} {}\n", checked as u32));
            }
            for (i, value) in view.ranges {
                out.push_str(&format!("range {i} {value}\n"));
            }
        }
        #[cfg(not(test))]
        if form_id == crate::iced_ui::FORM_SCENARIO_EDITOR {
            let state = crate::screens::editor_form_ffi::editor_snapshot();
            let tab = state.current_tab;
            let sub = state.trigger_screen.map_or(-1, |idx| idx as i32);
            let players_page = if tab == 5 { state.player_page as i32 } else { -1 };
            let ui_hidden = i32::from(state.ui_hidden);
            out.push_str(&format!(
                "editor tab {tab} trigger_sub {sub} players_page {players_page} ui_hidden {ui_hidden}
"
            ));
        }
        #[cfg(not(test))]
        if form_id == crate::iced_ui::FORM_MODAL_DIALOG {
            if let Some(mode) = crate::iced_ui::fixture_modal_dialog_mode() {
                out.push_str(&super::force::modal_dialog_line(mode));
            }
        }
        #[cfg(not(test))]
        if form_id == crate::iced_ui::FORM_SPLASH {
            out.push_str(&crate::iced_ui::fixture_splash_line());
        }
        #[cfg(not(test))]
        if let Some(line) = crate::iced_ui::fixture_chat_input_line() {
            out.push_str(&line);
        }
        out.push_str(&super::scene::load_hold_line(super::scene::LoadPoint::Loaded));
        out.push_str(&super::scene::load_hold_line(super::scene::LoadPoint::Start));
        out.push_str(&super::scene::comm_hold_line());
        out.push_str(&crate::iced_ui::fixture_lines());
        out.push_str(&telem);
        out.push_str(&selection);
        let lobby = Call::new(Op::LobbySnapshot).run();
        if lobby.result != 0 {
            out.push_str("lobbyopen 1\n");
            for t in &lobby.sink.texts {
                out.push_str(&String::from_utf8_lossy(t));
            }
        }
        let temporary = format!("{dir}/ui-state.tmp");
        if std::fs::write(&temporary, text::text_mode(&out)).is_err() {
            return false;
        }
        if std::fs::remove_file(format!("{dir}/frame.request")).is_ok() {
            FRAME_WANTED.store(true, Ordering::SeqCst); // the driver asks for the next presented frame
        }
        text::replace_with(&temporary, &format!("{dir}/ui-state.txt"));
        top.is_some_and(|screen| execute(dir, screen, last))
    });
    // the iced screens synced with the command's effect before the next ui-state: one pump of the UI thread's waited
    // for, outside the UI's copy lock (the pump's screen actions take it)
    if pump && !crate::iced_ui::await_pump(PUMP_WAIT) {
        host::stderr("TEST UI the UI thread did not pump the iced screens in time\n");
    }
}

fn verdict(verdict: &str, op: &str, control: u64, value: u64, form: u64, seq: u64, top: u64) {
    host::stderr(&format!(
        "TEST UI {verdict} {op} control {control} value {value} on form {form} (seq {seq}, top form {top})\n"
    ));
}

/// `<seq> editorstep <form> 0 <words>` (the 0: a command reads at least four fields): one line of the scripted
/// editor's language (tools/sim_editor, `sed_steps.rs`: `place`, `tab`, `blank`, ...) run in the live game's
/// scenario editor, on a thread of its own (the step waits for the UI thread, whose copy lock this poll holds). Its
/// end goes to stderr: `TEST UI editor-step <done|unknown|unfinished> (seq N)`, then the step's output lines.
fn editor_step(seq: u64, line: &[u8]) -> &'static str {
    let words: Vec<String> = String::from_utf8_lossy(line).split_whitespace().skip(4).map(str::to_owned).collect();
    if words.is_empty() {
        return "rejected";
    }
    std::thread::spawn(move || {
        use crate::sim_driver::editor::Step;
        let (end, out) = match crate::sim_driver::sed_steps::step(&words) {
            Step::Done(out) => ("done", out),
            Step::Unknown => ("unknown", Vec::new()),
            Step::Unfinished => ("unfinished", Vec::new()),
        };
        let mut text = format!("TEST UI editor-step {end} (seq {seq})\n");
        for l in out {
            text.push_str(&l);
            text.push('\n');
        }
        host::stderr(&text);
    });
    "editor-step"
}

/// The newest line of <dir>/test.command, once per sequence number, only while its form is on top (under the UI's
/// copy lock) -> whether the iced screens should be synced with it (a pump of the UI thread awaited).
fn execute(dir: &str, screen: u32, last: &mut u64) -> bool {
    let form_id = u64::from(screen);
    let Ok(bytes) = std::fs::read(format!("{dir}/test.command")) else { return false };
    let line = text::first_line(&bytes);
    if line.is_empty() {
        return false;
    }
    let cmd = text::command(line);
    if cmd.fields < 4 || cmd.seq <= *last {
        return false;
    }
    *last = cmd.seq;
    let (seq, op, a, b, c, d) = (cmd.seq, cmd.op.as_str(), cmd.a, cmd.b, cmd.c, cmd.d);
    let five = cmd.fields >= 5;
    if op.starts_with("won") {
        // a lobby command, run on the lobby's message loop (the verdict comes from there)
        let posted = Call::new(Op::LobbyPost).i(&[seq as i64]).s(&format!("{op} {a} {b}")).go() != 0;
        verdict(if posted { "lobby-posted" } else { "rejected" }, op, a, b, 0, seq, form_id);
        return false;
    }
    let on_form = a == form_id;
    let mouse = host::state() & host::EE_FIXTURE_STATE_MOUSE != 0;
    let mut result = "rejected";
    if on_form && op == "click" {
        let triggered = u32::try_from(b).is_ok_and(|slot| {
            crate::iced_ui::nav_click(screen, slot).unwrap_or_else(|| crate::iced_ui::fixture_hud_click(screen, slot))
        });
        if triggered {
            result = "triggered";
        }
    } else if on_form && op == "screenevent" {
        if u32::try_from(b).is_ok_and(|event| crate::iced_ui::fixture_screen_event(screen, event)) {
            result = "screen-event";
        }
    } else if op == "zoom" && five && on_form {
        crate::gamecpp::camera_io::set_zoom(c as f32 / 100.0); // the camera zoom (100 = the original's farthest)
        result = "zoomed";
    } else if op == "pointer" && five && on_form && mouse {
        hold_pointer(seq, b as f32, c as f32, if cmd.fields >= 6 && d <= 60000 { d } else { 0 });
        host::ui_update();
        result = "pointer-moved";
    } else if op == "lclick" && five && on_form && mouse {
        hold_release();
        host::mouse_set(b as f32, c as f32);
        host::ui_update();
        std::thread::spawn(|| {
            // not under the UI lock: the UI thread reads the button between the two
            host::sleep_ms(300);
            // Follow the window pump's mouse routing. Sending button events directly
            // to the world would clear the selection underneath an Iced command.
            use iced_core::mouse::{Button, Event};
            if !crate::iced_ui::offer_mouse(iced_core::Event::Mouse(Event::ButtonPressed(Button::Left))) {
                host::input(host::EE_FIXTURE_MOUSE_DOWN, 1);
            }
            host::sleep_ms(200);
            if !crate::iced_ui::offer_mouse(iced_core::Event::Mouse(Event::ButtonReleased(Button::Left))) {
                host::input(host::EE_FIXTURE_MOUSE_UP, 1);
            }
        });
        result = "clicked";
    } else if op == "key" && five && on_form && b > 0 && b < 0x100 && c <= 10000 {
        std::thread::spawn(move || {
            host::input(host::EE_FIXTURE_KEY_DOWN, b as i64);
            host::sleep_ms(c);
            host::input(host::EE_FIXTURE_KEY_UP, b as i64);
        });
        result = "key-pressed";
    } else if op == "wheel" && five && on_form && b <= 1 && c > 0 && c <= 20 {
        let notch = if b == 0 { 1.0f32 } else { -1.0 };
        std::thread::spawn(move || {
            for _ in 0..c {
                host::input_event(host::EE_FIXTURE_MOUSE_WHEEL, 0, notch);
                host::sleep_ms(100);
            }
        });
        result = "wheeled";
    } else if let Some(act) = (on_form && five).then(|| model_action(op, c)).flatten() {
        if crate::iced_ui::fixture_model_act(a as u32, b as u32, act) {
            result = "model-queued";
        }
    } else if op == "iclick" && (on_form || crate::iced_ui::lobby_covered()) {
        // WON lobby windows have their own visible widget stack.
        if crate::iced_ui::fixture_click(a as u32, b as usize) {
            result = "iced-clicked";
        }
    } else if op == "itype" && (on_form || crate::iced_ui::lobby_covered()) {
        // one character typed into the focused iced input (0: its text deleted)
        if crate::iced_ui::fixture_type(a as u32, char::from_u32(b as u32).filter(|&c| c != '\0')) {
            result = "iced-typed";
        }
    } else if op == "chat" && on_form && host::state() & host::EE_FIXTURE_STATE_UI != 0 {
        Call::new(Op::Chat).go();
        result = "chat-added";
    } else if op == "boxselect" && on_form && super::boxsel::supports(screen) {
        hold_release();
        result = super::boxsel::start(seq, line, screen);
    } else if op == "draghold" && on_form && super::boxsel::supports(screen) {
        hold_release();
        result = super::boxsel::start_hold(seq, line, screen);
    } else if op == "dragrelease" && on_form {
        result = super::boxsel::release_hold(seq);
    } else if op == "cast" && five && on_form && b > 0 && c < 1000 {
        std::thread::spawn(move || super::cast::run(b as i64, c as i64));
        result = "cast-started";
    } else if op == "order" && on_form {
        hold_release();
        result = super::orders::start(seq, b);
    } else if op == "pickselect" && five && on_form && b <= 0xffff {
        hold_release();
        result = super::orders::pick_select(b);
    } else if op == "halt" && five && on_form {
        super::scene::halt(c);
        result = "halted";
    } else if op == "freeze" && five && on_form && c <= u64::from(u32::MAX) {
        super::scene::freeze((b != 0).then_some(c as u32));
        result = "frozen";
    } else if cfg!(feature = "test_profile") && op == "loadhold" && five && b <= 1 && c <= 1 {
        // (any top form: it is set before the start, while the lobby has the screen; `b` 1: before the load begins)
        let at = if b == 1 { super::scene::LoadPoint::Start } else { super::scene::LoadPoint::Loaded };
        super::scene::load_hold(at, c != 0);
        result = "load-held";
    } else if cfg!(feature = "test_profile") && op == "commhold" && five && on_form {
        super::scene::comm_hold(c);
        result = "comm-held";
    } else if cfg!(feature = "test_profile") && op == "chatobserver" && five && on_form && c <= 1 {
        super::force::force_chat_observer(c != 0);
        result = "chat-observer";
    } else if op == "camera" && five && on_form && b <= 10_000_000 && c <= 10_000_000 {
        super::scene::camera(b as f32 / 100.0, c as f32 / 100.0);
        result = "camera-moved";
    } else if let Some(forced) = (cfg!(feature = "test_profile") && op == "dialog" && on_form)
        .then(|| super::force::ForcedDialog::try_from(b).ok())
        .flatten()
    {
        super::force::dialog(forced);
        result = "dialog-shown";
    } else if op == "editorstep" && on_form {
        result = editor_step(seq, line);
    } else if op == "lselect"
        && five
        && on_form
        && crate::iced_ui::nav::model_backed(a as u32)
            .is_some_and(|screen| crate::iced_ui::fixture_nav_list_select(screen, b as u32, c as u32))
    {
        // a model-backed screen's list (its model's), its selection changed as its keys change it
        result = "list-selected";
    }
    // The iced screens' stack follows a UI-changing command before the next ui-state: the poll waits for the UI
    // thread's next pump. Never pumped from this thread: the pump reads the navigation stack and the screens' shared
    // scratch (a campaign's scenario lists, ...) and runs the screens' actions, all the UI thread's, which pumps on
    // without this thread's lock (a pump from here raced it: heap corruption at the campaign scenario screen). Not
    // while an iced screen covers the WON lobby: the lobby's own wait filter pumps those.
    verdict(result, op, b, c, a, seq, form_id);
    result != "rejected"
        && matches!(
            op,
            "click" | "screenevent" | "iclick" | "itype" | "mselect" | "mcheck" | "mclick" | "mrange" | "medit"
        )
        && !crate::iced_ui::lobby_covered()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::iced_ui::{FixtureAct, FORM_SETTINGS};

    #[test]
    fn model_does_not_inherit_the_covered_hud() {
        assert_eq!(mouseover(crate::iced_ui::FORM_MAIN_GAME, || Some(3)), 3);
        assert_eq!(mouseover(FORM_SETTINGS, || panic!("queried covered HUD")), -1);
        assert!(!super::super::boxsel::supports(FORM_SETTINGS));
        assert!(super::super::boxsel::supports(crate::iced_ui::FORM_SCENARIO_EDITOR));
    }

    #[test]
    fn fixture_values_go_to_the_model() {
        assert!(matches!(model_action("mselect", 4), Some(FixtureAct::Pick(4))));
        assert!(model_action("mselect", u64::MAX).is_none());
        assert!(matches!(model_action("medit", 4242), Some(FixtureAct::Number(4242))));
        assert!(matches!(model_action("mcheck", 1), Some(FixtureAct::Check(true))));
        assert!(matches!(model_action("mrange", 30), Some(FixtureAct::Range(30))));
        assert!(matches!(model_action("mclick", 0), Some(FixtureAct::Click)));
        for op in ["clickevent", "check", "editnum", "select"] {
            assert!(model_action(op, 0).is_none());
        }
    }
}
