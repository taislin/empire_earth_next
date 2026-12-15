//! AI chat lines in the current game, ordered by arrival and kept in the game's codepage.

use std::collections::VecDeque;
use std::sync::Mutex;

const CAP: usize = 32;
type Line = (i32, Vec<u8>);

#[derive(Debug, Default)]
pub(super) struct Inbox(Mutex<VecDeque<Line>>);

impl Inbox {
    fn push(&self, player: i32, text: &[u8]) {
        if text.is_empty() {
            return;
        }
        let mut lines = self.0.lock().unwrap_or_else(|e| e.into_inner());
        if lines.len() == CAP {
            lines.pop_front();
        }
        lines.push_back((player, text.to_vec()));
    }

    fn poll(&self) -> Option<Line> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).pop_front()
    }

    pub(super) fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

pub fn push(session: &super::Session, player: i32, text: &[u8]) {
    session.inbox.push(player, text);
}

pub fn poll(session: &super::Session) -> Option<Line> {
    session.inbox.poll()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bounded_inbox_belongs_to_the_world_and_resets_between_games() {
        let mut a = crate::World::new();
        let b = crate::World::new();
        for i in 0..=CAP {
            a.ai_session.inbox.push(i as i32, &[i as u8, 0xff]);
        }
        a.ai_session.inbox.push(-1, b"");
        assert_eq!(b.ai_session.inbox.poll(), None);
        assert_eq!(a.ai_session.inbox.poll(), Some((1, vec![1, 0xff])));
        a.clear();
        assert_eq!(a.ai_session.inbox.poll(), None);
    }

    #[test]
    fn chat_does_not_reenter_the_world() {
        crate::world::game_hooks::with_world_mut(|world| {
            push(&world.ai_session, 7, b"hello");
            assert_eq!(poll(&world.ai_session), Some((7, b"hello".to_vec())));
        });
    }
}
