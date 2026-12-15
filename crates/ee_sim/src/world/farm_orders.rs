//! Replant orders are local network inputs. The current communications
//! session owns the sender, including during a client-to-server migration.

use std::sync::{Arc, RwLock, Weak};

pub trait FarmOrders: Send + Sync {
    /// Allocate and transfer a replant record to this session, synchronously.
    fn replant(&self, unit_id: u32);
}

#[derive(Debug, Default)]
pub struct FarmInput(RwLock<Option<Weak<dyn FarmOrders>>>);

impl FarmInput {
    pub fn register(&self, owner: &Arc<dyn FarmOrders>) {
        *self.0.write().unwrap_or_else(|e| e.into_inner()) = Some(Arc::downgrade(owner));
    }

    pub fn unregister(&self, owner: &Arc<dyn FarmOrders>) {
        let mut current = self.0.write().unwrap_or_else(|e| e.into_inner());
        if current.as_ref().is_some_and(|w| w.ptr_eq(&Arc::downgrade(owner))) {
            *current = None;
        }
    }

    pub fn replant(&self, unit_id: u32) {
        // Recording and transport callbacks can replace the session. Drop the
        // registration guard first and never retry against a replacement.
        let session = self.0.read().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(Weak::upgrade);
        if let Some(session) = session {
            session.replant(unit_id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex;

    #[derive(Default)]
    struct Orders(Mutex<Vec<u32>>);

    impl FarmOrders for Orders {
        fn replant(&self, id: u32) {
            self.0.lock().unwrap().push(id);
        }
    }

    #[test]
    fn migration_does_not_retarget_or_disconnect_a_replacement() {
        let input = FarmInput::default();
        input.replant(0);
        let client = Arc::new(Orders::default());
        let server = Arc::new(Orders::default());
        let first: Arc<dyn FarmOrders> = client.clone();
        let second: Arc<dyn FarmOrders> = server.clone();
        input.register(&first);
        input.replant(12);
        input.register(&second);
        input.unregister(&first);
        input.replant(13);
        input.unregister(&second);
        input.replant(14);
        input.register(&first);
        input.replant(15);
        assert_eq!(*client.0.lock().unwrap(), [12, 15]);
        assert_eq!(*server.0.lock().unwrap(), [13]);
        drop(first);
        drop(client);
        assert!(input.0.read().unwrap().as_ref().unwrap().upgrade().is_none());
        input.replant(16);
    }

    #[test]
    fn dispatch_releases_registration_before_submission() {
        struct Migrating(Arc<FarmInput>, Arc<dyn FarmOrders>);
        impl FarmOrders for Migrating {
            fn replant(&self, _: u32) {
                self.0.register(&self.1);
            }
        }
        let input = Arc::new(FarmInput::default());
        let server = Arc::new(Orders::default());
        let client: Arc<dyn FarmOrders> = Arc::new(Migrating(input.clone(), server.clone()));
        input.register(&client);
        input.replant(1);
        input.replant(2);
        assert_eq!(*server.0.lock().unwrap(), [2]);
    }
}
