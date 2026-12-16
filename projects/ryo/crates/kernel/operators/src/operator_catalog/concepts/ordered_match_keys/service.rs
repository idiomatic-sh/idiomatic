//! Semantic cell ordering and validation helpers for ordered-match and as-of keys.
use super::interface::OrderedMatchKeysServicePort;
use super::schema::{KeyCell, KeyFields, SemanticKey};
use crate::operator_catalog::collections::operators::ordered_match::types::{
    OrderedKey, OrderedMatchRows, Part, SignedWord, Spelling,
};
use crate::operator_catalog::concepts::columns::schema::LowOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Instruments;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord};
use std::cmp::Ordering;

/// Borrow the semantic value of an already validated cell.
fn part(dictionary: &Dictionary, kind: CellKind, word: CellWord) -> Part<'_> {
    match kind {
        CellKind::Symbol => Part::Text(Spelling(
            TextBytes::from(&dictionary[LowOrdinal::from(word).0.into()]).into(),
        )),
        CellKind::Number => Part::Number(SignedWord(u64::from(word).cast_signed())),
        CellKind::File | CellKind::Node | CellKind::Span | CellKind::Flag => Part::Word(word),
    }
}

impl<'a> TryFrom<KeyCell<'a>> for Part<'a> {
    type Error = OperatorFault;
    fn try_from(KeyCell(dictionary, kind, word): KeyCell<'a>) -> Result<Self, Self::Error> {
        if kind == CellKind::Symbol && u64::from(word) >= u64::from(TextCount::from(dictionary)) {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(part(dictionary, kind, word))
    }
}

/// Every input symbol must be valid, even when no other key requires comparison.
impl<'a, C: ColumnRead> TryFrom<KeyFields<'a, C>> for SemanticKey<'a, C> {
    type Error = OperatorFault;
    fn try_from(
        KeyFields {
            key,
            symbols,
            kinds,
        }: KeyFields<'a, C>,
    ) -> Result<Self, Self::Error> {
        if kinds.len() != key.columns.len() {
            return Err(OperatorFault::ShapeMismatch);
        }
        for (&column, &kind) in key.columns.iter().zip(kinds) {
            if kind == CellKind::Symbol
                && u64::from(column.at(key.row)) >= u64::from(TextCount::from(symbols))
            {
                return Err(OperatorFault::ShapeMismatch);
            }
        }
        Ok(Self {
            key,
            symbols,
            kinds,
        })
    }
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

/// Worker-selected merger with one measurement per complete merge.
#[derive(Clone)]
pub(super) struct OrderedMatchKeysService<I> {
    /// Recorder selected at composition.
    kit: I,
}
impl<I: Instruments> OrderedMatchKeysService<I> {
    /// Retain this recorder across input pairs.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}
impl<I: Instruments> OrderedMatchKeysServicePort for OrderedMatchKeysService<I> {
    fn merge_keys<'a, K>(
        &'a self,
        left: &'a [OrderedKey<K>],
        right: &'a [OrderedKey<K>],
    ) -> Result<impl Iterator<Item = OrderedMatchRows> + 'a, OperatorFault>
    where
        K: Ord + 'a,
    {
        let point = concat!(module_path!(), stringify!(::merge_keys)).into();
        let span = self.kit.span(point);
        for side in [right, left] {
            if side.windows(2).any(|pair| {
                matches!(pair, [first, second] if first.key == second.key
                    && first.point.order == second.point.order)
            }) {
                self.kit
                    .outcome(point, instrumentation::outcome_literal(b"Failed"));
                return Err(OperatorFault::DuplicateOrder);
            }
        }
        let mut remaining = right.iter().peekable();
        let mut matches = left.iter().filter_map(move |entry| {
            while remaining
                .next_if(|candidate| {
                    candidate.key < entry.key
                        || (candidate.key == entry.key
                            && candidate.point.order <= entry.point.order)
                })
                .is_some()
            {}
            remaining
                .next_if(|candidate| candidate.key == entry.key)
                .map(|matched| OrderedMatchRows {
                    left: entry.point.row,
                    right: matched.point.row,
                })
        });
        // As with the original emitting loop, include the last projection in the span.
        // A caller that stops early closes the span without claiming a complete merge.
        let mut active = Some(span);
        Ok(std::iter::from_fn(move || {
            let pair = matches.next();
            if pair.is_none()
                && let Some(_span) = active.take()
            {
                self.kit
                    .outcome(point, instrumentation::outcome_literal(b"Succeeded"));
            }
            pair
        }))
    }
}
