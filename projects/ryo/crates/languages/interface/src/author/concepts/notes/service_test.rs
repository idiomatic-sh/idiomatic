//! Unit tests for `NotesService` symbol notes and noted word tracking.
use super::interface::NotesServicePort;
use super::types::Noted;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::NameNote;
use instrumentation::Off;
use ryo_relations::terms::types::Symbol;
use ryo_table::table::types::CellWord;

#[test]
fn a_note_is_kept_for_its_name_until_the_names_are_cleared() {
    check(&super::factory::new(Off));
}
fn check(service: &impl NotesServicePort) {
    let mut symbols = Symbols::default();
    service.set_note(&mut symbols, Symbol::from(3_u32), NameNote::from(7_u32));
    assert_eq!(
        service.note_of(&symbols, Symbol::from(3_u32)),
        NameNote::from(7_u32),
        "noted symbol reads back its note"
    );
    assert_eq!(
        service.note_of(&symbols, Symbol::from(1_u32)),
        NameNote::default(),
        "unnoted symbol in range reads default"
    );
    assert_eq!(
        service.note_of(&symbols, Symbol::from(9_u32)),
        NameNote::default(),
        "unnoted symbol past end reads default"
    );
    crate::author::concepts::symbol_table::factory::new(
        crate::author::service_test::terms::new(Off),
        Off,
    )
    .clear_symbols(&mut symbols);
    assert_eq!(
        service.note_of(&symbols, Symbol::from(3_u32)),
        NameNote::default(),
        "clearing symbols clears symbol notes"
    );
}

#[test]
fn a_noted_word_is_seen_until_the_names_are_cleared() {
    let mut symbols = Symbols::default();
    assert_eq!(
        super::factory::new(Off).has_noted_words(&symbols),
        Noted::Nothing,
        "empty symbol table has no noted words"
    );
    super::factory::new(Off).note_word(&mut symbols, CellWord::from(5_u64));
    assert_eq!(
        super::factory::new(Off).has_noted_words(&symbols),
        Noted::Words,
        "noting a word reports Noted::Words"
    );
    crate::author::concepts::symbol_table::factory::new(
        crate::author::service_test::terms::new(Off),
        Off,
    )
    .clear_symbols(&mut symbols);
    assert_eq!(
        super::factory::new(Off).has_noted_words(&symbols),
        Noted::Nothing,
        "clearing symbols resets noted words to Nothing"
    );
}

#[test]
fn replacing_a_note_preserves_earlier_notes_and_the_unassigned_gap() {
    let mut symbols = Symbols::default();
    let notes = super::factory::new(Off);
    for (at, value) in [(1_u32, 7_u32), (4, 31), (4, 700)] {
        notes.set_note(&mut symbols, Symbol::from(at), NameNote::from(value));
    }
    assert_eq!(
        [0_u32, 1, 2, 3, 4, 5]
            .map(|at| u32::from(super::factory::new(Off).note_of(&symbols, Symbol::from(at)))),
        [0, 7, 0, 0, 700, 0],
        "a repeated assignment only updates its own symbol"
    );
    assert_eq!(
        notes.has_noted_words(&symbols),
        Noted::Nothing,
        "an indexed write must not append listed words"
    );
}
