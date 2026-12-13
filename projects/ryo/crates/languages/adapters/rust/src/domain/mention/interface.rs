//! Contract for filling Rust's language-owned `mention` named relation.

use crate::domain::file_view::types::RustFile;
use ryo_language::{Dictionary, FileRows, TableFill};

/// Fills the `mention` named relation for one walked Rust file.
pub(crate) trait Mention {
    /// Writes all `mention` rows into `sink` in `MENTION.columns` order.
    fn fill(
        &self,
        file: &mut RustFile<'_, impl crate::domain::rust_shapes::interface::RustShapes>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        sink: &mut (impl TableFill + ?Sized),
    ) -> FileRows;
}
