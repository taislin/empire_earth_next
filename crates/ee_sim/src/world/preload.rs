//! The live preloader's TS queue. The game starts and drains the worker.
//! Both gameplay and UI posts enter that same queue, serialized with quit.
use ee_base::ts::{EeTsThread, PlatHost, ScopedEvent, EE_TS_NOT_FOUND};
use std::sync::{Arc, Mutex};

pub const MESSAGE_QUIT: u32 = 0x401;
pub const MESSAGE_QUEUE_DONE: u32 = 0x40c;
pub const MESSAGE_LOAD_GAME: u32 = 0x402;
#[derive(Clone, Copy)]
pub enum MediaPost {
    LoadClass = 0x404,
    UnloadClass = 0x409,
    LoadTechnology = 0x40a,
    UnloadTechnology = 0x40b,
}

impl MediaPost {
    pub fn class(load: bool) -> Self {
        if load {
            Self::LoadClass
        } else {
            Self::UnloadClass
        }
    }
}

enum Post {
    LoadGame { skip_media: bool, clear_world: bool },
    Media { kind: MediaPost, player: i32, value: i32 },
    Barrier,
}

pub struct Worker {
    pub thread: Arc<EeTsThread>,
    pub created: ScopedEvent,
    pub done: ScopedEvent,
    pub queue_done: ScopedEvent,
}

struct Active {
    worker: Arc<Worker>,
    stopping: bool,
}

#[derive(Default)]
pub struct PreloadQueue(Mutex<Option<Active>>);

impl std::fmt::Debug for PreloadQueue {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PreloadQueue").finish_non_exhaustive()
    }
}

impl PreloadQueue {
    /// The worker's first current() must wait until its events are published.
    pub fn start<E>(&self, start: impl FnOnce() -> Result<Worker, E>) -> Result<Arc<Worker>, E> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let worker = Arc::new(start()?);
        *slot = Some(Active { worker: worker.clone(), stopping: false });
        Ok(worker)
    }
    pub fn current(&self) -> Option<Arc<Worker>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).as_ref().map(|s| s.worker.clone())
    }
    pub fn remove(&self, key: usize) -> Option<Arc<Worker>> {
        self.0
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .take_if(|s| Arc::as_ptr(&s.worker) as usize == key)
            .map(|s| s.worker)
    }
    pub fn shutdown(&self) -> Option<Arc<Worker>> {
        let mut slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let active = slot.as_mut()?;
        if !active.stopping {
            active.stopping = true;
            active.worker.thread.post(&PlatHost, MESSAGE_QUIT, std::ptr::null_mut(), std::ptr::null_mut(), true);
        }
        Some(active.worker.clone())
    }
    pub fn load_game(&self, skip_media: bool, clear_world: bool) -> i32 {
        self.admit(None, Post::LoadGame { skip_media, clear_world })
    }
    pub fn post_media(&self, kind: MediaPost, player: i32, value: i32) {
        self.admit(None, Post::Media { kind, player, value });
    }
    pub fn barrier(&self, worker: &Arc<Worker>) -> i32 {
        self.admit(Some(worker), Post::Barrier)
    }
    fn admit(&self, expected: Option<&Arc<Worker>>, post: Post) -> i32 {
        let (message, first, second) = match post {
            Post::LoadGame { skip_media, clear_world } => {
                (MESSAGE_LOAD_GAME, usize::from(skip_media), usize::from(clear_world))
            }
            Post::Media { kind, player, value } => (kind as u32, player as isize as usize, value as isize as usize),
            Post::Barrier => (MESSAGE_QUEUE_DONE, 0, 0),
        };
        let slot = self.0.lock().unwrap_or_else(|e| e.into_inner());
        let Some(active) = slot.as_ref() else { return EE_TS_NOT_FOUND };
        if active.stopping || expected.is_some_and(|worker| !Arc::ptr_eq(&active.worker, worker)) {
            return EE_TS_NOT_FOUND;
        }
        active.worker.thread.post(
            &PlatHost,
            message,
            std::ptr::without_provenance_mut(first),
            std::ptr::without_provenance_mut(second),
            true,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::ts::{Scheduler, EE_TS_OK};
    #[test]
    fn media_posts_barrier_and_quit_share_order_and_identity() {
        let queue = PreloadQueue::default();
        let scheduler = Scheduler::new();
        assert_eq!(scheduler.initialize(&PlatHost), EE_TS_OK);
        let thread = scheduler.current_arc(&PlatHost).unwrap();
        let start = || {
            Ok::<Worker, ()>(Worker {
                thread: thread.clone(),
                created: ScopedEvent::create(true).unwrap(),
                done: ScopedEvent::create(true).unwrap(),
                queue_done: ScopedEvent::create(true).unwrap(),
            })
        };
        let first = queue.start(start).unwrap();
        queue.post_media(MediaPost::UnloadClass, -1, -2);
        assert_eq!(queue.load_game(true, false), EE_TS_OK);
        assert_eq!(queue.barrier(&first), EE_TS_OK);
        queue.shutdown().unwrap();
        queue.shutdown().unwrap();
        assert_eq!(queue.load_game(false, true), EE_TS_NOT_FOUND);
        let second = queue.start(start).unwrap();
        assert!(queue.remove(Arc::as_ptr(&first) as usize).is_none());
        assert_eq!(queue.barrier(&first), EE_TS_NOT_FOUND);
        assert_eq!(queue.barrier(&second), EE_TS_OK);
        for (id, a, b) in [
            (0x409, usize::MAX, usize::MAX - 1),
            (0x402, 1, 0),
            (MESSAGE_QUEUE_DONE, 0, 0),
            (MESSAGE_QUIT, 0, 0),
            (MESSAGE_QUEUE_DONE, 0, 0),
        ] {
            let (result, posted) = thread.receive(&PlatHost, &scheduler);
            assert_eq!(result, EE_TS_OK);
            let posted = posted.unwrap();
            assert_eq!((posted.message, posted.parameter1 as usize, posted.parameter2 as usize), (id, a, b));
        }
        assert!(queue.remove(Arc::as_ptr(&second) as usize).is_some());
        assert!(queue.current().is_none());
        scheduler.shutdown(&PlatHost);
    }
}
