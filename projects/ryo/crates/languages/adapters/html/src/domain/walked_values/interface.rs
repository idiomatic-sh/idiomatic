//! Contract for classifying HTML DOM nodes into sections, anchors, references, and prose runs.

use crate::domain::file_view::types::HtmlFile;

/// Operations over a finished HTML `FileTree` used by relation fills.
pub(crate) trait WalkedValuesServicePort<I>
where
    I: ryo_language::Instruments,
{
    /// Write defines rows from the completed HTML tree.
    fn defines_rows(
        &self,
        file: &mut HtmlFile<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ryo_language::DefinesRow>,
    );
    /// Write prose rows from the completed HTML tree.
    fn prose_rows(
        &self,
        file: &mut HtmlFile<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ryo_language::ProseRow>,
    );
    /// Write scope rows from the completed HTML tree.
    fn scope_rows(
        &self,
        file: &HtmlFile<'_, I>,
        rows: &mut impl ryo_language::Rows<ryo_language::ScopeRow>,
    );
    /// Write reference rows from the completed HTML tree.
    fn reference_rows(
        &self,
        file: &HtmlFile<'_, I>,
        words: &mut ryo_language::Dictionary<I>,
        rows: &mut impl ryo_language::Rows<ryo_language::ReferenceRow>,
    );
}
