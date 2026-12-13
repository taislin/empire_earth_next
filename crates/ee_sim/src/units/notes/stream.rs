//! Per-world capture of the outermost call on each thread. A callback can report
//! words to that call without borrowing the world for the duration of its body.
use std::collections::{hash_map::Entry, HashMap};
use std::sync::{Arc, Mutex, MutexGuard};
use std::thread::{self, ThreadId};

const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

#[derive(Debug)]
struct State<const N: usize> {
    // A suppressed outer call still prevents a nested call from recording.
    open: HashMap<ThreadId, Option<Vec<u32>>>,
    digest: u64,
    calls: u32,
    tick: u32,
    kinds: [u32; N],
}

/// The digest and in-flight calls for a single type of record.
#[derive(Clone, Debug)]
pub struct NoteStream<const N: usize>(Arc<Mutex<State<N>>>);

impl<const N: usize> Default for NoteStream<N> {
    fn default() -> Self {
        Self(Arc::new(Mutex::new(State { open: HashMap::new(), digest: FNV_OFFSET, calls: 0, tick: 0, kinds: [0; N] })))
    }
}

impl<const N: usize> NoteStream<N> {
    fn lock(&self) -> MutexGuard<'_, State<N>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn enter(&self, record: bool) -> Option<Active<N>> {
        let thread = thread::current().id();
        let mut state = self.lock();
        let Entry::Vacant(slot) = state.open.entry(thread) else { return None };
        slot.insert(record.then(Vec::new));
        Some(Active { stream: self.clone(), thread })
    }

    /// Append a body's event to the outer note, even from a nested utility call.
    pub(crate) fn event(&self, words: &[u32]) {
        self.append(thread::current().id(), words);
    }

    fn append(&self, thread: ThreadId, words: &[u32]) {
        if let Some(Some(buffer)) = self.lock().open.get_mut(&thread) {
            buffer.extend_from_slice(words);
        }
    }
}

/// Owning the stream lets an in-flight operation finish on its original world.
pub(crate) struct Active<const N: usize> {
    stream: NoteStream<N>,
    thread: ThreadId,
}

impl<const N: usize> Drop for Active<N> {
    fn drop(&mut self) {
        self.stream.lock().open.remove(&self.thread);
    }
}

/// Publish these after the stream lock is released. The coverage counters are
/// cumulative and are sampled before the first call of the new interval.
pub(crate) struct Output<const N: usize> {
    pub record: Option<(u32, u32, u64)>,
    pub counts: Option<[u32; N]>,
}

impl<const N: usize> Active<N> {
    pub(crate) fn push(&self, word: u32) {
        self.stream.append(self.thread, &[word]);
    }

    pub(crate) fn finish(self, tick: u32, tail: &[u32]) -> Output<N> {
        let mut state = self.stream.lock();
        let mut output = Output { record: None, counts: None };
        let Some(words) = state.open.get_mut(&self.thread).and_then(Option::take) else { return output };
        if tick != state.tick {
            if state.calls != 0 {
                output.record = Some((state.tick, state.calls, state.digest));
            }
            if tick / 20_000 != state.tick / 20_000 {
                output.counts = Some(state.kinds);
            }
            state.digest = FNV_OFFSET;
            state.calls = 0;
            state.tick = tick;
        }
        if let Some(&kind) = words.first().or_else(|| tail.first()) {
            state.kinds[kind as usize % N] += 1;
        }
        for word in words.iter().chain(tail) {
            for byte in word.to_le_bytes() {
                state.digest ^= u64::from(byte);
                state.digest = state.digest.wrapping_mul(FNV_PRIME);
            }
        }
        state.calls += 1;
        output
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_nested_event_is_recorded_only_by_its_world_and_thread() {
        let stream = NoteStream::<128>::default();
        let other = NoteStream::<128>::default();
        let active = stream.enter(true).unwrap();
        assert!(stream.enter(true).is_none());
        active.push(5);
        other.event(&[12]);
        thread::scope(|scope| {
            scope.spawn(|| {
                stream.event(&[19]);
                let second = stream.enter(true).unwrap();
                assert!(stream.enter(true).is_none());
                second.finish(1, &[7]);
            });
        });
        stream.event(&[8]);
        active.finish(1, &[9]);
        let out = stream.enter(true).unwrap().finish(20_000, &[1]);
        let mut hash = FNV_OFFSET;
        for word in [7u32, 5, 8, 9] {
            for byte in word.to_le_bytes() {
                hash = (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME);
            }
        }
        assert_eq!(out.record, Some((1, 2, hash)));
        let counts = out.counts.unwrap();
        assert_eq!((counts[5], counts[7], counts[1]), (1, 1, 0));
        assert_eq!(other.enter(true).unwrap().finish(2, &[3]).record, None);
    }

    #[test]
    fn suppressed_and_abandoned_scopes_release_the_thread() {
        let stream = NoteStream::<64>::default();
        let suppressed = stream.enter(false).unwrap();
        assert!(stream.enter(true).is_none());
        stream.event(&[7]);
        drop(suppressed);
        let abandoned = stream.enter(true).unwrap();
        abandoned.push(9);
        drop(abandoned);
        assert_eq!(stream.enter(true).unwrap().finish(1, &[2]).record, None);
    }
}
