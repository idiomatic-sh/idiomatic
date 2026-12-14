//! Stream the rows of a Go relation.
use crate::domain::file_view::types::{WalkWords, WalkedTree};

/// Stream the rows of the requested relation in syntax order.
pub(crate) trait SignaturesServicePort {
    /// Stream function rows from one Go file.
    fn function_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::FunctionRow> + 'a;
    /// Stream parameter rows from one Go file.
    fn parameter_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_, impl ryo_language::Instruments>,
        words: &'a WalkWords<'_, impl ryo_language::Instruments>,
    ) -> impl Iterator<Item = ryo_language::ParameterRow> + 'a;
}
