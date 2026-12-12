//! Resolve table names and translate file-local symbols for a bound relation.

use super::constants::EMPTY_NAME;
use super::errors::TableError;
use super::schema::{Shape, ShapeStorage};
use super::types::{
    CellWord, ColumnName, ColumnNumber, Count, Half, NameText, Position, ReservedWords,
    ShapeColumn, WordMap, WordRenumbering,
};
use super::types::{EncodedCellWord, EncodedColumnName, EncodedCount, EncodedPosition};
use super::types::{
    FileDictionary, ReservedDictionary, wrap_cell_word, wrap_count, wrap_name, wrap_position,
};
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

/// Copies the compact base dictionary into this snapshot.
#[must_use = "keep the map to translate file-local words into run words"]
pub fn word_map(base: WordRenumbering<'_>, reserved: ReservedWords) -> WordMap {
    FileDictionary {
        prefix: base.0.to_vec(),
        reserved,
    }
    .into()
}

/// Appends the next own word to the file dictionary.
///
/// # Panics
///
/// The file identifier must follow the prefix and the run identifier must fit in 32 bits.
pub fn own(map: &mut WordMap, file_word: CellWord, run_word: CellWord) {
    let map = map.as_mut();
    assert_eq!(
        usize::try_from(u64::from(file_word)),
        Ok(map.prefix.len()),
        "own words follow the file prefix"
    );
    map.prefix.push(dictionary_id(run_word));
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

/// Looks up a prefix entry, a reserved word, or the run's absent word.
#[must_use = "use the translated run word when reading the file-local cell"]
pub fn run_word(map: &WordMap, file_word: CellWord) -> CellWord {
    let map = map.as_ref();
    let raw = u64::from(file_word);
    let number = map
        .prefix
        .get(usize::try_from(raw).unwrap_or(usize::MAX))
        .copied()
        .unwrap_or_else(|| lookup(&map.reserved, file_word));
    CellWord::from(u64::from(u32::from(number)))
}

/// Creates the initially empty reserved dictionary.
///
/// # Panics
///
/// The absent word must be a compact run identifier.
#[must_use = "keep the reserved dictionary to bind special words and resolve absent entries"]
pub fn reserved_words(absent: CellWord) -> ReservedWords {
    ReservedDictionary {
        absent: dictionary_id(absent),
        words: Arc::default(),
    }
    .into()
}

/// Records a reserved translation for subsequent snapshots.
///
/// # Panics
///
/// Both identifiers must fit in a dictionary word.
pub fn reserve(reserved: &mut ReservedWords, file_word: CellWord, run_word: CellWord) {
    let file = dictionary_id(file_word);
    let run = dictionary_id(run_word);
    let _previous = Arc::make_mut(&mut reserved.as_mut().words).insert(file, run);
}

/// Translates a word outside the prefix, including out-of-range input.
fn lookup(reserved: &ReservedWords, word: CellWord) -> Half {
    let reserved = reserved.as_ref();
    match u32::try_from(u64::from(word)) {
        Ok(key) => reserved
            .words
            .get(&Half::from(key))
            .copied()
            .unwrap_or(reserved.absent),
        Err(_) => reserved.absent,
    }
}

/// Constructs a name from a static UTF-8 byte literal.
///
/// # Panics
///
/// Panics if the bytes are invalid UTF-8.
#[must_use = "use the decoded name to identify a table column"]
pub const fn name_literal<const N: usize>(bytes: &EncodedColumnName<N>) -> NameText<'_> {
    let decoded = str::from_utf8(bytes);
    assert!(decoded.is_ok(), "names must be UTF-8");
    let name = match decoded {
        Ok(name) => name,
        Err(_) => EMPTY_NAME,
    };
    wrap_name(name)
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

/// Constructs the value from its little-endian encoding.
#[must_use = "use the decoded word as the table cell value"]
pub const fn cell_word_from_le_bytes(bytes: EncodedCellWord) -> CellWord {
    wrap_cell_word(u64::from_le_bytes(bytes))
}

/// Constructs the value from its little-endian encoding.
#[must_use = "use the decoded count when specifying the number of items"]
pub const fn count_from_le_bytes(bytes: EncodedCount) -> Count {
    wrap_count(usize::from_le_bytes(bytes))
}

/// Constructs the value from its little-endian encoding.
#[must_use = "use the decoded position to identify a node in the file tree"]
pub const fn position_from_le_bytes(bytes: EncodedPosition) -> Position {
    wrap_position(u32::from_le_bytes(bytes))
}

/// The columns in declaration order.
#[must_use = "read the returned slice to inspect the columns in declaration order"]
pub fn columns(shape: &Shape) -> &[ShapeColumn] {
    shape.as_ref().as_ref()
}

/// Finds the ordinal of the first column of this name.
///
/// # Errors
///
/// Returns the requested spelling and shape when the column has no addressable ordinal.
pub fn column_number(shape: &Shape, name: NameText<'_>) -> Result<ColumnNumber, TableError> {
    let spelling = <&str>::from(name);
    stored_ordinal(shape, name).ok_or_else(|| TableError::NoSuchColumn {
        name: ColumnName::from(spelling.to_owned()),
        shape: shape.clone(),
    })
}

/// For repeated expensive queries, search an ordinal-only shared index.
fn stored_ordinal(shape: &Shape, name: NameText<'_>) -> Option<ColumnNumber> {
    let backing = match shape.as_ref() {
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
pub struct WordTranslator<I> {
    /// Measurement capability selected by the worker.
    instruments: I,
}
impl<I: instrumentation::Instruments> WordTranslator<I> {
    /// Bind the worker’s instrumentation to column translation.
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
    /// Return the corresponding run word for every input cell in order.
    #[must_use = "use the translated words to construct the packed column"]
    pub fn translate(&self, map: &WordMap, words: &[CellWord]) -> Vec<CellWord> {
        if words.is_empty() {
            return Vec::new();
        }
        self.instruments
            .measure(super::types::TranslationPoint::Column.into(), || {
                words
                    .iter()
                    .copied()
                    .map(|word| run_word(map, word))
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
