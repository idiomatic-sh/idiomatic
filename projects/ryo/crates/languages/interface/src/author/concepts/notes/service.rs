//! Services implementing `Notes` on `Symbols`.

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

/// Indexed note assignment on a worker's symbol table.
#[derive(Clone, Debug)]
pub struct NoteAssignmentService<P, I> {
    /// Operation selected at provider composition.
    notes: P,
    /// Recorder shared by the worker.
    instruments: I,
}

impl<P: Notes, I: instrumentation::Instruments> NoteAssignmentService<P, I> {
    /// Bind the worker's implementation and recorder once across file visits.
    #[must_use = "use the measured operation for this worker"]
    pub const fn new(notes: P, instruments: I) -> Self {
        Self { notes, instruments }
    }
}

impl<P: Notes, I: instrumentation::Instruments> Notes for NoteAssignmentService<P, I> {
    fn has_noted_words(&self, symbols: &Symbols) -> Noted {
        self.notes.has_noted_words(symbols)
    }
    fn note_of(&self, symbols: &Symbols, name: Symbol) -> NameNote {
        self.notes.note_of(symbols, name)
    }
    fn note_word(&self, symbols: &mut Symbols, word: CellWord) {
        self.notes.note_word(symbols, word);
    }
    fn set_note(&self, symbols: &mut Symbols, name: Symbol, value: NameNote) {
        let mark = self
            .instruments
            .enter(instrumentation::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(NoteAssignmentService.set_note)
            )));
        self.notes.set_note(symbols, name, value);
        self.instruments.leave(mark, &[]);
    }
}
