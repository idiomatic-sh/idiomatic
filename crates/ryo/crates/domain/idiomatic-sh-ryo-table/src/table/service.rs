//! Resolve table names and translate file-local symbols for a bound relation.

use super::constants::EMPTY_NAME;
use super::errors::TableError;
use super::schema::{Shape, stored_columns};
use super::types::{
    CellWord, ColumnName, ColumnNumber, Count, Half, NameText, Position, ReservedWords,
    ShapeColumn, WordMap, WordRenumbering,
};
use super::types::{EncodedCellWord, EncodedColumnName, EncodedCount, EncodedPosition};
use super::types::{
    FileDictionary, ReservedDictionary, into_spelling, wrap_cell_word, wrap_column_name,
    wrap_count, wrap_name, wrap_position,
};
use std::rc::Rc;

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
    let run = u32::try_from(u64::from(run_word));
    assert!(run.is_ok(), "own word exceeds a run identifier");
    map.prefix.push(Half::from(run.unwrap_or_default()));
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
    let number = u32::try_from(u64::from(absent));
    assert!(number.is_ok(), "absent word exceeds a run identifier");
    ReservedDictionary {
        absent: Half::from(number.unwrap_or_default()),
        words: Rc::default(),
    }
    .into()
}

/// Records a reserved translation for subsequent snapshots.
///
/// # Panics
///
/// Both identifiers must fit in a dictionary word.
pub fn reserve(reserved: &mut ReservedWords, file_word: CellWord, run_word: CellWord) {
    let file = u32::try_from(u64::from(file_word));
    let run = u32::try_from(u64::from(run_word));
    assert!(
        file.is_ok() && run.is_ok(),
        "reserved word exceeds a dictionary identifier"
    );
    let _previous = Rc::make_mut(&mut reserved.as_mut().words).insert(
        Half::from(file.unwrap_or_default()),
        Half::from(run.unwrap_or_default()),
    );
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
        wrap_column_name(value.into_boxed_str())
    }
}

impl From<ColumnName> for String {
    fn from(value: ColumnName) -> Self {
        into_spelling(value).into_string()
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
    stored_columns(shape)
}

/// Finds the ordinal of the first column of this name.
///
/// # Errors
///
/// Returns the requested spelling and shape when the column has no addressable ordinal.
pub fn column_number(shape: &Shape, name: NameText<'_>) -> Result<ColumnNumber, TableError> {
    let spelling = <&str>::from(name);
    (0..=u32::MAX)
        .zip(columns(shape))
        .find(|(_, column)| column.name.as_ref() == spelling)
        .map(|(ordinal, _)| ColumnNumber::from(ordinal))
        .ok_or_else(|| TableError::NoSuchColumn {
            name: ColumnName::from(spelling.to_owned()),
            shape: shape.clone(),
        })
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
