//! Data contracts for ordered-match and as-of join keys.
use crate::operator_catalog::collections::operators::ordered_match::types::KeyHash;
use ryo_symbols::intern::types::Dictionary;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    table::types::{CellKind, CellWord, RowNumber},
};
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
    pub key: Key<'a, Cursor>,
    /// Dictionary used for both join sides.
    pub symbols: &'a Dictionary,
    /// Kinds bound from the logical source shapes before the scan.
    pub kinds: &'a [CellKind],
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
