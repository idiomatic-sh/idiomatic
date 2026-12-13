//! The `indent_region` concept's interface.

use crate::domain::layout_facts::types::IndentationRegion;
use crate::domain::node_projection::types::SyntaxFile;

use ryo_language::{Dictionary, FileRows, TableFill};

/// The `indent_region` concept interface.
pub(crate) trait IndentRegion {
    /// Fills `indent-region` rows for `file` directly into `sink`, interning indentation prefixes in `words`.
    fn fill(
        &self,
        file: &SyntaxFile<'_, impl ryo_language::Instruments>,
        regions: &mut Vec<IndentationRegion>,
        open: &mut Vec<IndentationRegion>,
        words: &mut Dictionary<impl ryo_language::Instruments>,
        sink: &mut (impl TableFill + ?Sized),
    ) -> FileRows;
}
