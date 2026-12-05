//! Resolve table names and translate file-local symbols for a bound relation.

use super::constants::EMPTY_NAME;
use super::types::{
    CellWord, ColumnName, Count, Half, NameText, Offset, Position, ReservedWords, WordMap,
    WordRenumbering,
};
use std::rc::Rc;

/// Copies the compact base dictionary into this snapshot.
#[must_use]
pub fn word_map(base: WordRenumbering<'_>, reserved: ReservedWords) -> WordMap {
    WordMap {
        prefix: base.0.iter().copied().map(u32::from).collect(),
        reserved,
    }
}

/// Appends the next own word to the file dictionary.
///
/// # Panics
///
/// The file identifier must follow the prefix and the run identifier must fit in 32 bits.
pub fn own(map: &mut WordMap, file_word: CellWord, run_word: CellWord) {
    assert_eq!(
        usize::try_from(u64::from(file_word)),
        Ok(map.prefix.len()),
        "own words follow the file prefix"
    );
    let run = u32::try_from(u64::from(run_word));
    assert!(run.is_ok(), "own word exceeds a run identifier");
    map.prefix.push(run.unwrap_or_default());
}

/// Looks up a prefix entry, a reserved word, or the run's absent word.
#[must_use]
pub fn run_word(map: &WordMap, file_word: CellWord) -> CellWord {
    let raw = u64::from(file_word);
    let number = map
        .prefix
        .get(usize::try_from(raw).unwrap_or(usize::MAX))
        .copied()
        .unwrap_or_else(|| lookup(&map.reserved, raw));
    CellWord::from(u64::from(number))
}

/// Creates the initially empty reserved dictionary.
///
/// # Panics
///
/// The absent word must be a compact run identifier.
#[must_use]
pub fn reserved_words(absent: CellWord) -> ReservedWords {
    let number = u32::try_from(u64::from(absent));
    assert!(number.is_ok(), "absent word exceeds a run identifier");
    ReservedWords {
        absent: number.unwrap_or_default(),
        words: Rc::default(),
    }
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
    let _previous = Rc::make_mut(&mut reserved.words).insert(
        Half::from(file.unwrap_or_default()),
        run.unwrap_or_default(),
    );
}

/// Translates a word outside the prefix, including out-of-range input.
fn lookup(reserved: &ReservedWords, word: u64) -> u32 {
    match u32::try_from(word) {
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
#[must_use]
pub const fn name_literal<const N: usize>(bytes: &[u8; N]) -> NameText<'_> {
    let (name, valid) = match str::from_utf8(bytes) {
        Ok(name) => (name, true),
        Err(_) => (EMPTY_NAME, false),
    };
    assert!(valid, "names must be UTF-8");
    NameText(name)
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
#[must_use]
pub const fn cell_word_from_le_bytes(bytes: [u8; 8]) -> CellWord {
    CellWord(u64::from_le_bytes(bytes))
}

/// Constructs the value from its little-endian encoding.
#[must_use]
pub const fn count_from_le_bytes(bytes: [u8; size_of::<usize>()]) -> Count {
    Count(usize::from_le_bytes(bytes))
}

/// Constructs the value from its little-endian encoding.
#[must_use]
pub(super) const fn offset_from_le_bytes(bytes: [u8; 4]) -> Offset {
    Offset(u32::from_le_bytes(bytes))
}

/// Constructs the value from its little-endian encoding.
#[must_use]
pub const fn position_from_le_bytes(bytes: [u8; 4]) -> Position {
    Position(u32::from_le_bytes(bytes))
}
