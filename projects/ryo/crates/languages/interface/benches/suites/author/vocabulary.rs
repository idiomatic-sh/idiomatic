//! Vocabulary and empty-context validation helpers for the `author` benchmark suite.

use super::{
    ByteSlice, FilePath, NameText, ObservedEntries, ObservedEntryState, Off, Offset, ReplayError,
    Symbol, Symbols, TokenWordBuffer, TokenWordSpelling, author_fixture, kind_index, token_words,
};
use ryo_language::author::concepts::kind_index::interface::KindIndexServicePort as _;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort as _;
use ryo_language::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use ryo_language::author::concepts::token_words::interface::TokenWordsServicePort as _;

/// Check empty project state outside the file-processing measurement.
fn verify_empty_context() {
    let project_ctx = crate::fixture_inputs::context(Off);
    let observed_entries = ObservedEntries::empty();
    let receipt = project_ctx.receipt(&observed_entries);
    assert_eq!(receipt, [], "empty receipt");
    let unobserved = FilePath::from(String::new());
    let state = project_ctx.state(&observed_entries, &unobserved);
    assert_eq!(state, ObservedEntryState::Unknown, "absent path");
}

/// Validate the vocabulary controls before timing any captured file.
pub(super) fn verify_vocabulary() -> Result<(), ReplayError> {
    verify_empty_context();
    let kinds = kind_index::factory::new(Off)
        .collect_names(["root", "leaf"].into_iter().map(NameText::from));
    if kinds.0 != ["root", "leaf"].map(NameText::from) {
        return Err(ReplayError::new("kind names changed order"));
    }
    let mut vocabulary = Symbols::empty();
    let source = ByteSlice::from(&b"root"[..]);
    let root = author_fixture::table().intern_source(
        &mut vocabulary,
        source,
        Offset::from(0),
        Offset::from(4),
    );
    if root != Symbol::from(0_u32) {
        return Err(ReplayError::new(
            "first spelling was not assigned the first symbol",
        ));
    }
    let mut buffer = TokenWordBuffer::empty();
    let batch = token_words::factory::new(author_fixture::table(), Off).collect_words(
        token_words::types::TokenWordSink {
            symbols: &mut vocabulary,
            words: &mut buffer,
        },
        source,
        kinds.0.iter().copied().map(TokenWordSpelling::Text),
    );
    if batch != [Symbol::from(0_u32), Symbol::from(1_u32)] {
        return Err(ReplayError::new("token batch lost its spelling order"));
    }
    Ok(())
}
