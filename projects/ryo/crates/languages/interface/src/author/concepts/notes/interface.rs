//! Contract for reading and recording per-file notes on a `Symbols` table.

use super::types::Noted;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::NameNote;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::CellWord;

/// Records and queries per-symbol numeric notes and listed cell words for one file.
pub trait NotesServicePort {
    /// Reports whether any words have been noted on `symbols` for the current file.
    fn has_noted_words(&self, symbols: &Symbols) -> Noted;

    /// Returns the note word attached to `name`, or default zero if none was set.
    fn note_of(&self, symbols: &Symbols, name: Symbol) -> NameNote;

    /// Appends one noted `word` to the current file's note word list.
    fn note_word(&self, symbols: &mut Symbols, word: CellWord);

    /// Sets the note word `value` attached to `name` for the remainder of the current file.
    fn set_note(&self, symbols: &mut Symbols, name: Symbol, value: NameNote);
}
