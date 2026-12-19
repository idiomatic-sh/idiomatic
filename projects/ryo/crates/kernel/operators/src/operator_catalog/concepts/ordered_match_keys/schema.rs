//! Data contracts for ordered-match and as-of join keys.
use crate::operator_catalog::collections::operators::ordered_match::types::{KeyHash, SignedWord};
use crate::operator_catalog::concepts::paired_columns::schema::LowOrdinal;
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::{self as timing, OutcomeName};
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::{TextBytes, TextCount};
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    table::types::{CellKind, CellWord, RowNumber},
};
use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

/// An equality key retains its source row and projection, including an empty projection.
pub(crate) struct Key<'a, Cursor> {
    /// Ordered key columns on this side of the relation.
    pub columns: &'a [Cursor],
    /// First row of the group.
    pub row: RowNumber,
}

impl<Cursor: ColumnRead> Hash for Key<'_, Cursor> {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        // CellWord slices write one length prefix and one contiguous byte sequence.
        // The pinned FxHasher compresses that sequence to u64 before mixing it.
        const FIRST: u64 = 0x243f_6a88_85a3_08d3;
        const SECOND: u64 = 0x1319_8a2e_0370_7344;
        const BULK: u64 = 0xa409_3822_299f_31d0;
        let product = |left: KeyHash, right: KeyHash| -> KeyHash {
            #[cfg(any(
                all(
                    target_pointer_width = "64",
                    not(any(target_arch = "sparc64", target_arch = "wasm64"))
                ),
                target_arch = "aarch64",
                target_arch = "x86_64",
                all(target_family = "wasm", target_feature = "wide-arithmetic")
            ))]
            {
                let (low, high) = left.0.carrying_mul(right.0, 0);
                KeyHash(low ^ high)
            }
            #[cfg(not(any(
                all(
                    target_pointer_width = "64",
                    not(any(target_arch = "sparc64", target_arch = "wasm64"))
                ),
                target_arch = "aarch64",
                target_arch = "x86_64",
                all(target_family = "wasm", target_feature = "wide-arithmetic")
            )))]
            {
                let mask = u64::from(u32::MAX);
                KeyHash(
                    ((left.0 & mask) * (right.0 >> u32::BITS))
                        ^ ((left.0 >> u32::BITS) * (right.0 & mask)).rotate_right(u32::BITS),
                )
            }
        };
        let read = |column: Cursor| u64::from_le(u64::from(column.at(self.row)));
        let (mut first, mut second) = (FIRST, SECOND);
        if let Some((&last, prefix)) = self.columns.split_last() {
            for pair in prefix.as_chunks::<2>().0 {
                let [left, right] = *pair;
                (first, second) = (
                    second,
                    product(KeyHash(first ^ read(left)), KeyHash(BULK ^ read(right))).0,
                );
            }
            first ^= read(prefix.last().copied().unwrap_or(last));
            second ^= read(last);
        }
        let hash = KeyHash(
            product(KeyHash(first), KeyHash(second)).0
                ^ u64::try_from(self.columns.len())
                    .unwrap_or(u64::MAX)
                    .wrapping_mul(8),
        );
        self.columns.len().hash(state);
        state.write_u64(hash.0);
    }
}

impl<Cursor: ColumnRead> PartialEq for Key<'_, Cursor> {
    fn eq(&self, other: &Self) -> bool {
        self.columns
            .iter()
            .map(|&column| column.at(self.row))
            .eq(other.columns.iter().map(|&column| column.at(other.row)))
    }
}
impl<Cursor: ColumnRead> Eq for Key<'_, Cursor> {}

/// A validated ordered key uses the worker dictionary to resolve symbol comparisons.
pub(crate) struct SemanticKey<'a, Cursor> {
    /// Original row and key ordinals.
    key: Key<'a, Cursor>,
    /// Dictionary used for both join sides.
    symbols: &'a Dictionary,
    /// Kinds bound from the logical source shapes before the scan.
    kinds: &'a [CellKind],
}

/// A single physical value and the dictionary used to interpret symbols.
pub(crate) struct KeyCell<'a>(pub &'a Dictionary, pub CellKind, pub CellWord);

/// Borrowed input to the checked semantic key conversion.
pub(crate) struct KeyFields<'a, C> {
    /// Source cursors and physical row.
    pub key: Key<'a, C>,
    /// Symbol spellings shared by the two inputs.
    pub symbols: &'a Dictionary,
    /// Physical kinds in key order.
    pub kinds: &'a [CellKind],
}

/// The original ordered comparison for one column; its value exists only during comparison.
#[derive(Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum OrderedKeyPart<'a> {
    /// Borrowed UTF-8 or arbitrary symbol bytes.
    Text(OrderedSpelling<'a>),
    /// A signed numeric cell.
    Number(SignedWord),
    /// All other table cell kinds compare by their stored word.
    Word(CellWord),
}

/// Bytes are compared lexicographically, including reserved and non-UTF8 spellings.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct OrderedSpelling<'a>(pub &'a [u8]);

/// Symbol ranges are checked before admitting a key to the ordered index.
struct ValidatedCell<'a>(&'a Dictionary, CellKind, CellWord);

impl<'a> From<ValidatedCell<'a>> for OrderedKeyPart<'a> {
    fn from(ValidatedCell(dictionary, kind, word): ValidatedCell<'a>) -> Self {
        match kind {
            CellKind::Symbol => OrderedKeyPart::Text(OrderedSpelling(
                TextBytes::from(&dictionary[LowOrdinal::from(word).0.into()]).into(),
            )),
            CellKind::Number => OrderedKeyPart::Number(SignedWord(u64::from(word).cast_signed())),
            CellKind::File | CellKind::Node | CellKind::Span | CellKind::Flag => {
                OrderedKeyPart::Word(word)
            }
        }
    }
}
impl<'a> TryFrom<KeyCell<'a>> for OrderedKeyPart<'a> {
    type Error = OperatorFault;
    fn try_from(KeyCell(dictionary, kind, word): KeyCell<'a>) -> Result<Self, Self::Error> {
        if kind == CellKind::Symbol && u64::from(word) >= u64::from(TextCount::from(dictionary)) {
            return Err(OperatorFault::ShapeMismatch);
        }
        Ok(ValidatedCell(dictionary, kind, word).into())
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
            .map(|(&column, &kind)| {
                OrderedKeyPart::from(ValidatedCell(self.symbols, kind, column.at(self.key.row)))
            });
        let right = other
            .key
            .columns
            .iter()
            .zip(other.kinds)
            .map(|(&column, &kind)| {
                OrderedKeyPart::from(ValidatedCell(other.symbols, kind, column.at(other.key.row)))
            });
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

/// Only exhaustion or a rejected merge has a terminal outcome.
pub(super) enum MergeOutcome {
    /// Duplicate ordering rejected before yielding any pairs.
    Failed,
    /// The caller exhausted every projected pair.
    Succeeded,
}
impl From<MergeOutcome> for OutcomeName {
    fn from(value: MergeOutcome) -> Self {
        match value {
            MergeOutcome::Failed => const { timing::outcome_literal(b"Failed") },
            MergeOutcome::Succeeded => const { timing::outcome_literal(b"Succeeded") },
        }
    }
}
