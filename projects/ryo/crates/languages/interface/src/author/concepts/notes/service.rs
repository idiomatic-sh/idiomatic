//! Services implementing `Notes` on `Symbols`.
use super::interface::NotesServicePort;
use super::types::Noted;
use crate::author::concepts::symbol_table::types::{NoteWord, Symbols};
use crate::author::types::NameNote;
use instrumentation::{Instruments, PointName};
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::CellWord;

/// Records notes operations on the caller's worker.
#[derive(Clone, Debug)]
pub(super) struct NotesService<I: Instruments> {
    /// The recorder selected at composition.
    instruments: I,
}
impl<I: Instruments> NotesService<I> {
    /// Bind the recorder for symbol notes.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> NotesServicePort for NotesService<I> {
    fn has_noted_words(&self, symbols: &Symbols) -> Noted {
        if symbols.as_ref().notes.listed.is_empty() {
            Noted::Nothing
        } else {
            Noted::Words
        }
    }

    fn note_of(&self, symbols: &Symbols, name: Symbol) -> NameNote {
        let index = usize::try_from(u32::from(name)).unwrap_or(usize::MAX);
        symbols
            .as_ref()
            .notes
            .indexed
            .get(index)
            .copied()
            .unwrap_or(NameNote::from(0_u32))
    }

    fn note_word(&self, symbols: &mut Symbols, word: CellWord) {
        symbols.as_mut().notes.listed.push(NoteWord::from(word));
    }

    fn set_note(&self, symbols: &mut Symbols, name: Symbol, value: NameNote) {
        let mark = self.instruments.enter(PointName::from(concat!(
            module_path!(),
            stringify!(::),
            stringify!(NotesService.set_note)
        )));
        let index = usize::try_from(u32::from(name)).unwrap_or(usize::MAX);
        let indexed = &mut symbols.as_mut().notes.indexed;
        if indexed.len() <= index {
            indexed.resize(index.saturating_add(1_usize), NameNote::default());
        }
        if let Some(slot) = indexed.get_mut(index) {
            *slot = value;
        }
        self.instruments.leave(mark, &[]);
    }
}
