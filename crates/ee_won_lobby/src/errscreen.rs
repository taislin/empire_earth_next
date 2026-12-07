//! The lobby's top container and its "Lobby Error" dialog (LobbyErrorScreen.cpp's LobbyGetContainer, R6 WON lobby and
//! network round 35) composed in Rust: the lobby's container while the lobby is up; after a failed start the error
//! dialog, built once (a background, a wrapping centred label with the start's error, an Ok button, their layouts)
//! and kept in `gLobbyFailureDialog`; NULL otherwise. Each C++ statement is one op of the host (LobbyErrorScreen.cpp's
//! `ErrorScreenHost`); the original's locals are the host's statics, made where the locals were and released in the
//! reverse order at the end of their scope.
//!
//! Reach: every LAN game takes the container (the first branch); the error dialog shows only after a failed lobby
//! start, which no LAN game makes: won_logic35_test runs the original against this over a stand-in world.

/// The host's ops: each one C++ statement.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonErrScreenOp {
    /// `gLobbyData.get() != NULL` (0 or 1).
    PrvExists = 1,
    /// `(Container*)gLobbyData->mLobbyContainer.get()`.
    PrvContainer,
    /// `gLobbyInitFailed` (0 or 1).
    InitFailed,
    /// `gLobbyFailureDialog.get() != NULL` (0 or 1).
    FailureExists,
    /// `(Container*)gLobbyFailureDialog.get()`.
    FailureGet,
    /// `sErrDialog = new Dialog`.
    DialogNew,
    /// `sErrDialog->SetEndOnEscape(0)`.
    DialogNoEscape,
    /// `sErrBackground = WONShellNew(EeWonShellKind::MsDlgBack)`.
    BackgroundNew,
    /// `sErrLabel = new Label`.
    LabelNew,
    /// `sErrLabel->SetWrap(true)`.
    LabelWrap,
    /// `sErrLabel->SetHorzAlign(HorzAlign_Center)`.
    LabelCenter,
    /// `sErrLabel->SetAdjustHeightToFitText(true)`.
    LabelFit,
    /// `sErrText = GUIString("Lobby Error\n\n")`.
    TextNew,
    /// `sErrText.append(gLobbyInitError)`.
    TextAppendError,
    /// `sErrLabel->SetText(sErrText, true)`.
    LabelSetText,
    /// `sErrOkText = GUIString("Ok")`.
    OkTextNew,
    /// `sErrButton = static_cast<Button*>(WONShellNew(EeWonShellKind::MsButton, (intptr_t)&sErrOkText))`.
    ButtonNew,
    /// `sErrButton->SetButtonFlags(0x100, true)`.
    ButtonFlags,
    /// `sErrButton->SetSizeAtLeast(100, 0)`.
    ButtonSize,
    /// `sErrButton->RequestFocus()`.
    ButtonFocus,
    /// `sErrDialog->Fn2F6140(sErrBackground.get(), 3, sErrDialog.get(), 0, 0, 0, 0, 0)`.
    LayoutBackground,
    /// `sErrDialog->Fn2F6140(sErrLabel.get(), 0x1001, sErrDialog.get(), 10, 0, -20, 0, 0)`.
    LayoutLabel,
    /// `sErrDialog->AddChildLayout(new CenterLayout(sErrDialog.get(), sErrButton.get(), true, false), 0)`.
    CenterButton,
    /// `sErrDialog->Fn2F6140(sErrButton.get(), 0x200, sErrLabel.get(), 0, 20, 0, 0, 0)`.
    LayoutButton,
    /// `sErrVertical = new CenterLayout(sErrDialog.get(), sErrLabel.get(), false, true)`.
    VerticalNew,
    /// `sErrVertical->Add(sErrButton.get())`.
    VerticalAdd,
    /// `sErrDialog->AddChildLayout(sErrVertical, 0)`.
    VerticalLayout,
    /// `sErrDialog->AddChild(sErrBackground.get())`.
    AddBackground,
    /// `sErrDialog->AddChild(sErrLabel.get())`.
    AddLabel,
    /// `sErrDialog->AddChild(sErrButton.get())`.
    AddButton,
    /// `gLobbyFailureDialog = sErrDialog`.
    FailureSet,
    /// `sErrButton = NULL`.
    ButtonDrop,
    /// `sErrOkText = GUIString()`.
    OkTextDrop,
    /// `sErrText = GUIString()`.
    TextDrop,
    /// `sErrLabel = NULL`.
    LabelDrop,
    /// `sErrBackground = NULL`.
    BackgroundDrop,
    /// `sErrDialog = NULL`.
    DialogDrop,
    /// `gLobbyInitError`'s text (its data; the game's build, R6 WON round 54).
    InitError,
}

