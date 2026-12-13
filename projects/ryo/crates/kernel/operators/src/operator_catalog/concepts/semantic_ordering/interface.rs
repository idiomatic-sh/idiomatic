//! Decode and validate keys with a borrowed spelling source.
use crate::operator_catalog::collections::operators::ordered_match::types::Part;
use crate::operator_catalog::concepts::ordered_match_keys::schema::Key;
use crate::operator_catalog::errors::OperatorFault;
use ryo_table::{CellKind, CellWord, ColumnRead};

/// Decode individual cells and validate whole keys against the same spelling source.
pub(crate) trait SemanticOrdering: ryo_symbols::Lookup {
    /// Borrow the semantic value of an already validated cell.
    fn part(&self, kind: CellKind, word: CellWord) -> Part<'_>;
    /// Validate every symbol even when no other key requires comparison.
    fn checked_semantic_key<'a, Cursor>(
        &'a self,
        key: Key<'a, Cursor>,
        kinds: &'a [CellKind],
    ) -> Result<impl Ord + 'a, OperatorFault>
    where
        Cursor: ColumnRead;
}
