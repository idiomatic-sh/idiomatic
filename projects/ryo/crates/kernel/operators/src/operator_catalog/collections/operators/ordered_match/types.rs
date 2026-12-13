//! Physical join keys and the positions they order.
use crate::operator_catalog::concepts::arguments::types::AsOfBound;
use ryo_symbols::Dictionary;
use ryo_table::{CellWord, ColumnName, RowNumber, Shape};

/// A word of the pinned as-of key hashing algorithm.
#[derive(Clone, Copy)]
pub(crate) struct KeyHash(pub u64);

/// Signed order and stable input row ordinal.
pub(crate) type OrderedRow = (i64, RowNumber);

/// Compare the semantic key first, then the signed order and stable input row.
#[derive(Eq, Ord, PartialEq, PartialOrd)]
pub(crate) struct OrderedKey<K> {
    /// Value of the grouping projection.
    pub key: K,
    /// The point within the group.
    pub point: OrderedRow,
}
/// The original ordered comparison for one column; its value exists only during comparison.
#[derive(Eq, Ord, PartialEq, PartialOrd)]
pub(crate) enum Part<'a> {
    /// Borrowed UTF-8 or arbitrary symbol bytes.
    Text(Spelling<'a>),
    /// A signed numeric cell.
    Number(SignedWord),
    /// All other table cell kinds compare by their stored word.
    Word(CellWord),
}

/// The two signed numeric components with the sign bits biased into unsigned order.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NumericKey(pub u128);

/// Both input orders for a distinct symbol. Positions have already been validated.
#[derive(Default)]
pub(crate) struct Matches {
    /// Left-hand consumers.
    pub left: Vec<OrderedRow>,
    /// Right-hand rows supplied at most once.
    pub right: Vec<OrderedRow>,
}

/// The physical input and its bound key and order columns.
pub(crate) struct Input<'a, Rows> {
    /// Rows read by the kernel.
    pub rows: &'a Rows,
    /// Columns of those rows.
    pub shape: &'a Shape,
    /// Written equality key.
    pub keys: &'a [ColumnName],
    /// Signed order word within each equality group.
    pub order: &'a ColumnName,
}

/// Bytes are compared lexicographically, including reserved and non-UTF8 spellings.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Spelling<'a>(pub &'a [u8]);

/// The signed interpretation of one numerical cell.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct SignedWord(pub i64);

/// How each input row selects the right-hand rows of the same key.
#[derive(Clone, Copy)]
pub(crate) enum Pairing<'a, I> {
    /// Take each strictly later right row at most once.
    Consume(&'a Dictionary<I>),
    /// Include all ties at the nearest permitted position.
    Nearest(AsOfBound),
}

/// A join input whose cached cursors and physical reader cannot be supplied separately.
pub(crate) struct BoundInput<'a, Rows: ryo_table::TableColumns> {
    /// Reader and cursors retained from projection through matching.
    pub columns: crate::operator_catalog::concepts::columns::schema::OpenedColumns<'a, Rows>,
    /// Names of the physical columns.
    pub shape: &'a Shape,
    /// Written equality key.
    pub keys: &'a [ColumnName],
    /// Order within each group.
    pub order: &'a ColumnName,
}
