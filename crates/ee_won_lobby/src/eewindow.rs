//! Lobby session lifecycle and transfer of input between the game and iced.
//! Showing the lobby captures the back buffer dimensions needed to translate
//! cursor positions between game pixels and client coordinates on return.

use super::{EeWonEeGlue, EeWonEeGlueOp as Op};
use std::sync::atomic::{AtomicIsize, Ordering};

/// `sEELobbyWidth`, `sEELobbyHeight`: the back buffer's size when the lobby was last shown over it (`long`).
static WIDTH: AtomicIsize = AtomicIsize::new(0);
static HEIGHT: AtomicIsize = AtomicIsize::new(0);

/// The drivers' reset of the remembered sizes.
#[cfg(test)]
pub(crate) fn reset() {
    WIDTH.store(0, Ordering::Relaxed);
    HEIGHT.store(0, Ordering::Relaxed);
}

impl EeWonEeGlue {
    /// Start the network core and resources, then show and run the lobby.
    pub(crate) fn window_open(&self) {
        if self.op1(Op::IsLobbyOpen, 0) != 0 {
            return;
        }
        if self.game.load(Ordering::Relaxed) {
            crate::lobbyqueue::open();
        }
        for op in [Op::SetOpenTrue, Op::CoreNew, Op::CoreSetPumpThread, Op::CoreStartup, Op::RootSoundDecoder] {
            self.op1(op, 0);
        }
        self.op1(Op::GlueInit, 0);
        self.op1(Op::Show, 0);
        self.op1(Op::LobbyStart, 0);
        self.run_loop_then(Box::new(|| {}));
    }

    /// EELobbyShow: the lobby in the game's place, the cursor where it was, the game's input suspended.
    pub(crate) fn window_show(&self) {
        if self.op1(Op::IsShown, 0) != 0 || !crate::lobbyqueue::is_open() {
            return;
        }
        let window = self.op1(Op::GameOsWindow, 0);
        let input = self.host().window;
        let mut cursor = [0.0f32; 2];
        let mouse = self.op1(Op::MouseExists, 0) != 0;
        if mouse {
            if let Some(input) = input {
                cursor = (input.position)();
            }
            self.op1(Op::MouseSetPointer, 6);
        }
        if let Some([width, height]) = input.and_then(|input| (input.back_buffer_size)()) {
            WIDTH.store(width as isize, Ordering::Relaxed);
            HEIGHT.store(height as isize, Ordering::Relaxed);
        }
        self.op1(Op::LobbyLock, 0);
        self.op1(Op::SetShown, 1);
        if self.op1(Op::KeyboardExists, 0) != 0 {
            self.op1(Op::KeyboardSuspend, 0);
        }
        if self.op1(Op::MouseInputExists, 0) != 0 {
            self.op1(Op::MouseInputSuspend, 0);
        }
        self.op1(Op::LobbyUnlock, 0);
        self.op1(Op::TextInputStart, window);
        self.op1(Op::CursorShow, 1);
        let (w, h) = (WIDTH.load(Ordering::Relaxed), HEIGHT.load(Ordering::Relaxed));
        if self.op1(Op::MouseExists, 0) != 0 && window != 0 && w > 0 && h > 0 {
            // the game's pointer is in back buffer pixels, the window's in client pixels: `(int32_t)(x * width /
            // sEELobbyWidth)`, float arithmetic
            let size = input.map_or([0; 2], |input| (input.client_size)(window));
            let x = (cursor[0] * size[0] as f32 / w as f32) as i32;
            let y = (cursor[1] * size[1] as f32 / h as f32) as i32;
            self.op(Op::MouseWarp, window, x as isize, y as isize, 0, 0, 0);
        }
    }

    /// EELobbyHide: the game's window back, its input resumed and its pointer where the system pointer is.
    pub(crate) fn window_hide(&self) {
        if self.op1(Op::IsShown, 0) == 0 || !crate::lobbyqueue::is_open() {
            return;
        }
        let window = self.op1(Op::GameOsWindow, 0);
        let input = self.host().window;
        let (pointer, size) = match input {
            Some(input) if window != 0 => ((input.pointer)(window), (input.client_size)(window)),
            _ => ([0; 2], [0; 2]),
        };
        self.op1(Op::LobbyLock, 0);
        self.op1(Op::SetShown, 0);
        self.op1(Op::LobbyUnlock, 0);
        self.op1(Op::RedrawAll, 0);
        if self.op1(Op::KeyboardExists, 0) != 0 {
            self.op1(Op::KeyboardResume, 0);
        }
        if self.op1(Op::MouseInputExists, 0) != 0 {
            self.op1(Op::MouseInputResume, 0);
        }
        self.op1(Op::CursorSetDefault, 0);
        self.op1(Op::CursorShow, 0);
        if self.op1(Op::MouseExists, 0) != 0 {
            let mut at = [0.0f32; 2];
            if size[0] > 0 && size[1] > 0 {
                // `(float)x * sEELobbyWidth / width`
                at[0] = pointer[0] as f32 * WIDTH.load(Ordering::Relaxed) as f32 / size[0] as f32;
                at[1] = pointer[1] as f32 * HEIGHT.load(Ordering::Relaxed) as f32 / size[1] as f32;
            }
            if let Some(input) = input {
                (input.set_position)(at);
            }
            self.op1(Op::MouseSetPointer, 0);
        }
    }

