//! Owned account form values. The status and terms continuations hold the
//! request until completion or cancellation. Host operations resolve its
//! generation-checked handle without a component event or a window.
use ee_won_core::{handles::HandleTable, text::WonText};
use std::sync::{Arc, Mutex, Weak};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Command {
    Login,
    Create,
    LostPassword,
    LostUsername,
    Query,
    Update,
}

#[cfg(test)]
impl Command {
    pub(crate) fn recorded(id: isize) -> Option<Self> {
        Some(match id {
            100010 => Self::Create,
            100018 => Self::LostPassword,
            100019 => Self::LostUsername,
            100035 => Self::Login,
            100040 => Self::Query,
            100060 => Self::Update,
            _ => return None,
        })
    }
}

#[derive(Default)]
pub(crate) struct Fields {
    pub username: Vec<u8>,
    pub password: Vec<u8>,
    pub email: Vec<u8>,
    pub new_password: WonText,
    pub remember: bool,
    pub newsletter: bool,
    pub month: u8,
    pub day: u8,
    pub year: u16,
}

struct Entry {
    fields: Mutex<Fields>,
    owner: Weak<Owner>,
}

static REQUESTS: HandleTable<Entry> = HandleTable::new(0xa7);

struct Owner {
    id: usize,
}

impl Drop for Owner {
    fn drop(&mut self) {
        REQUESTS.remove(self.id);
    }
}

pub(crate) struct HeldRequest(Arc<Owner>);

impl HeldRequest {
    pub(crate) fn new(fields: Fields) -> Self {
        Self(Arc::new_cyclic(|owner| Owner {
            id: REQUESTS.insert(Entry { fields: Mutex::new(fields), owner: owner.clone() }),
        }))
    }

    pub(crate) fn retain(id: isize) -> Option<Self> {
        REQUESTS.get(id as usize)?.owner.upgrade().map(Self)
    }

    pub(crate) fn raw(&self) -> isize {
        self.0.id as isize
    }
}

pub(crate) fn with_fields<R>(id: isize, read: impl FnOnce(&mut Fields) -> R) -> Option<R> {
    let request = REQUESTS.get(id as usize)?;
    let mut fields = request.fields.lock().unwrap_or_else(|e| e.into_inner());
    Some(read(&mut fields))
}
