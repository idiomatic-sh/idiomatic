//! Contract for classifying HTML DOM nodes into sections, anchors, references, and prose runs.

use crate::domain::file_view::types::HtmlFile;

/// Operations over a finished HTML `FileTree` used by relation fills.
pub(crate) trait WalkedValuesServicePort {
    /// Write defines rows from the completed HTML tree.
    fn defines_rows<K>(
        &self,
        file: &mut HtmlFile<'_, K>,
        words: &mut ryo_language::Dictionary<K>,
        rows: &mut impl ryo_language::Rows<ryo_language::DefinesRow>,
    ) where
        K: ryo_language::Instruments;
    /// Write prose rows from the completed HTML tree.
    fn prose_rows<K>(
        &self,
        file: &mut HtmlFile<'_, K>,
        words: &mut ryo_language::Dictionary<K>,
        rows: &mut impl ryo_language::Rows<ryo_language::ProseRow>,
    ) where
        K: ryo_language::Instruments;
    /// Write scope rows from the completed HTML tree.
    fn scope_rows<K>(
        &self,
        file: &HtmlFile<'_, K>,
        rows: &mut impl ryo_language::Rows<ryo_language::ScopeRow>,
    ) where
        K: ryo_language::Instruments;
    /// Write reference rows from the completed HTML tree.
    fn reference_rows<K>(
        &self,
        file: &HtmlFile<'_, K>,
        words: &mut ryo_language::Dictionary<K>,
        rows: &mut impl ryo_language::Rows<ryo_language::ReferenceRow>,
    ) where
        K: ryo_language::Instruments;
}