/// The host: `(op) -> result`.
pub type EeWonErrScreenHostFn = Option<fn(op: EeWonErrScreenOp) -> isize>;

/// LobbyGetContainer over `out`.
fn container(out: &dyn Fn(EeWonErrScreenOp) -> isize) -> isize {
    use EeWonErrScreenOp as O;
    if out(O::PrvExists) != 0 {
        return out(O::PrvContainer);
    }
    if out(O::InitFailed) == 0 {
        return 0;
    }
    if out(O::FailureExists) == 0 {
        // the dialog and its parts, in the original's statement order; then its locals' ends, last made first
        let build = [
            O::DialogNew,
            O::DialogNoEscape,
            O::BackgroundNew,
            O::LabelNew,
            O::LabelWrap,
            O::LabelCenter,
            O::LabelFit,
            O::TextNew,
            O::TextAppendError,
            O::LabelSetText,
            O::OkTextNew,
            O::ButtonNew,
            O::ButtonFlags,
            O::ButtonSize,
            O::ButtonFocus,
            O::LayoutBackground,
            O::LayoutLabel,
            O::CenterButton,
            O::LayoutButton,
            O::VerticalNew,
            O::VerticalAdd,
            O::VerticalLayout,
            O::AddBackground,
            O::AddLabel,
            O::AddButton,
            O::FailureSet,
            O::ButtonDrop,
            O::OkTextDrop,
            O::TextDrop,
            O::LabelDrop,
            O::BackgroundDrop,
            O::DialogDrop,
        ];
        if ee_won_gui::compobj::is_real_game() {
            game_build(out);
        } else {
            for op in build {
                out(op);
            }
        }
    }
    out(O::FailureGet)
}

/// The error dialog the game's build made (`sErrDialog`, kept while the host's `FailureSet` takes it).
static GAME_DIALOG: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

/// The dialog the game's build made, for the host's `FailureSet` (`gLobbyFailureDialog = sErrDialog`; no reference
/// added).
pub(crate) fn ee_won_lobby_error_dialog() -> *mut std::ffi::c_void {
    GAME_DIALOG.load(std::sync::atomic::Ordering::Acquire) as *mut std::ffi::c_void
}

