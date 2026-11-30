//! The queues between the threads of a session. They block and wake; they never
//! poll. Every item carries the serial of the seek it belongs to, so what was
//! on its way before a seek is known and thrown away.

use std::collections::VecDeque;
use std::sync::{Condvar, Mutex, MutexGuard};

use spectrifex_domain::media::QueueLimits;

/// Called after something new is in a queue, to wake who waits somewhere else.
pub type Bell = Box<dyn Fn() + Send + Sync>;

/// A thread that panicked leaves the queue usable: its data is still whole.
fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(|e| e.into_inner())
}

fn wait<'a, T>(condvar: &Condvar, guard: MutexGuard<'a, T>) -> MutexGuard<'a, T> {
    condvar.wait(guard).unwrap_or_else(|e| e.into_inner())
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Track {
    Video = 0,
    Audio = 1,
}

/// What the demuxer hands to a decoder.
#[derive(Debug, PartialEq)]
pub enum Message<P> {
    Packet {
        serial: u64,
        size: usize,
        packet: P,
    },
    /// Nothing else comes until a seek.
    End {
        serial: u64,
    },
}

impl<P> Message<P> {
    fn size(&self) -> usize {
        match self {
            Self::Packet { size, .. } => *size,
            Self::End { .. } => 0,
        }
    }
}

struct Packets<P> {
    queues: [VecDeque<Message<P>>; 2],
    /// Which tracks are being played.
    active: [bool; 2],
    bytes: usize,
    closed: bool,
    /// Grows with every interruption, so a wait that missed one still ends.
    interruptions: u64,
}

impl<P> Packets<P> {
    /// Whether the reader is far enough ahead: too many bytes in all, or no
    /// track in play that wants more. One full queue does not stop it while
    /// another is hungry: a badly interleaved file would stall.
    fn full(&self, limits: QueueLimits) -> bool {
        let lengths = [limits.video_packets, limits.audio_packets];
        let hungry = (0..2).any(|i| self.active[i] && self.queues[i].len() < lengths[i]);
        self.bytes >= limits.max_bytes || !hungry
    }
}

/// The compressed packets read ahead, one queue per track in play.
pub struct PacketQueues<P> {
    inner: Mutex<Packets<P>>,
    changed: Condvar,
    limits: QueueLimits,
    /// Rung when a packet arrives for the audio, which waits on more than this.
    audio_bell: Bell,
}

impl<P> PacketQueues<P> {
    pub fn new(limits: QueueLimits, video: bool, audio: bool, audio_bell: Bell) -> Self {
        Self {
            inner: Mutex::new(Packets {
                queues: [VecDeque::new(), VecDeque::new()],
                active: [video, audio],
                bytes: 0,
                closed: false,
                interruptions: 0,
            }),
            changed: Condvar::new(),
            limits,
            audio_bell,
        }
    }

    /// Adds without waiting: waiting is [`Self::wait_for_room`]'s job.
    pub fn push(&self, track: Track, message: Message<P>) {
        let mut inner = lock(&self.inner);
        if inner.closed || !inner.active[track as usize] {
            return;
        }
        inner.bytes += message.size();
        inner.queues[track as usize].push_back(message);
        drop(inner);
        self.changed.notify_all();
        if track == Track::Audio {
            (self.audio_bell)();
        }
    }

    /// Waits while the reader is far enough ahead. It also comes back, with
    /// `false`, when interrupted or closed.
    pub fn wait_for_room(&self, seen: u64) -> bool {
        let mut inner = lock(&self.inner);
        while inner.full(self.limits) && !inner.closed && inner.interruptions == seen {
            inner = wait(&self.changed, inner);
        }
        !inner.closed && inner.interruptions == seen
    }

    /// Waits until interrupted or closed: what a reader at the end does.
    pub fn wait_for_interruption(&self, seen: u64) {
        let mut inner = lock(&self.inner);
        while !inner.closed && inner.interruptions == seen {
            inner = wait(&self.changed, inner);
        }
    }

    /// The count of interruptions, to be read before deciding to wait.
    pub fn interruptions(&self) -> u64 {
        lock(&self.inner).interruptions
    }

    /// Drops what is queued and wakes the reader: a seek is waiting.
    pub fn interrupt(&self) {
        let mut inner = lock(&self.inner);
        inner.queues.iter_mut().for_each(VecDeque::clear);
        inner.bytes = 0;
        inner.interruptions += 1;
        drop(inner);
        self.changed.notify_all();
    }

    /// The next message of a track, waiting for one; `None` once closed.
    pub fn pop(&self, track: Track) -> Option<Message<P>> {
        let mut inner = lock(&self.inner);
        loop {
            if inner.closed {
                return None;
            }
            if let Some(message) = take(&mut inner, track) {
                drop(inner);
                self.changed.notify_all();
                return Some(message);
            }
            inner = wait(&self.changed, inner);
        }
    }

    /// The next message of a track if there is one.
    pub fn try_pop(&self, track: Track) -> Option<Message<P>> {
        let message = take(&mut lock(&self.inner), track)?;
        self.changed.notify_all();
        Some(message)
    }

