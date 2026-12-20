//! Classification over caller-selected retained buffers.
use crate::author::concepts::keys::interface::KeysServicePort;
use crate::author::concepts::keys::types::{
    KeyBatch, KeyStep, RetainedKeyIndex, StructuralKeySlot, StructuralKeySlots,
};
use instrumentation::Instruments;
use ryo_table::table::types::{Count, Position};
use std::hash::Hash;

/// Assign equivalent positions in reverse order.
pub trait ClassifyServicePort {
    /// Publish all classes or clear the partial result.
    fn classify(&mut self, count: Count) -> KeyBatch;
}

/// Open a file-scoped session using the worker's retained policies.
pub trait KeyClassesServicePort {
    /// Retained recorder.
    type Recorder: Instruments;
    /// Retained key policy.
    type Keys: KeysServicePort;
    /// Lend the worker recorder to the session.
    fn instruments(&self) -> &Self::Recorder;
    /// Lend the key policy without changing the selected instance.
    fn keys(&self) -> &Self::Keys;
    /// Borrow both output stores and the provider's key builder for one pass.
    type Session<'a, Word, Builder>: ClassifyServicePort
        + From<(
            &'a Self,
            &'a mut RetainedKeyIndex<Position, Word>,
            &'a mut StructuralKeySlots,
            Builder,
        )>
    where
        Self: 'a,
        Word: Clone + Eq + Hash + 'a,
        Builder: FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep
            + 'a;
}
