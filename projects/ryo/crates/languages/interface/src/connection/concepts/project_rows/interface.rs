//! Delivery of complete, ordered project row batches.
use super::types::ProjectFileRows;
use ryo_relations::RowWriter;

/// Drain typed project events exactly once, preserving the order of rows and reports.
pub trait ProjectRows {
    /// Transfer all events to the destination and leave the buffer empty.
    fn drain_into(&mut self, out: &mut (impl RowWriter + ?Sized));
}

/// Publish the validated batch on its owning worker.
pub trait ProjectDelivery: Send + Sync {
    /// Report the entry count for a nonempty batch after it reaches the destination.
    fn deliver(&self, rows: ProjectFileRows, out: &mut (impl RowWriter + ?Sized));
}
