//! Services implementing `Notes` on `Symbols`.

use super::interface::Notes;
use super::types::Noted;
use crate::author::concepts::symbol_table::types::{NoteWord, Symbols};
use crate::author::types::NameNote;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::CellWord;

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

/// Indexed note assignment on a worker's symbol table.
#[derive(Debug)]
pub struct NoteAssignmentService<'i, I: instrumentation::Instruments> {
    /// Selected by the caller for the current file.
    instruments: &'i I,
}

impl<'i, I: instrumentation::Instruments> NoteAssignmentService<'i, I> {
    /// Borrow the caller's instruments for indexed writes.
    #[must_use = "use the bound service to assign symbol notes"]
    pub const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: instrumentation::Instruments> Notes for NoteAssignmentService<'_, I> {
    fn has_noted_words(&self, symbols: &Symbols) -> Noted {
        NotesService.has_noted_words(symbols)
    }
    fn note_of(&self, symbols: &Symbols, name: Symbol) -> NameNote {
        NotesService.note_of(symbols, name)
    }
    fn note_word(&self, symbols: &mut Symbols, word: CellWord) {
        NotesService.note_word(symbols, word);
    }
    fn set_note(&self, symbols: &mut Symbols, name: Symbol, value: NameNote) {
        let mark = self
            .instruments
            .enter(instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NoteAssignmentService.set_note)
            )));
        NotesService.set_note(symbols, name, value);
        self.instruments.leave(mark, &[]);
    }
}
