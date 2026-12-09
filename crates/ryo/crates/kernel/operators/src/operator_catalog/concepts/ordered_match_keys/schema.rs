//! Compare join keys by visiting their original table cells.
use crate::operator_catalog::collections::operators::ordered_match::types::{
    KeyHash, Part, SignedWord, Spelling,
};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::{Dictionary, Lookup as _};
use ryo_table::{CellKind, CellWord, ColumnRead, RowNumber};
use std::cmp::Ordering;
use std::hash::{Hash, Hasher};

/// An equality key retains its source row and projection, including an empty projection.
pub(crate) struct Key<'a, Cursor> {
    /// Ordered key columns on this side of the relation.
    pub columns: &'a [Cursor],
    /// First row of the group.
    pub row: RowNumber,
}

/// Read words in projection order without building a tuple.
fn key_words<Cursor>(key: &Key<'_, Cursor>) -> impl Iterator<Item = CellWord>
where
    Cursor: ColumnRead,
{
    key.columns.iter().map(|&column| column.at(key.row))
}

// The as-of result exposes the frozen FxHashMap's bucket traversal. These are the
// byte-compression seeds and two-word mixing schedule of rustc-hash 2.1.3. Read
// the projected native-endian words in place instead of assembling the byte slice.
/// Compress the same bytes as the original row key.
fn fx_words<Cursor>(key: &Key<'_, Cursor>) -> KeyHash
where
    Cursor: ColumnRead,
{
    const FIRST: u64 = 0x243f_6a88_85a3_08d3;
    const SECOND: u64 = 0x1319_8a2e_0370_7344;
    const BULK: u64 = 0xa409_3822_299f_31d0;
    let read = |column: Cursor| u64::from_le(u64::from(column.at(key.row)));
    let (mut first, mut second) = (FIRST, SECOND);
    if let Some((&last, prefix)) = key.columns.split_last() {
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
    KeyHash(
        product(KeyHash(first), KeyHash(second)).0
            ^ u64::try_from(key.columns.len())
                .unwrap_or(u64::MAX)
                .wrapping_mul(8),
    )
}

impl<Cursor: ColumnRead> Hash for Key<'_, Cursor> {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        // CellWord slices write one length prefix and one contiguous byte sequence.
        // The pinned FxHasher compresses that sequence to u64 before mixing it.
        self.columns.len().hash(state);
        state.write_u64(fx_words(self).0);
    }
}

/// Match the pinned `FxHasher`'s widening or split-word multiplication for this target.
#[cfg(any(
    all(
        target_pointer_width = "64",
        not(any(target_arch = "sparc64", target_arch = "wasm64"))
    ),
    target_arch = "aarch64",
    target_arch = "x86_64",
    all(target_family = "wasm", target_feature = "wide-arithmetic")
))]
fn product(left: KeyHash, right: KeyHash) -> KeyHash {
    let bits = u128::from(left.0) * u128::from(right.0);
    let folded = bits ^ (bits >> u64::BITS);
    KeyHash(u64::try_from(folded & u128::from(u64::MAX)).unwrap_or_default())
}

/// Match the pinned split-word hash on targets without a widening multiply.
#[cfg(not(any(
    all(
        target_pointer_width = "64",
        not(any(target_arch = "sparc64", target_arch = "wasm64"))
    ),
    target_arch = "aarch64",
    target_arch = "x86_64",
    all(target_family = "wasm", target_feature = "wide-arithmetic")
)))]
fn product(left: KeyHash, right: KeyHash) -> KeyHash {
    let mask = u64::from(u32::MAX);
    KeyHash(
        ((left.0 & mask) * (right.0 >> u32::BITS))
            ^ ((left.0 >> u32::BITS) * (right.0 & mask)).rotate_right(u32::BITS),
    )
}
impl<Cursor: ColumnRead> PartialEq for Key<'_, Cursor> {
    fn eq(&self, other: &Self) -> bool {
        key_words(self).eq(key_words(other))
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
/// Borrow the semantic value of an already validated cell.
pub(crate) fn part(dictionary: &Dictionary, kind: CellKind, word: CellWord) -> Part<'_> {
    match kind {
        CellKind::Symbol => Part::Text(Spelling(
            dictionary
                .text(crate::kernels::concepts::columns::schema::low_ordinal(word))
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
        if kind == CellKind::Symbol && u64::from(column.at(key.row)) >= u64::from(symbols.count()) {
            return Err(OperatorFault::ShapeMismatch);
        }
    }
    Ok(SemanticKey {
        key,
        symbols,
        kinds,
    })
}

/// Read one typed component at a time.
fn semantic_parts<'a, Cursor>(
    semantic: &'a SemanticKey<'a, Cursor>,
) -> impl Iterator<Item = Part<'a>>
where
    Cursor: ColumnRead,
{
    semantic
        .key
        .columns
        .iter()
        .zip(semantic.kinds)
        .map(|(&column, &kind)| part(semantic.symbols, kind, column.at(semantic.key.row)))
}
impl<Cursor: ColumnRead> Ord for SemanticKey<'_, Cursor> {
    fn cmp(&self, other: &Self) -> Ordering {
        semantic_parts(self).cmp(semantic_parts(other))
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