    /// Ends every wait for ever.
    pub fn close(&self) {
        lock(&self.inner).closed = true;
        self.changed.notify_all();
    }
}

fn take<P>(inner: &mut Packets<P>, track: Track) -> Option<Message<P>> {
    let message = inner.queues[track as usize].pop_front()?;
    inner.bytes -= message.size();
    Some(message)
}

struct Items<T> {
    queue: VecDeque<T>,
    closed: bool,
    flushes: u64,
}

/// A short queue of things ready to use: the decoded frames.
pub struct BoundedQueue<T> {
    inner: Mutex<Items<T>>,
    space: Condvar,
    capacity: usize,
    bell: Bell,
}

impl<T> BoundedQueue<T> {
    pub fn new(capacity: usize, bell: Bell) -> Self {
        Self {
            inner: Mutex::new(Items {
                queue: VecDeque::new(),
                closed: false,
                flushes: 0,
            }),
            space: Condvar::new(),
            capacity,
            bell,
        }
    }

    /// Adds, waiting for room. `false`, with the item dropped, when the queue
    /// is closed or flushed while waiting.
    pub fn push(&self, item: T) -> bool {
        let mut inner = lock(&self.inner);
        let seen = inner.flushes;
        while inner.queue.len() >= self.capacity && !inner.closed && inner.flushes == seen {
            inner = wait(&self.space, inner);
        }
        if inner.closed || inner.flushes != seen {
            return false;
        }
        inner.queue.push_back(item);
        drop(inner);
        (self.bell)();
        true
    }

    pub fn pop(&self) -> Option<T> {
        let item = lock(&self.inner).queue.pop_front();
        if item.is_some() {
            self.space.notify_all();
        }
        item
    }

    /// Reads the first item without taking it.
    pub fn peek<R>(&self, read: impl FnOnce(&T) -> R) -> Option<R> {
        lock(&self.inner).queue.front().map(read)
    }

    /// Drops what is queued and lets a waiting producer give up.
    pub fn flush(&self) {
        let mut inner = lock(&self.inner);
        inner.queue.clear();
        inner.flushes += 1;
        drop(inner);
        self.space.notify_all();
        (self.bell)();
    }

    pub fn close(&self) {
        let mut inner = lock(&self.inner);
        inner.closed = true;
        inner.queue.clear();
        drop(inner);
        self.space.notify_all();
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::thread;

    use super::*;

    fn quiet() -> Bell {
        Box::new(|| {})
    }

    fn limits() -> QueueLimits {
        QueueLimits {
            video_packets: 2,
            audio_packets: 2,
            max_bytes: 100,
        }
    }

    fn packet(size: usize) -> Message<u32> {
        Message::Packet {
            serial: 0,
            size,
            packet: 7,
        }
    }

    #[test]
    fn the_reader_stops_only_when_no_track_wants_more_or_the_bytes_run_out() {
        let queues = PacketQueues::new(limits(), true, true, quiet());
        let full = |q: &PacketQueues<u32>| lock(&q.inner).full(q.limits);
        queues.push(Track::Video, packet(1));
        queues.push(Track::Video, packet(1));
        queues.push(Track::Video, packet(1));
        assert!(!full(&queues), "the audio is still hungry");
        queues.push(Track::Audio, packet(1));
        queues.push(Track::Audio, packet(1));
        assert!(full(&queues));
        queues.interrupt();
        assert!(!full(&queues));
        queues.push(Track::Audio, packet(100));
        assert!(full(&queues), "too many bytes");
    }

    #[test]
    fn a_track_that_is_not_played_takes_nothing() {
        let queues = PacketQueues::new(limits(), true, false, quiet());
        queues.push(Track::Audio, packet(1));
        assert_eq!(queues.try_pop(Track::Audio), None);
    }

    #[test]
    fn closing_wakes_a_thread_waiting_for_a_packet() {
        let queues = Arc::new(PacketQueues::<u32>::new(limits(), true, true, quiet()));
        let waiting = Arc::clone(&queues);
        let thread = thread::spawn(move || waiting.pop(Track::Video));
        queues.close();
        assert_eq!(thread.join().unwrap(), None);
    }

    #[test]
    fn a_flush_frees_a_producer_waiting_for_room() {
        let queue = Arc::new(BoundedQueue::new(1, quiet()));
        assert!(queue.push(1));
        let producer = Arc::clone(&queue);
        let thread = thread::spawn(move || producer.push(2));
        // Flushing until it comes back covers the case where it was not
        // waiting yet at the first flush.
        while !thread.is_finished() {
            queue.flush();
            thread::yield_now();
        }
        thread.join().unwrap();
        queue.flush();
        assert_eq!(queue.pop(), None);
    }

    #[test]
    fn items_come_out_in_order_and_can_be_looked_at_first() {
        let queue = BoundedQueue::new(2, quiet());
        queue.push('a');
        queue.push('b');
        assert_eq!(queue.peek(|c| *c), Some('a'));
        assert_eq!(
            (queue.pop(), queue.pop(), queue.pop()),
            (Some('a'), Some('b'), None)
        );
        queue.close();
        assert!(!queue.push('c'));
    }
}
