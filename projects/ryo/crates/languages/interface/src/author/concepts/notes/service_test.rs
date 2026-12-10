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
