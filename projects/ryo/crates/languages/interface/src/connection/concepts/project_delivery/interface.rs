//! Validated project row publication.

use crate::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_relations::RowWriter;

/// Publish the validated batch on its owning worker.
pub trait ProjectDelivery: Send + Sync {
    /// Report the entry count for a nonempty batch after it reaches the destination.
    fn deliver(&self, rows: ProjectFileRows, out: &mut (impl RowWriter + ?Sized));
}
