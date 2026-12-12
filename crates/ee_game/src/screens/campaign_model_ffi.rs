//! The campaign editor's model over its host (`campaign_model.rs`; `campaign_model_calls.rs` over
//! `UI Events/EEScreens.cpp`'s shims: the edited `EECampaign` and the files). The editor's events reach the model through
//! [`call`], [`text`] and [`put`] (their host answers the model's ops here, before C++).

use std::sync::Mutex;

use crate::screens::campaign_model::{CampaignModel, CampaignModelHost};

/// The model (the original's `gCampaignEditor` but its campaign). No host op re-enters the editor's events, so the
/// lock is held across the model's host calls.
static MODEL: Mutex<CampaignModel> = Mutex::new(CampaignModel {
    campaigns: Vec::new(),
    available: Vec::new(),
    password: Vec::new(),
    is_new: false,
    password_entered: false,
    error: Vec::new(),
    list_ok: false,
});

struct Cpp;

impl CampaignModelHost for Cpp {
    fn call(&mut self, op: u32, a: u32, text: &[u8]) -> u32 {
        crate::screens::campaign_model_calls::call(&mut crate::screens::game_cpp::Ffi, op, a, text)
    }
    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        crate::screens::campaign_model_calls::text(&mut crate::screens::game_cpp::Ffi, which, arg)
    }
}

fn model() -> std::sync::MutexGuard<'static, CampaignModel> {
    MODEL.lock().unwrap_or_else(|e| e.into_inner())
}

/// The model's answer to an editor call (`EE_SCREENS_GAME_CE_*`); `None` for the toolkit's and the other calls.
pub(crate) fn call(op: u32) -> Option<u32> {
    model().op(&mut Cpp, op)
}

/// The model's text (`EE_SCREENS_TEXT_CE_FIELD`, `_LIST`, `_ERROR`); `None` for another.
pub(crate) fn text(which: u32, arg: u32) -> Option<Vec<u8>> {
    model().text(&mut Cpp, which, arg)
}

/// The model's put (`EE_SCREENS_TEXT_CE_SET_FIELD` .. `_LOAD`); `None` for another.
pub(crate) fn put(which: u32, arg: u32, text: &[u8]) -> Option<u32> {
    model().put(&mut Cpp, which, arg, text)
}
