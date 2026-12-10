//! The `indent_region` concept's interface.

use crate::domain::model_view::types::PythonFile;

use ryo_language::{Dictionary, FileRows, TableFill};

/// The `indent_region` concept interface.
pub(crate) trait IndentRegion {
    /// Fills `indent-region` rows for `file` directly into `sink`, interning indentation prefixes in `words`.
    fn fill(
        &self,
        file: &mut PythonFile<'_>,
        words: &mut Dictionary,
        sink: &mut (impl TableFill + ?Sized),
    ) -> FileRows;
}
