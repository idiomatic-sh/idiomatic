//! Resolve table names and translate file-local symbols for a bound relation.

use super::errors::TableError;
use super::interface::TableServicePort;
use super::schema::{ColumnNumber, Shape};
use super::types::{
    ByteSpan, CellColumn, CellWord, ColumnName, Count, Half, NameText, Offset, ReservedWords,
    SignedCellCount, TableOrdinal, TranslationPoint, WordMap, WordRenumbering,
};
use crate::row_key::interface::RowKeyServicePort;
use crate::row_lookup::interface::RowLookupServicePort;
use core::fmt::{Debug, Formatter, Result as FmtResult};
use instrumentation::{Instruments, PointName};
use std::hash::{Hash, Hasher};
use std::ops::Index;
use zerocopy::IntoBytes as _;

use std::sync::Arc;

impl TableOrdinal {
    /// Read a position in a table whose ordinals are already bounded by its format.
    ///
    /// # Panics
    /// A position above the format limit would alias an existing row.
    #[must_use = "use the ordinal to address the table"]
    #[track_caller]
    pub fn from_index(index: impl Into<Count>) -> Self {
        let count = index.into();
        let [first, second, third, fourth, ..] = count.0.to_le_bytes();
        let ordinal = u32::from_le_bytes([first, second, third, fourth]);
        assert_eq!(
            usize::try_from(ordinal),
            Ok(count.0),
            "table ordinal exceeds 32 bits"
        );
        Self(ordinal)
    }
}

impl SignedCellCount {
    /// Encode a slice position as a signed cell.
    ///
    /// # Panics
    /// Counts beyond the maximum slice length cannot be represented as signed cells.
    #[must_use = "use the signed count when writing the cell"]
    pub fn from_index(index: impl Into<Count>) -> Self {
        let count = index.into();
        #[cfg(target_pointer_width = "32")]
        {
            Self(i64::from(TableOrdinal::from_index(count).0))
        }
        #[cfg(target_pointer_width = "64")]
        {
            let number = i64::from_le_bytes(count.0.to_le_bytes());
            assert!(number >= 0, "count exceeds signed cell width");
            Self(number)
        }
    }
}

impl Half {
    /// Upper half of a packed word, independent of the host byte order.
    #[must_use = "use the upper half of the packed word"]
    pub fn high(word: CellWord) -> Self {
        let [_, _, _, _, first, second, third, fourth] = word.0.to_le_bytes();
        Half::from(u32::from_le_bytes([first, second, third, fourth]))
    }

    /// Lower half of a packed word, independent of the host byte order.
    #[must_use = "use the lower half of the packed word"]
    pub fn low(word: CellWord) -> Self {
        let [first, second, third, fourth, ..] = word.0.to_le_bytes();
        Half::from(u32::from_le_bytes([first, second, third, fourth]))
    }
}

// A borrowed [CellWord] must hash identically to the reference engine's [u64],
// including the hasher call boundaries for empty and multiword slices.
impl Hash for CellWord {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        u64::from(*self).hash(state);
    }
    fn hash_slice<H>(data: &[Self], state: &mut H)
    where
        H: Hasher,
    {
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

impl Index<CellWord> for WordMap {
    type Output = Half;
    fn index(&self, index: CellWord) -> &Self::Output {
        let raw = u64::from(index);
        let reserved = &self.reserved;
        if let Some(number) = self.prefix.get(usize::try_from(raw).unwrap_or(usize::MAX)) {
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

impl Debug for WordMap {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let identifiers = core::fmt::from_fn(|output| {
            output
                .debug_list()
                .entries(self.prefix.iter().copied().map(u32::from))
                .finish()
        });
        f.debug_struct(stringify!(WordMap))
            .field(stringify!(prefix), &identifiers)
            .field(stringify!(reserved), &self.reserved)
            .finish()
    }
}

impl Debug for ReservedWords {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        let words = core::fmt::from_fn(|output| {
            output
                .debug_map()
                .entries(self.words.iter().map(|(file, run)| (file, u32::from(*run))))
                .finish()
        });
        f.debug_struct(stringify!(ReservedWords))
            .field(stringify!(words), &words)
            .field(stringify!(absent), &u32::from(self.absent))
            .finish()
    }
}

impl From<TranslationPoint> for PointName {
    fn from(value: TranslationPoint) -> Self {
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
impl<I: Instruments, K: RowKeyServicePort, L: RowLookupServicePort> TableService<I, K, L> {
    /// Bind the worker’s instrumentation to column translation.
    pub(super) fn new(instruments: I, keys: K, lookup: L) -> Self {
        Self {
            instruments,
            keys,
            lookup,
        }
    }
}

impl<I: Instruments, K: RowKeyServicePort, L: RowLookupServicePort> TableServicePort
    for TableService<I, K, L>
{
    fn row_key(self) -> impl RowKeyServicePort {
        self.keys
    }
    fn row_lookup(self) -> impl RowLookupServicePort {
        self.lookup
    }
    fn word_map(&self, base: WordRenumbering<'_>, reserved: ReservedWords) -> WordMap {
        WordMap {
            prefix: base.0.to_vec(),
            reserved,
        }
    }
    fn own(&self, map: &mut WordMap, file_word: CellWord, run_word: CellWord) {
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
        ReservedWords {
            absent: dictionary_id(absent),
            words: Arc::default(),
        }
    }
    fn reserve(&self, reserved: &mut ReservedWords, file_word: CellWord, run_word: CellWord) {
        let file = dictionary_id(file_word);
        let run = dictionary_id(run_word);
        let _previous = Arc::make_mut(&mut reserved.words).insert(file, run);
    }
    fn column_number(&self, shape: &Shape, name: NameText<'_>) -> Result<ColumnNumber, TableError> {
        let spelling = <&str>::from(name);
        ColumnNumber::try_from((shape, name)).map_err(|_missing| TableError::NoSuchColumn {
            name: ColumnName::from(spelling.to_owned()),
            shape: shape.clone(),
        })
    }
    /// Return the corresponding run word for every input cell in order.
    fn translate(&self, map: &WordMap, words: &[CellWord]) -> CellColumn {
        if words.is_empty() {
            return CellColumn::default();
        }
        CellColumn(
            self.instruments
                .measure(TranslationPoint::Column.into(), || {
                    words
                        .iter()
                        .copied()
                        .map(|word| self.run_word(map, word))
                        .collect()
                }),
        )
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

impl ByteSpan {
    /// A missing span starts past its end.
    pub const NO_SPAN: Self = Self {
        start: Offset(u32::MAX),
        end: Offset(u32::MIN),
    };
}