    /// EELobbyClose: the lobby session and WONAPI core gone, the game's music volume back.
    pub(crate) fn window_close(&self) {
        if self.op1(Op::IsLobbyOpen, 0) == 0 {
            return;
        }
        self.op1(Op::SetOpenFalse, 0);
        self.op1(Op::Hide, 0);
        for op in [Op::GlueLobbyShutdown, Op::CoreShutdown, Op::CoreDelete, Op::CoreClear] {
            self.op1(op, 0);
        }
        if self.game.load(Ordering::Relaxed) {
            crate::lobbyrun::exit();
            crate::lobbyqueue::close();
        }
        // port: The game draws its own cursor once the lobby closes.
        self.op1(Op::CursorShow, 0);
        if self.op1(Op::HasSoundManager, 0) != 0 {
            self.op1(Op::MusicVolumeRestore, 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::{EeWonEeGlue, EeWonEeGlueOp as Op};
    use std::cell::RefCell;

    thread_local! {
        static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        static SHOWN: RefCell<bool> = const { RefCell::new(false) };
    }

    // a game with a window, a mouse at (100, 50), an 800 x 600 back buffer and a 1600 x 1200 client, the pointer at
    // (300, 150)
    fn host(op: Op, a: isize, b: isize, c: isize, _: isize, _: isize, _: isize) -> isize {
        LOG.with(|l| l.borrow_mut().push(format!("{op:?} {a} {b} {c}")));
        match op {
            Op::IsShown => SHOWN.with(|s| *s.borrow()) as isize,
            Op::SetShown => {
                SHOWN.with(|s| *s.borrow_mut() = a != 0);
                0
            }
            Op::MouseExists | Op::KeyboardExists | Op::MouseInputExists => 1,
            Op::GameOsWindow => 0x77,
            _ => 0,
        }
    }

    #[test]
    fn show_and_hide_scale_the_pointer_between_the_back_buffer_and_the_window() {
        // the sizes are process-wide: eeglue_tests' replays reset them (EeWonEeGlueCall::Reset) under this lock,
        // and one between this show and hide made the pointer (0, 0) (WON lobby/net 45)
        let _l = crate::eegame::testgame::lock();
        super::reset();
        let g = EeWonEeGlue::new();
        let f = host;
        g.set_host(
            Some(f),
            Some(super::super::WindowInput {
                back_buffer_size: || Some([800, 600]),
                position: || [100.0, 50.0],
                client_size: |window| {
                    assert_eq!(window, 0x77);
                    [1600, 1200]
                },
                pointer: |window| {
                    assert_eq!(window, 0x77);
                    [300, 150]
                },
                set_position: |[x, y]| LOG.with(|l| l.borrow_mut().push(format!("at {x} {y}"))),
            }),
        );
        assert!(!crate::lobbyqueue::is_open());
        g.window_show();
        assert_eq!(LOG.with(|l| std::mem::take(&mut *l.borrow_mut())), ["IsShown 0 0 0"]);
        crate::lobbyqueue::open();
        g.window_show();
        let log = LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        assert!(log.contains(&"MouseSetPointer 6 0 0".to_string()));
        assert!(log.contains(&"MouseWarp 119 200 100".to_string()), "{log:?}");
        assert!(log.contains(&"KeyboardSuspend 0 0 0".to_string()));
        // shown: a second show does nothing
        g.window_show();
        assert_eq!(LOG.with(|l| std::mem::take(&mut *l.borrow_mut())).len(), 1);
        g.window_hide();
        let log = LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        assert!(log.contains(&"at 150 75".to_string()), "{log:?}");
        assert!(log.contains(&"KeyboardResume 0 0 0".to_string()));
        // Preserve signed pointer coordinates and fractions until the game clamps them.
        let mut window = g.host().window.unwrap();
        window.pointer = |_| [-3, 7];
        g.set_host(Some(f), Some(window));
        g.window_show();
        g.window_hide();
        let log = LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        assert!(log.contains(&"at -1.5 3.5".to_string()), "{log:?}");

        // A minimized client has no useful coordinate scale.
        window.client_size = |_| [0, 1200];
        g.set_host(Some(f), Some(window));
        g.window_show();
        g.window_hide();
        let log = LOG.with(|l| std::mem::take(&mut *l.borrow_mut()));
        assert!(log.contains(&"at 0 0".to_string()), "{log:?}");
        crate::lobbyqueue::close();
        super::reset();
    }
}
