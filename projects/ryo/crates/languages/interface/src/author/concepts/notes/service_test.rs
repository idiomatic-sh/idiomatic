//! Unit tests for `NotesService` symbol notes and noted word tracking.

use super::interface::Notes as _;
use super::service::NotesService;
use super::types::Noted;
use crate::author::concepts::symbol_table::interface::SymbolTable as _;
use crate::author::concepts::symbol_table::service::SymbolTableService;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::NameNote;
use ryo_relations::Symbol;
use ryo_table::CellWord;

#[test]
fn a_note_is_kept_for_its_name_until_the_names_are_cleared() {
    let mut symbols = Symbols::default();
    NotesService.set_note(&mut symbols, Symbol::from(3_u32), NameNote::from(7_u32));
    assert_eq!(
        NotesService.note_of(&symbols, Symbol::from(3_u32)),
        NameNote::from(7_u32),
        "noted symbol reads back its note"
    );
    assert_eq!(
        NotesService.note_of(&symbols, Symbol::from(1_u32)),
        NameNote::default(),
        "unnoted symbol in range reads default"
    );
    assert_eq!(
        NotesService.note_of(&symbols, Symbol::from(9_u32)),
        NameNote::default(),
        "unnoted symbol past end reads default"
    );
    SymbolTableService.clear_symbols(&mut symbols);
    assert_eq!(
        NotesService.note_of(&symbols, Symbol::from(3_u32)),
        NameNote::default(),
        "clearing symbols clears symbol notes"
    );
}

#[test]
fn a_noted_word_is_seen_until_the_names_are_cleared() {
    let mut symbols = Symbols::default();
    assert_eq!(
        NotesService.has_noted_words(&symbols),
        Noted::Nothing,
        "empty symbol table has no noted words"
    );
    NotesService.note_word(&mut symbols, CellWord::from(5_u64));
    assert_eq!(
        NotesService.has_noted_words(&symbols),
        Noted::Words,
        "noting a word reports Noted::Words"
    );
    SymbolTableService.clear_symbols(&mut symbols);
    assert_eq!(
        NotesService.has_noted_words(&symbols),
        Noted::Nothing,
        "clearing symbols resets noted words to Nothing"
    );
}

#[test]
fn replacing_a_note_preserves_earlier_notes_and_the_unassigned_gap() {
    let mut symbols = Symbols::default();
    let notes = super::service::NoteAssignmentService::new(NotesService, instrumentation::Off);
    for (at, value) in [(1_u32, 7_u32), (4, 31), (4, 700)] {
        notes.set_note(&mut symbols, Symbol::from(at), NameNote::from(value));
    }
    assert_eq!(
        [0_u32, 1, 2, 3, 4, 5]
            .map(|at| u32::from(NotesService.note_of(&symbols, Symbol::from(at)))),
        [0, 7, 0, 0, 700, 0],
        "a repeated assignment only updates its own symbol"
    );
    assert_eq!(
        notes.has_noted_words(&symbols),
        Noted::Nothing,
        "an indexed write must not append listed words"
    );
}

/// Stores the note on the next symbol to distinguish this policy from the default.
struct ShiftedNotes;

impl super::interface::Notes for ShiftedNotes {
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
        NotesService.set_note(symbols, Symbol::from(u32::from(name) + 1), value);
    }
}

#[test]
fn assignment_uses_the_selected_note_destination() {
    let mut symbols = Symbols::default();
    let notes = super::service::NoteAssignmentService::new(ShiftedNotes, instrumentation::Off);
    notes.set_note(&mut symbols, Symbol::from(1_u32), NameNote::from(41_u32));
    assert_eq!(
        u32::from(NotesService.note_of(&symbols, Symbol::from(1_u32))),
        0
    );
    assert_eq!(
        u32::from(NotesService.note_of(&symbols, Symbol::from(2_u32))),
        41
    );
}
