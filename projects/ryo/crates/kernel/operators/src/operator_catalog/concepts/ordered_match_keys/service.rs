//! Semantic cell ordering and validation helpers for ordered-match and as-of keys.
use super::interface::OrderedMatchKeysServicePort;
use super::schema::{Key, SemanticKey};
use crate::operator_catalog::collections::operators::ordered_match::types::{
    OrderedKey, Part, SignedWord, Spelling,
};
use crate::operator_catalog::concepts::observation::interface::ObservationServicePort;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments as _;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord, RowNumber};
use std::cmp::Ordering;

/// Borrow the semantic value of an already validated cell.
pub(crate) fn part(dictionary: &Dictionary, kind: CellKind, word: CellWord) -> Part<'_> {
    match kind {
        CellKind::Symbol => Part::Text(Spelling(
            TextBytes::from(
                &dictionary[crate::operator_catalog::concepts::columns::service::low_ordinal(word)],
            )
            .into(),
        )),
        CellKind::Number => Part::Number(SignedWord(u64::from(word).cast_signed())),
        CellKind::File | CellKind::Node | CellKind::Span | CellKind::Flag => Part::Word(word),
    }
}

/// Every input symbol must be valid, even when no other key requires comparison.
pub(crate) fn checked_semantic_key<'a, Cursor>(
    key: Key<'a, Cursor>,
    symbols: &'a Dictionary,
    kinds: &'a [CellKind],
) -> Result<SemanticKey<'a, Cursor>, OperatorFault>
where
    Cursor: ColumnRead,
{
    for (&column, &kind) in key.columns.iter().zip(kinds) {
        if kind == CellKind::Symbol
            && u64::from(column.at(key.row)) >= u64::from(TextCount::from(symbols))
        {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    Ok(SemanticKey {
        key,
        symbols,
        kinds,
    })
}

impl<Cursor: ColumnRead> Ord for SemanticKey<'_, Cursor> {
    fn cmp(&self, other: &Self) -> Ordering {
        let left = self
            .key
            .columns
            .iter()
            .zip(self.kinds)
            .map(|(&column, &kind)| part(self.symbols, kind, column.at(self.key.row)));
        let right = other
            .key
            .columns
            .iter()
            .zip(other.kinds)
            .map(|(&column, &kind)| part(other.symbols, kind, column.at(other.key.row)));
        left.cmp(right)
    }
}

impl<Cursor: ColumnRead> PartialOrd for SemanticKey<'_, Cursor> {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl<Cursor: ColumnRead> PartialEq for SemanticKey<'_, Cursor> {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other).is_eq()
    }
}

impl<Cursor: ColumnRead> Eq for SemanticKey<'_, Cursor> {}

impl<Owner: ObservationServicePort> OrderedMatchKeysServicePort for Owner {
    fn merge_keys<K>(
        &self,
        left: &[OrderedKey<K>],
        right: &[OrderedKey<K>],
        mut emit: impl FnMut(RowNumber, RowNumber),
    ) -> Result<(), OperatorFault>
    where
        K: Ord,
    {
        self.operation_observer().measure_result(concat!(module_path!(),stringify!(::merge_keys)).into(),||{
    for side in [right, left] {
        if side
            .windows(2)
            .any(|pair| matches!(pair, [first,second] if first.key == second.key && first.point.0 == second.point.0))
        {
            return Err(OperatorFault::DuplicateOrder);
        }
    }
    let mut remaining = right.iter().peekable();
    for entry in left {
        while remaining
            .next_if(|candidate| {
                candidate.key < entry.key
                    || (candidate.key == entry.key && candidate.point.0 <= entry.point.0)
            })
            .is_some()
        {}
        if let Some(matched) = remaining.next_if(|candidate| candidate.key == entry.key) {
            emit(entry.point.1, matched.point.1);
        }
    }
    Ok(())
    })
    }
}
