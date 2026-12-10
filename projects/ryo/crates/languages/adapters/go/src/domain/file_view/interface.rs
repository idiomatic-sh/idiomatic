//! Contract for the `file_view` domain concept.

use super::types::{GoFillScratch, WalkWords};
use ryo_language::Dictionary;

/// Operations over a walked Go file view and its reusable fill buffers.
pub(crate) trait FileView {
    /// Wraps a file dictionary and reusable scratch buffer into a shared `WalkWords` view.
    fn words<'w>(
        &self,
        dictionary: &'w mut Dictionary,
        scratch: &'w mut GoFillScratch,
    ) -> WalkWords<'w>;
}
