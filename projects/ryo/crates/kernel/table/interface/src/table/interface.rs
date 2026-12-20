//! The `table` contract.

use crate::row_key::interface::RowKeyServicePort;
use crate::row_lookup::interface::RowLookupServicePort;
use crate::table::errors::TableError;
use crate::table::schema::ColumnNumber;
use crate::table::schema::Shape;
use crate::table::types::CellColumn;
use crate::table::types::CellWord;
use crate::table::types::NameText;
use crate::table::types::ReservedWords;
use crate::table::types::WordMap;
use crate::table::types::WordRenumbering;
/// Schema resolution and file-local dictionary translation.
pub trait TableServicePort: Clone + Send + Sync {
    /// Take the configured grouping service.
    fn row_key(self) -> impl RowKeyServicePort;
    /// Take the configured index service with its worker storage.
    fn row_lookup(self) -> impl RowLookupServicePort;

    /// Copies the compact base dictionary into this snapshot.
    #[must_use = "keep the map to translate file-local words into run words"]
    fn word_map(&self, base: WordRenumbering<'_>, reserved: ReservedWords) -> WordMap;
    /// Appends the next own word to the file dictionary.
    ///
    /// # Panics
    ///
    /// The file identifier must follow the prefix and the run identifier must fit in 32 bits.
    fn own(&self, map: &mut WordMap, file_word: CellWord, run_word: CellWord);
    /// Looks up a prefix entry, a reserved word, or the run's absent word.
    #[must_use = "use the translated run word when reading the file-local cell"]
    fn run_word(&self, map: &WordMap, file_word: CellWord) -> CellWord;
    /// Creates the initially empty reserved dictionary.
    ///
    /// # Panics
    ///
    /// The absent word must be a compact run identifier.
    #[must_use = "keep the reserved dictionary to bind special words and resolve absent entries"]
    fn reserved_words(&self, absent: CellWord) -> ReservedWords;
    /// Records a reserved translation for subsequent snapshots.
    ///
    /// # Panics
    ///
    /// Both identifiers must fit in a dictionary word.
    fn reserve(&self, reserved: &mut ReservedWords, file_word: CellWord, run_word: CellWord);
    /// Finds the ordinal of the first column of this name.
    ///
    /// # Errors
    ///
    /// Returns the requested spelling and shape when the column has no addressable ordinal.
    fn column_number(&self, shape: &Shape, name: NameText<'_>) -> Result<ColumnNumber, TableError>;
    /// Translate an entire column in source order.
    fn translate(&self, map: &WordMap, words: &[CellWord]) -> CellColumn;
}
