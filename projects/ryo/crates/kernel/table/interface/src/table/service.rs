//! Resolve table names and translate file-local symbols for a bound relation.

use super::errors::TableError;
use super::schema::{Shape, ShapeStorage};
use super::types::{
    CellWord, ColumnName, ColumnNumber, Count, Half, NameText, ReservedWords, ShapeColumn, WordMap,
    WordRenumbering,
};
use super::types::{FileDictionary, ReservedDictionary};
use std::borrow::Borrow as _;
use std::sync::Arc;

// A borrowed [CellWord] must hash identically to the reference engine's [u64],
// including the hasher call boundaries for empty and multiword slices.
impl std::hash::Hash for CellWord {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        u64::from(*self).hash(state);
    }
    fn hash_slice<H>(data: &[Self], state: &mut H)
    where
        H: std::hash::Hasher,
    {
        use zerocopy::IntoBytes as _;
        state.write(data.as_bytes());
    }
}

/// Decode the low half only when it represents the complete dictionary ID.
fn dictionary_id(word: CellWord) -> Half {
    let raw = u64::from(word);
    let [first, second, third, fourth, ..] = raw.to_le_bytes();
    let compact = u32::from_le_bytes([first, second, third, fourth]);
    assert_eq!(
        raw,
        u64::from(compact),
        "dictionary word exceeds a 32-bit identifier"
    );
    Half::from(compact)
}

impl std::ops::Index<CellWord> for WordMap {
    type Output = Half;
    fn index(&self, index: CellWord) -> &Self::Output {
        let dictionary = self.as_ref();
        let raw = u64::from(index);
        let reserved = dictionary.reserved.as_ref();
        if let Some(number) = dictionary
            .prefix
            .get(usize::try_from(raw).unwrap_or(usize::MAX))
        {
            return number;
        }
        match u32::try_from(raw) {
            Ok(key) => reserved
                .words
                .get(&Half::from(key))
                .unwrap_or(&reserved.absent),
            Err(_) => &reserved.absent,
        }
    }
}
impl From<String> for ColumnName {
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<ColumnName> for String {
    fn from(value: ColumnName) -> Self {
        value.0.into_string()
    }
}

/// For repeated expensive queries, search an ordinal-only shared index.
fn stored_ordinal(shape: &Shape, name: NameText<'_>) -> Option<ColumnNumber> {
    let backing = match shape.borrow() {
        ShapeStorage::Linear(columns) => return scan(columns, name),
        ShapeStorage::Indexed(backing) => backing,
    };
    let columns = &backing.columns;
    if let Some(order) = backing.ordered.get() {
        let position = order.partition_point(|ordinal| spelling(columns, *ordinal) < Some(name));
        let ordinal = *order.get(position)?;
        return (spelling(columns, ordinal) == Some(name)).then_some(ordinal);
    }
    let ordinal = scan(columns, name);
    let scanned = ordinal.map_or(columns.len(), |i| {
        usize::try_from(u32::from(i))
            .unwrap_or(usize::MAX)
            .saturating_add(1)
    });
    let comparisons =
        usize::from(super::schema::IndexBudget::from(Count::from(columns.len())).comparisons);
    let savings = scanned.saturating_sub(comparisons);
    if savings != 0
        && backing
            .remaining_scan_cost
            .try_update(
                std::sync::atomic::Ordering::Relaxed,
                std::sync::atomic::Ordering::Relaxed,
                |remaining| remaining.checked_sub(savings),
            )
            .is_err()
    {
        let _order = backing.ordered.get_or_init(|| {
            let mut ordinals: Vec<_> = (0..=u32::MAX)
                .zip(columns.iter())
                .map(|(position, _)| ColumnNumber::from(position))
                .collect();
            ordinals.sort_unstable_by(|left, right| {
                spelling(columns, *left)
                    .cmp(&spelling(columns, *right))
                    .then_with(|| left.cmp(right))
            });
            ordinals.into_boxed_slice()
        });
    }
    ordinal
}

/// Resolves the first matching declaration, preserving original column order.
fn scan(columns: &[ShapeColumn], name: NameText<'_>) -> Option<ColumnNumber> {
    (0..=u32::MAX)
        .zip(columns)
        .find(|(_, column)| column.name.as_ref() == <&str>::from(name))
        .map(|(ordinal, _)| ColumnNumber::from(ordinal))
}

/// Borrows the original spelling for a representable ordinal.
fn spelling(columns: &[ShapeColumn], ordinal: ColumnNumber) -> Option<NameText<'_>> {
    columns
        .get(usize::try_from(u32::from(ordinal)).unwrap_or(usize::MAX))
        .map(|column| NameText::from(column.name.as_ref()))
}

