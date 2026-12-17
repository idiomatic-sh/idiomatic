//! Classification over caller-selected retained buffers.
use crate::author::concepts::keys::types::{
    KeyBatch, KeyStep, RetainedKeyIndex, StructuralKeySlot,
};
use ryo_table::table::types::{Count, Position};
use std::hash::Hash;

/// Assign equivalent positions in reverse order.
pub trait KeyClassesServicePort {
    /// Publish all classes or clear the partial result.
    fn classify(&mut self, count: Count) -> KeyBatch;
}

/// Open a file-scoped session using the worker's retained policies.
pub trait KeySessionsServicePort {
    /// Borrow both output stores and the provider's key builder for one pass.
    fn bind<'a, Word, Builder>(
        &'a self,
        index: &'a mut RetainedKeyIndex<Position, Word>,
        classes: &'a mut Vec<StructuralKeySlot>,
        build: Builder,
    ) -> impl KeyClassesServicePort + 'a
    where
        Word: Clone + Eq + Hash + 'a,
        Builder: FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep
            + 'a;
}
