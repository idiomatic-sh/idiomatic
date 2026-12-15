//! Contract for classifying HTML DOM nodes into sections, anchors, references, and prose runs.

use crate::domain::file_view::types::HtmlFile;
use ryo_language::{DefinesRow, Dictionary, ProseRow, ReferenceRow, ScopeRow};

/// Operations over a finished HTML `FileColumns` used by relation fills.
pub(crate) trait WalkedValuesServicePort<I>
where
    I: ryo_language::Instruments,
{
    /// Stream defines rows from the completed HTML tree.
    fn defines_rows<'a>(
        &'a self,
        file: &'a mut HtmlFile<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = DefinesRow> + 'a;
    /// Stream prose rows from the completed HTML tree.
    fn prose_rows<'a>(
        &'a self,
        file: &'a mut HtmlFile<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = ProseRow> + 'a;
    /// Stream scope rows from the completed HTML tree.
    fn scope_rows<'a>(&'a self, file: &'a HtmlFile<'_>) -> impl Iterator<Item = ScopeRow> + 'a;
    /// Stream reference rows from the completed HTML tree.
    fn reference_rows<'a>(
        &'a self,
        file: &'a HtmlFile<'_>,
        words: &'a mut Dictionary,
    ) -> impl Iterator<Item = ReferenceRow> + 'a;
}