impl core::fmt::Debug for WordMap {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let dictionary = self.as_ref();
        let identifiers = core::fmt::from_fn(|output| {
            output
                .debug_list()
                .entries(dictionary.prefix.iter().copied().map(u32::from))
                .finish()
        });
        f.debug_struct(stringify!(WordMap))
            .field(stringify!(prefix), &identifiers)
            .field(stringify!(reserved), &dictionary.reserved)
            .finish()
    }
}

impl core::fmt::Debug for ReservedWords {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let reserved = self.as_ref();
        let words = core::fmt::from_fn(|output| {
            output
                .debug_map()
                .entries(
                    reserved
                        .words
                        .iter()
                        .map(|(file, run)| (file, u32::from(*run))),
                )
                .finish()
        });
        f.debug_struct(stringify!(ReservedWords))
            .field(stringify!(words), &words)
            .field(stringify!(absent), &u32::from(reserved.absent))
            .finish()
    }
}

impl From<super::types::TranslationPoint> for instrumentation::PointName {
    fn from(value: super::types::TranslationPoint) -> Self {
        Self::from(<&'static str>::from(value))
    }
}

/// Translate a whole file-local symbol column before packing it.
#[derive(Clone, Copy, Debug)]
pub(super) struct TableService<I, K, L> {
    /// Measurement capability selected by the worker.
    instruments: I,
    /// Selected row grouping.
    keys: K,
    /// Selected posting builder.
    lookup: L,
}
impl<
    I: instrumentation::Instruments,
    K: crate::row_key::interface::RowKeyServicePort,
    L: crate::row_lookup::interface::RowLookupServicePort,
> TableService<I, K, L>
{
    /// Bind the worker’s instrumentation to column translation.
    pub(super) fn new(instruments: I, keys: K, lookup: L) -> Self {
        Self {
            instruments,
            keys,
            lookup,
        }
    }
}
use super::interface::TableServicePort;
impl<
    I: instrumentation::Instruments,
    K: crate::row_key::interface::RowKeyServicePort,
    L: crate::row_lookup::interface::RowLookupServicePort,
> TableServicePort for TableService<I, K, L>
{
    fn row_key(self) -> impl crate::row_key::interface::RowKeyServicePort {
        self.keys
    }
    fn row_lookup(self) -> impl crate::row_lookup::interface::RowLookupServicePort {
        self.lookup
    }
    fn word_map(&self, base: WordRenumbering<'_>, reserved: ReservedWords) -> WordMap {
        FileDictionary {
            prefix: base.0.to_vec(),
            reserved,
        }
        .into()
    }
    fn own(&self, map: &mut WordMap, file_word: CellWord, run_word: CellWord) {
        let map = map.as_mut();
        assert_eq!(
            usize::try_from(u64::from(file_word)),
            Ok(map.prefix.len()),
            "own words follow the file prefix"
        );
        map.prefix.push(dictionary_id(run_word));
    }
    fn run_word(&self, map: &WordMap, file_word: CellWord) -> CellWord {
        CellWord::from(u64::from(u32::from(map[file_word])))
    }
    fn reserved_words(&self, absent: CellWord) -> ReservedWords {
        ReservedDictionary {
            absent: dictionary_id(absent),
            words: Arc::default(),
        }
        .into()
    }
    fn reserve(&self, reserved: &mut ReservedWords, file_word: CellWord, run_word: CellWord) {
        let file = dictionary_id(file_word);
        let run = dictionary_id(run_word);
        let _previous = Arc::make_mut(&mut reserved.as_mut().words).insert(file, run);
    }
    fn column_number(&self, shape: &Shape, name: NameText<'_>) -> Result<ColumnNumber, TableError> {
        let spelling = <&str>::from(name);
        stored_ordinal(shape, name).ok_or_else(|| TableError::NoSuchColumn {
            name: ColumnName::from(spelling.to_owned()),
            shape: shape.clone(),
        })
    }
    /// Return the corresponding run word for every input cell in order.
    fn translate(&self, map: &WordMap, words: &[CellWord]) -> Vec<CellWord> {
        if words.is_empty() {
            return Vec::new();
        }
        self.instruments
            .measure(super::types::TranslationPoint::Column.into(), || {
                words
                    .iter()
                    .copied()
                    .map(|word| self.run_word(map, word))
                    .collect()
            })
    }
}

/// Widen a stored half word losslessly on all supported targets.
impl From<Half> for usize {
    fn from(ordinal: Half) -> Self {
        const {
            assert!(
                usize::BITS >= u32::BITS,
                "half words require at least 32 address bits"
            );
        }
        let [first, second, third, fourth] = u32::from(ordinal).to_le_bytes();
        usize::from(u16::from_le_bytes([first, second]))
            | (usize::from(u16::from_le_bytes([third, fourth])) << 16_u32)
    }
}

impl super::types::ByteSpan {
    /// A missing span starts past its end.
    pub const NO_SPAN: Self = Self {
        start: super::types::Offset(u32::MAX),
        end: super::types::Offset(u32::MIN),
    };
}
