//! Stream the rows of a Go relation.

use crate::domain::file_view::types::{WalkWords, WalkedTree};
use ryo_language::FunctionRow;
use ryo_language::ParameterRow;
/// Stream the rows of the requested relation in syntax order.
pub(crate) trait SignaturesServicePort {
    /// Stream function rows from one Go file.
    fn function_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = FunctionRow> + 'a;
    /// Stream parameter rows from one Go file.
    fn parameter_rows<'a>(
        &'a self,
        tree: &'a WalkedTree<'_>,
        words: &'a WalkWords<'_>,
    ) -> impl Iterator<Item = ParameterRow> + 'a;
}
