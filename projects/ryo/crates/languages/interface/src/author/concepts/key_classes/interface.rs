//! Classification over caller-selected retained buffers.
use crate::author::concepts::keys::types::KeyBatch;
use ryo_table::table::types::Count;

/// Assign equivalent positions in reverse order.
pub trait KeyClassesServicePort {
    /// Publish all classes or clear the partial result.
    fn classify(&mut self, count: Count) -> KeyBatch;
}
