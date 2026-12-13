//! Contract for reading lazily parsed regular-expression pattern elements.

use super::types::{CarrierPresence, PatternRole};
use crate::domain::file_view::types::TokenSpellings;
use crate::domain::file_view::types::{PatternElementFact, TypeScriptFile};
use crate::domain::syntax_reading::types::WordSink;
use ryo_language::Symbol;
use ryo_language::{ByteSlice, FileTree, Instruments};

/// Operations over lazily parsed regular-expression pattern elements.
pub(crate) trait Patterns {
    /// Chooses which lazy passes a file needs.
    type Carriers<T: ryo_language::Trees>: DetectCarriers<Source = T>;

    /// Project all `pattern_parse` rows of one file.
    fn pattern_parse_rows(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut ryo_language::Dictionary<impl Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::PatternParseRow>,
    );

    /// Project all `pattern_syntax` rows of one file.
    fn pattern_syntax_rows(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut ryo_language::Dictionary<impl Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::PatternSyntaxRow>,
    );

    /// Project all `pattern_child` rows of one file.
    fn pattern_child_rows(
        &self,
        file: &TypeScriptFile<'_, impl Instruments>,
        words: &mut ryo_language::Dictionary<impl Instruments>,
        rows: &mut impl ryo_language::Rows<ryo_language::PatternChildRow>,
    );

    /// Source spelling of `element` interned into `symbols`.
    fn text(
        &self,
        tree: &TypeScriptFile<'_, impl Instruments>,
        symbols: &mut WordSink<'_, impl Instruments>,
        element: &PatternElementFact,
    ) -> Symbol;
    /// Role of `element` under its parent pattern node.
    fn role(&self, element: &PatternElementFact) -> PatternRole;
    /// Interned field name for `element`'s role under its parent pattern node.
    fn field(
        &self,
        symbols: &mut WordSink<'_, impl Instruments>,
        element: &PatternElementFact,
    ) -> Symbol;
}

/// Determines whether a file needs regex parsing or semantic resolution.
pub(crate) trait DetectCarriers {
    /// Reads valid source text for the constructor fallback.
    type Source: ryo_language::Trees;
    /// Bind the selected collaborators once for this worker.
    fn new(trees: Self::Source) -> Self;

    /// Check for `RegExp` calls, including constructor calls.
    fn has_regexp_constructor(
        &self,
        tree: &FileTree<impl Instruments>,
        script: ByteSlice<'_>,
        decoded: &TokenSpellings,
    ) -> CarrierPresence;
    /// Check for either literals or constructor calls.
    fn has_pattern_carriers(
        &self,
        tree: &FileTree<impl Instruments>,
        script: ByteSlice<'_>,
        decoded: &TokenSpellings,
    ) -> CarrierPresence;
}
