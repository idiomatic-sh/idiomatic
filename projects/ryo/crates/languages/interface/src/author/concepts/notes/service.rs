//! Stateless service implementing `Notes` on `Symbols`.

use super::interface::Notes;
use super::types::Noted;
use crate::author::concepts::symbol_table::types::{NoteWord, Symbols};
use crate::author::types::NameNote;
use ryo_relations::Symbol;
use ryo_table::CellWord;

/// Stateless unit service for `Notes` operations.
#[derive(Clone, Copy, Debug, Default)]
pub struct NotesService;

impl Notes for NotesService {
    fn has_noted_words(&self, symbols: &Symbols) -> Noted {
        if symbols.engine().notes.listed.is_empty() {
            Noted::Nothing
        } else {
            Noted::Words
        }
    }

    fn note_of(&self, symbols: &Symbols, name: Symbol) -> NameNote {
        let index = usize::try_from(u32::from(name)).unwrap_or(usize::MAX);
        symbols
            .engine()
            .notes
            .indexed
            .get(index)
            .copied()
            .unwrap_or_default()
    }

    fn note_word(&self, symbols: &mut Symbols, word: CellWord) {
        symbols.engine_mut().notes.listed.push(NoteWord::from(word));
    }

    fn set_note(&self, symbols: &mut Symbols, name: Symbol, value: NameNote) {
        let index = usize::try_from(u32::from(name)).unwrap_or(usize::MAX);
        let indexed = &mut symbols.engine_mut().notes.indexed;
        if indexed.len() <= index {
            indexed.resize(index.saturating_add(1_usize), NameNote::default());
        }
        if let Some(slot) = indexed.get_mut(index) {
            *slot = value;
        }
    }
}
