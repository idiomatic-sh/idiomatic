//! Decode and validate keys with a borrowed spelling source.
use crate::operator_catalog::collections::operators::ordered_match::types::Part;
use crate::operator_catalog::concepts::ordered_match_keys::schema::Key;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, CellWord, ColumnRead};

/// Select a comparison order once for the two sides of a join.
pub(crate) trait SemanticOrdering {
    /// Bind the active file's spelling table and projected column kinds.
    fn bind_ordering<'a>(
        &self,
        symbols: &'a impl ryo_symbols::Lookup,
        kinds: &'a [CellKind],
    ) -> impl KeyOrdering + 'a;
}

/// Decode and validate keys for one bound projection.
pub(crate) trait KeyOrdering {
    /// Borrow the semantic value of an already validated cell.
    fn part(&self, kind: CellKind, word: CellWord) -> Part<'_>;
    /// Validate every symbol even when no other key requires comparison.
    fn checked_semantic_key<'a, Cursor>(
        &'a self,
        key: Key<'a, Cursor>,
    ) -> Result<impl Ord + 'a, OperatorFault>
    where
        Cursor: ColumnRead;
}
