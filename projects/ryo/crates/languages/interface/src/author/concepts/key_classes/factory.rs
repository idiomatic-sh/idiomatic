//! Bind storage and the provider's key builder.
use super::interface::KeyClassesServicePort;
use crate::author::concepts::keys::interface::KeysServicePort;
use crate::author::concepts::keys::types::{KeyStep, RetainedKeyIndex, StructuralKeySlot};
use ryo_table::table::types::Position;
use std::hash::Hash;

use super::service::KeyClassesService;
use instrumentation::Instruments;
/// Retain both buffers and the selected provider for one classification session.
pub fn new<'a, I, K, Word, B>(
    instruments: I,
    keys: K,
    index: &'a mut RetainedKeyIndex<Position, Word>,
    classes: &'a mut Vec<StructuralKeySlot>,
    build: B,
) -> impl KeyClassesServicePort
where
    I: Instruments,
    K: KeysServicePort,
    Word: Clone + Eq + Hash,
    B: FnMut(Position, &mut RetainedKeyIndex<Position, Word>, &[StructuralKeySlot]) -> KeyStep,
{
    KeyClassesService::new(instruments, keys, index, classes, build)
}
