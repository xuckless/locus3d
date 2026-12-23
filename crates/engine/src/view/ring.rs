//! The buffers frames go out in. Each has one state, and every change of it is a row of `next`.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotState {
    /// Nobody reads or writes it.
    Free,
    /// The GPU is writing a frame into it.
    Finishing,
    /// The editor may read it, until it says otherwise.
    Lent,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotEvent {
    Submitted,
    Finished,
    Released,
}

/// Every transition is a row here. `None` is a broken promise by the sender: the state stays.
fn next(state: SlotState, event: SlotEvent) -> Option<SlotState> {
    use {SlotEvent::*, SlotState::*};
    match (state, event) {
        (Free, Submitted) => Some(Finishing),
        (Finishing, Finished) => Some(Lent),
        (Lent, Released) => Some(Free),
        _ => None,
    }
}

/// The slots of one ring; `id` tells its buffers from those of the ring before a resize.
pub struct Ring<B> {
    pub id: u32,
    slots: Vec<(SlotState, B)>,
}

impl<B> Ring<B> {
    pub fn new(id: u32, buffers: impl IntoIterator<Item = B>) -> Self {
        let slots = buffers.into_iter().map(|buffer| (SlotState::Free, buffer));
        Self {
            id,
            slots: slots.collect(),
        }
    }

    pub fn free(&self) -> Option<(usize, &B)> {
        let free = |(_, (state, _)): &(usize, &(SlotState, B))| *state == SlotState::Free;
        let (slot, (_, buffer)) = self.slots.iter().enumerate().find(free)?;
        Some((slot, buffer))
    }

    /// Whether `event` was one the slot could have. An older ring's events are fine and change nothing.
    pub fn apply(&mut self, ring: u32, slot: usize, event: SlotEvent) -> bool {
        if ring != self.id {
            return ring < self.id;
        }
        let Some((state, _)) = self.slots.get_mut(slot) else {
            return false;
        };
        match next(*state, event) {
            Some(new) => {
                *state = new;
                true
            }
            None => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{SlotEvent::*, SlotState::*, *};

    #[test]
    fn every_state_and_event() {
        let rows = [
            (Free, Submitted, Some(Finishing)),
            (Free, Finished, None),
            (Free, Released, None),
            (Finishing, Submitted, None),
            (Finishing, Finished, Some(Lent)),
            (Finishing, Released, None),
            (Lent, Submitted, None),
            (Lent, Finished, None),
            (Lent, Released, Some(Free)),
        ];
        for (state, event, expected) in rows {
            assert_eq!(next(state, event), expected, "{state:?} on {event:?}");
        }
    }

    #[test]
    fn a_lent_slot_is_not_given_out_and_an_old_ring_changes_nothing() {
        let mut ring = Ring::new(2, ["a", "b"]);
        assert!(ring.apply(2, 0, Submitted));
        assert_eq!(ring.free(), Some((1, &"b")));
        assert!(ring.apply(2, 1, Submitted));
        assert_eq!(ring.free(), None);
        assert!(ring.apply(1, 0, Released), "late, from before a resize");
        assert_eq!(ring.free(), None);
        assert!(ring.apply(2, 0, Finished));
        assert!(!ring.apply(2, 1, Released), "still being written");
        assert!(!ring.apply(2, 7, Released), "no such slot");
        assert!(ring.apply(2, 0, Released));
        assert_eq!(ring.free(), Some((0, &"a")));
    }
}
