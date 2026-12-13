//! Objects shared by successive calls on the UI thread. Each object has a
//! stable address for the life of the process. OnceLock serializes construction,
//! not subsequent use. Native consumers still require UI-thread access.
use std::sync::{
    atomic::{AtomicPtr, Ordering},
    OnceLock,
};

#[cfg_attr(test, allow(dead_code))]
pub(crate) mod geometry;
#[cfg_attr(test, allow(dead_code))]
pub(crate) mod values;

/// Keep the allocation alive even when a caller temporarily relinquishes its pointer.
/// Returning a pointer avoids creating a reference that could span a nested UI call.
pub(crate) struct Object<T>(OnceLock<AtomicPtr<T>>);
impl<T> Object<T> {
    pub(crate) const fn new() -> Self {
        Self(OnceLock::new())
    }
    pub(crate) fn get(&self, make: impl FnOnce() -> Box<T>) -> *mut T {
        self.0.get_or_init(|| AtomicPtr::new(Box::into_raw(make()))).load(Ordering::Relaxed)
    }
}

#[allow(non_camel_case_types, clippy::enum_variant_names)]
#[derive(Clone, Copy)]
pub(crate) enum WideSlot {
    kScratchCBFormat,
    kScratchCBString,
    kScratchCEMFormat,
    kScratchCEMMessage,
    kScratchCFFormat,
    kScratchCFText,
    kScratchCampaignEditorKept,
    kScratchCampaignEditorTranslated,
    kScratchCampaignError,
    kScratchChatLogString,
    kScratchCivcName,
    kScratchLobbyMissing,
    kScratchMFFormat,
    kScratchPTFormat,
    kScratchPTName,
    kScratchPdcsName,
    kScratchPgsError,
    kScratchPgsFileName,
    kScratchSBSuffix,
    kScratchSBTString,
    kScratchShimMessage,
    kScratchTextFormat,
    kScratchTextOut,
}
impl WideSlot {
    pub(crate) const COUNT: usize = Self::kScratchTextOut as usize + 1;
}

#[cfg(not(test))]
#[allow(non_camel_case_types, clippy::enum_variant_names)]
#[derive(Clone, Copy)]
pub(crate) enum SpecSlot {
    kScratchCampaignEditorDirectory,
    kScratchTextDirectory,
    kScratchCEMDelete,
    kScratchScenario,
}
#[cfg(not(test))]
impl SpecSlot {
    pub(crate) const COUNT: usize = Self::kScratchScenario as usize + 1;
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn constructors_run_once_and_storage_is_distinct() {
        static A: Object<u64> = Object::new();
        static B: Object<u64> = Object::new();
        let first = A.get(|| Box::new(7));
        assert_eq!(first, A.get(|| panic!("duplicate construction")));
        assert_ne!(first, B.get(|| Box::new(9)));
    }
}
