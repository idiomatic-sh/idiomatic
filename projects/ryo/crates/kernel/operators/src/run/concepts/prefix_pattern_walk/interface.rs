//! Resolve pattern dispatch against the current vocabulary.
use crate::prepare::concepts::prefix::types::{PatternKindDispatch, SyntaxPrefixProgram};
use crate::run::concepts::prefix::types::PrefixKindDispatch;
use ryo_table::table::types::CellWord;

/// Resolve reusable pattern indexes for active and deferred scans.
pub(crate) trait PatternDispatch {
    /// Borrow the pre-resolved [`PatternKindDispatch`] matching `kind_words`, rebuilding worker cache if needed.
    fn resolve_pattern_dispatch<'a>(
        &self,
        program: &'a SyntaxPrefixProgram,
        kind_words: &[CellWord],
        cache: &'a mut PrefixKindDispatch,
    ) -> &'a PatternKindDispatch;
}
