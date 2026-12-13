//! Delivery of complete, ordered project row batches.
use ryo_relations::RowWriter;

/// Drain typed project events exactly once, preserving the order of rows and reports.
pub trait ProjectRows {
    /// Transfer all events to the destination and leave the buffer empty.
    fn drain_into(&mut self, out: &mut (impl RowWriter + ?Sized));
}
