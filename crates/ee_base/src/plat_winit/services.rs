//! Desktop services shared by the window system and the game's UI thread.

use std::ffi::CStr;
use std::io::Write;
use std::sync::Mutex;

use arboard::Clipboard;
use rfd::{MessageDialog, MessageDialogResult, MessageLevel};

use super::{on_main, set_last_error};

// Startup supplies these before the event loop and its State exist.
static APP: Mutex<(String, u32)> = Mutex::new((String::new(), 0));

pub fn PlatWindowSetAppName(name: &str, icon_resource: u32) {
    *APP.lock().unwrap_or_else(|poisoned| poisoned.into_inner()) = (name.to_owned(), icon_resource);
}

pub(super) fn app_name() -> String {
    APP.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).0.clone()
}

#[cfg(windows)]
pub(super) fn icon_resource() -> u32 {
    APP.lock().unwrap_or_else(|poisoned| poisoned.into_inner()).1
}

// Keep the clipboard alive until the event loop exits. On Linux the last setter
// serves the selection to other applications even after set_text returns.
fn with_clipboard<T: Send + 'static>(
    op: impl FnOnce(&mut Clipboard) -> Result<T, arboard::Error> + Send + 'static,
) -> Option<T> {
    let result = on_main(move |_, state| {
        let clipboard = match &mut state.clipboard {
            Some(clipboard) => clipboard,
            slot @ None => slot.insert(Clipboard::new()?),
        };
        op(clipboard)
    })?;
    match result {
        Ok(value) => Some(value),
        Err(arboard::Error::ContentNotAvailable) => None,
        Err(error) => {
            set_last_error(error.to_string().as_bytes());
            None
        }
    }
}

pub fn set_clipboard_text(text: &str) -> bool {
    let text = text.split('\0').next().unwrap_or_default().to_owned();
    with_clipboard(move |clipboard| clipboard.set_text(text)).is_some()
}

pub fn clipboard_text() -> Option<String> {
    let mut text = with_clipboard(Clipboard::get_text)?;
    if let Some(end) = text.find('\0') {
        text.truncate(end);
    }
    (!text.is_empty()).then_some(text)
}

/// Launch the URL's registered handler without waiting for the browser to close.
pub fn open_url(url: &str) -> bool {
    if url.trim().is_empty() {
        set_last_error(b"no URL");
        return false;
    }
    if let Err(error) = open::that_detached(url) {
        set_last_error(error.to_string().as_bytes());
        return false;
    }
    true
}

/// Simulation mode bypasses this callback in `plat_core::message`.
pub(super) fn show_message(title: &CStr, text: &CStr, flags: u32) {
    let level = if flags & 0x10 != 0 { MessageLevel::Error } else { MessageLevel::Info };
    let dialog = MessageDialog::new()
        .set_level(level)
        .set_title(title.to_string_lossy())
        .set_description(text.to_string_lossy());
    // Some Linux desktops lack the dialog helper. Keep startup failures visible
    // there and when the event loop has already stopped.
    if !matches!(on_main(move |_, _| dialog.show()), Some(MessageDialogResult::Ok)) {
        let prefix = if matches!(level, MessageLevel::Error) { "error: " } else { "" };
        let _ = writeln!(std::io::stderr(), "{prefix}{}: {}", title.to_string_lossy(), text.to_string_lossy());
    }
}
