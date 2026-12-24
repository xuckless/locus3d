//! Hands the newest value from one thread to another, and neither ever waits: the part of the crate `triple_buffer` that
//! Firewheel calls, written anew from what Firewheel does with it.
//!
//! There are three slots. One is the writer's, one the reader's, and the third lies between them. To publish, the writer
//! exchanges its slot for the one between; to read, so does the reader, if that one is new. So a slot has one owner at any
//! time, and the exchange hands over what was written in it.

#[cfg(not(loom))]
use std::{
    cell::UnsafeCell,
    sync::{Arc, atomic::AtomicU8, atomic::Ordering},
};

#[cfg(loom)]
use loom::{
    cell::UnsafeCell,
    sync::{Arc, atomic::AtomicU8, atomic::Ordering},
};

/// In `between`, beside the index of the slot: the reader has not had it yet.
const NEW: u8 = 0b100;
const INDEX: u8 = 0b011;

struct Shared<T> {
    slots: [UnsafeCell<T>; 3],
    between: AtomicU8,
}

// SAFETY: a slot is only touched by the half that owns its index, and the exchange of `between` orders what one half did
// with a slot before what the other does. So a value is with one thread at a time, for which `Send` is enough.
unsafe impl<T: Send> Sync for Shared<T> {}

impl<T> Shared<T> {
    /// Puts a slot between the halves and takes the one that was there.
    fn exchange(&self, slot: &mut u8, new: u8) {
        // Release what this half did with its slot, and acquire what the other did with that one.
        *slot = self.between.swap(*slot | new, Ordering::AcqRel) & INDEX;
    }

    fn has_new(&self) -> bool {
        // It decides nothing about memory: only the exchange does.
        self.between.load(Ordering::Relaxed) & NEW != 0
    }

    fn slot(&self, index: u8) -> *mut T {
        let slot = &self.slots[usize::from(index)];
        #[cfg(not(loom))]
        return slot.get();
        // Loom takes note of who is here, and when.
        #[cfg(loom)]
        return slot.with_mut(|slot| slot);
    }
}

pub struct TripleBuffer<T> {
    input: Input<T>,
    output: Output<T>,
}

impl<T: Clone> TripleBuffer<T> {
    /// All three slots begin as this value.
    pub fn new(first: &T) -> Self {
        let shared = Arc::new(Shared {
            slots: std::array::from_fn(|_| UnsafeCell::new(first.clone())),
            between: AtomicU8::new(1),
        });
        Self {
            input: Input {
                shared: shared.clone(),
                slot: 0,
            },
            output: Output { shared, slot: 2 },
        }
    }
}

impl<T> TripleBuffer<T> {
    pub fn split(self) -> (Input<T>, Output<T>) {
        (self.input, self.output)
    }
}

pub fn triple_buffer<T: Clone>(first: &T) -> (Input<T>, Output<T>) {
    TripleBuffer::new(first).split()
}

/// The writer's half.
pub struct Input<T> {
    shared: Arc<Shared<T>>,
    slot: u8,
}

impl<T> Input<T> {
    /// What is published next. It begins as any older value, not as the last.
    pub fn input_buffer_mut(&mut self) -> &mut T {
        // SAFETY: the slot is this half's, and this borrow keeps the half from giving it away.
        unsafe { &mut *self.shared.slot(self.slot) }
    }

    pub fn publish(&mut self) {
        self.shared.exchange(&mut self.slot, NEW);
    }

    pub fn write(&mut self, value: T) {
        *self.input_buffer_mut() = value;
        self.publish();
    }

    /// Whether the reader has had what was published last, or nothing was yet.
    pub fn consumed(&self) -> bool {
        !self.shared.has_new()
    }
}

/// The reader's half.
pub struct Output<T> {
    shared: Arc<Shared<T>>,
    slot: u8,
}

impl<T> Output<T> {
    /// The value that was published last, or the first one.
    pub fn read(&mut self) -> &T {
        if self.shared.has_new() {
            self.shared.exchange(&mut self.slot, 0);
        }
        // SAFETY: the slot is this half's, and this borrow keeps the half from giving it away.
        unsafe { &*self.shared.slot(self.slot) }
    }
}

#[cfg(all(test, not(loom)))]
mod tests {
    use super::*;

    #[test]
    fn the_last_that_was_published_is_read() {
        let (mut input, mut output) = triple_buffer(&0);
        assert_eq!((*output.read(), input.consumed()), (0, true));
        // How many are published between two reads.
        let mut value = 0;
        for published in [1, 0, 2, 3, 0, 0, 5, 1] {
            for _ in 0..published {
                value += 1;
                input.write(value);
            }
            assert_eq!(input.consumed(), published == 0);
            *input.input_buffer_mut() = -1;
            assert_eq!(*output.read(), value, "not the one that is being written");
            assert!(input.consumed());
        }
    }

    #[test]
    fn each_value_is_dropped_once() {
        let value = std::sync::Arc::new(());
        let (mut input, mut output) = triple_buffer(&value);
        for _ in 0..5 {
            input.write(value.clone());
            output.read();
        }
        drop(input);
        assert!(std::sync::Arc::ptr_eq(output.read(), &value));
        drop(output);
        assert_eq!(std::sync::Arc::strong_count(&value), 1);
    }

    #[test]
    fn what_another_thread_wrote_is_whole_and_never_older() {
        const LAST: u64 = 200_000;
        let (mut input, mut output) = triple_buffer(&[0; 64]);
        let writer = std::thread::spawn(move || {
            for value in 1..=LAST {
                input.input_buffer_mut().fill(value);
                input.publish();
            }
        });
        let mut before = 0;
        while before < LAST {
            let read = output.read();
            assert!(read.iter().all(|part| *part == read[0]), "{read:?}");
            assert!(read[0] >= before);
            before = read[0];
        }
        writer.join().unwrap();
    }
}

#[cfg(all(test, loom))]
mod orders {
    use super::*;

    /// Loom itself fails when both halves are in one slot, or one sees it without what the other did there.
    #[test]
    fn whichever_comes_first_a_value_is_whole_and_never_older() {
        loom::model(|| {
            let (mut input, mut output) = triple_buffer(&[0; 2]);
            let writer = loom::thread::spawn(move || {
                for value in 1..=3 {
                    input.input_buffer_mut().fill(value);
                    input.publish();
                    input.consumed();
                }
            });
            let mut before = 0;
            for _ in 0..3 {
                let read = *output.read();
                assert_eq!(read[0], read[1]);
                assert!(read[0] >= before);
                before = read[0];
            }
            writer.join().unwrap();
            assert_eq!(*output.read(), [3; 2]);
        });
    }
}