/// The error dialog's statements in the game (WONLobbyPrv.cpp's ErrorScreenHost until R6 WON round 54) over the
/// Rust-made widgets, the original's locals here, made in its order and released last made first; the lobby's state
/// (the start's error, the failure dialog) stays the host's.
fn game_build(out: &dyn Fn(EeWonErrScreenOp) -> isize) {
    use ee_won_gui::compmade as cm;
    use ee_won_gui::compobj::EeWonCompCall as K;
    use ee_won_gui::labelobj::EeWonLabelCall as LC;
    use ee_won_gui::layoutobj as lo;
    use ee_won_gui::shell::EeWonShellKind as SK;
    use std::ffi::c_void;
    let hold = |p: isize| crate::hostops::rc(true, p);
    let drop_ref = |p: isize| crate::hostops::rc(false, p);
    let v = |p: isize| p as *mut c_void;
    // the dialog (no Escape), the background, the wrapping centred label fitted to its text
    let dialog = cm::ee_won_comp_made_new(cm::EeWonMadeClass::Dialog, 0) as isize;
    hold(dialog);
    if let Some(d) = ee_won_gui::registry::lookup_arc::<ee_won_gui::dialogobj::EeWonDialog>(dialog) {
        d.call(ee_won_gui::dialogobj::EeWonDlgCall::SetEndOnEscape, 0, 0, 0);
    }
    let background = ee_won_gui::shell::ee_won_shell_new_game(SK::MsDlgBack, 0, 0, 0) as isize;
    hold(background);
    let label = cm::ee_won_label_made_new() as isize;
    hold(label);
    cm::ee_won_label_made_call(v(label), LC::SetWrap, 1, 0);
    cm::ee_won_label_made_call(v(label), LC::SetHorzAlign, 1, 0); // HorzAlign_Center
    cm::ee_won_label_made_call(v(label), LC::SetAdjustHeightToFitText, 1, 0);

    // "Lobby Error\n\n" and the start's error
    let text = crate::lobbytext::held(crate::lobbytext::narrow_new(c"Lobby Error\n\n".as_ptr() as isize, 13));
    let slot = std::cell::Cell::new(text);
    let error = out(EeWonErrScreenOp::InitError);
    // SAFETY: the held text, the start's live error text
    unsafe { crate::lobbytext::append_text(slot.as_ptr() as *mut *mut ee_won_gui::guistrobj::EeWonGstr, error) };
    // SAFETY: the label, a GUIString (its data's slot)
    unsafe { cm::ee_won_label_made_set_text(v(label), slot.as_ptr() as *const c_void, true) };
    // the Ok button: flags, at least 100 wide, the focus
    let ok = crate::lobbytext::held(crate::lobbytext::narrow_new(c"Ok".as_ptr() as isize, 2));
    let button = ee_won_gui::shell::ee_won_shell_new_game(SK::MsButton, &ok as *const isize as isize, 0, 0) as isize;
    hold(button);
    ee_won_gui::btnobj::ee_won_btn_call(
        cm::ee_won_btn_made(v(button)),
        ee_won_gui::btnobj::EeWonBtnCall::SetButtonFlags,
        0x100,
        1,
        0,
    );
    crate::widgets::kcall(button, K::SetSizeAtLeast, 100, 0);
    crate::widgets::kcall(button, K::RequestFocus, 0, 0);
    // the layouts: the background over the dialog, the label across it, the button centred under the label, the two
    // centred vertically
    lo::add_child(dialog, background, 3, dialog, 0, 0, 0, 0);
    lo::add_child(dialog, label, 0x1001, dialog, 10, 0, -20, 0);
    lo::add_center(dialog, &[button], true, false);
    lo::add_child(dialog, button, 0x200, label, 0, 20, 0, 0);
    lo::add_center(dialog, &[label, button], false, true);
    if let Some(d) = crate::widgets::container(dialog) {
        for c in [background, label, button] {
            d.call(ee_won_gui::ctobj::EeWonCtCall::AddChild, c, 0, 0);
        }
    }
    GAME_DIALOG.store(dialog, std::sync::atomic::Ordering::Release);
    out(EeWonErrScreenOp::FailureSet);
    GAME_DIALOG.store(0, std::sync::atomic::Ordering::Release);
    drop_ref(button);
    crate::lobbytext::release(ok);
    crate::lobbytext::release(slot.get());
    drop_ref(label);
    drop_ref(background);
    drop_ref(dialog);
}

/// `LobbyGetContainer()`: the lobby's container, the error dialog after a failed start, or NULL (0).
pub(crate) fn ee_won_lobby_error_container(host: EeWonErrScreenHostFn) -> isize {
    container(&|op| {
        if let Some(r) = crate::gameprv::errscreen_op(op) {
            return r;
        }
        match host {
            Some(f) => f(op),
            None => 0,
        }
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn run(prv: bool, failed: bool, exists: bool) -> (isize, Vec<EeWonErrScreenOp>) {
        let log = RefCell::new(Vec::new());
        let r = container(&|op| {
            log.borrow_mut().push(op);
            match op {
                EeWonErrScreenOp::PrvExists => prv as isize,
                EeWonErrScreenOp::PrvContainer => 11,
                EeWonErrScreenOp::InitFailed => failed as isize,
                EeWonErrScreenOp::FailureExists => exists as isize,
                EeWonErrScreenOp::FailureGet => 22,
                _ => 0,
            }
        });
        (r, log.into_inner())
    }

    #[test]
    fn the_container_the_dialog_or_nothing() {
        assert_eq!(run(true, true, false).0, 11);
        assert_eq!(run(false, false, false), (0, vec![EeWonErrScreenOp::PrvExists, EeWonErrScreenOp::InitFailed]));
        let (r, log) = run(false, true, true);
        assert_eq!(r, 22);
        assert_eq!(log.len(), 4);
        let (r, log) = run(false, true, false);
        assert_eq!(r, 22);
        assert_eq!(log.len(), 4 + 32);
        assert_eq!(log[3], EeWonErrScreenOp::DialogNew);
        assert_eq!(log[log.len() - 2], EeWonErrScreenOp::DialogDrop);
    }
}
