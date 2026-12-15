//! Implementation of `KeySlotsServicePort`: how the pass knows a key of a document again. A key is found by the hash of its text and is the same key only
//! when its text is the same, compared in place in the file or in what the library decoded: a key of the same hash and another text
//! takes the next probe. The pass keeps no copy of a key, and allocates nothing once its tables have room.

use super::constants::{OCCUPIED_SLOTS, REMAINING_SLOTS};
use super::interface::{ClearSlots, KeySlotsServicePort};

use super::types::{Child, ChildKey, KeyDigestKind, KeyId, KeySlot, KeyText, NamedKey};
use ryo_language::{CountName, Instruments, MeasurementCount, PointName, Position};
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash as _, Hasher as _};

/// Hash and clear slots for this worker.
#[derive(Clone, Debug)]
pub(super) struct KeySlotsService<I> {
    /// Recorder shared across all documents.
    instruments: I,
}
impl<I: Instruments> KeySlotsService<I> {
    /// Retain the provider kit.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> KeySlotsServicePort for KeySlotsService<I> {
    fn hashed(&self, how: KeyDigestKind, text: KeyText<'_>) -> KeyId {
        match how {
            KeyDigestKind::Standard => {
                let mut hasher = DefaultHasher::new();
                text.hash(&mut hasher);
                KeyId(hasher.finish())
            }
        }
    }

    fn put(
        &self,
        children: &mut HashMap<ChildKey, NamedKey>,
        slot: KeySlot,
        part: Position,
        child: Child,
    ) {
        let at = children.get(&slot.key).map_or(part, |named| named.at);
        // What the key named before is replaced: the key now names `child`, at the part that first said it.
        let _: Option<NamedKey> = children.insert(slot.key, NamedKey { at, child });
    }
}

impl<I: Instruments> ClearSlots for KeySlotsService<I> {
    fn clear(&self, children: &mut HashMap<ChildKey, NamedKey>) {
        if children.is_empty() {
            return;
        }
        let occupied = slot_count(children, CountName::from(OCCUPIED_SLOTS));
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(SlotReset.clear)
        )));
        children.clear();
        self.instruments.leave(
            mark,
            &[
                occupied,
                slot_count(children, CountName::from(REMAINING_SLOTS)),
            ],
        );
    }
}

/// Snapshot the index occupancy independently of its retained capacity.
fn slot_count(children: &HashMap<ChildKey, NamedKey>, name: CountName) -> MeasurementCount {
    MeasurementCount {
        name,
        value: u64::try_from(children.len()).unwrap_or(u64::MAX).into(),
    }
}
