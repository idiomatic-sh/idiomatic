//! Unit tests for lend completeness, field vocabulary refresh, and bare non-ASCII word classification.
use super::interface::FieldWordsServicePort as _;
use super::service;
use super::service::is_normalizable_bare_word;
use crate::scan::concepts::fact_access::service_test::RefusingFile;
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::concepts::screening_pass::types::{FieldVocabulary, FileLend};
use crate::scan::service_test::dictionaries;
use crate::screen::types::{NonAsciiBareWord, ParseRecovery, ProjectionCoverage};
use instrumentation::Off;
use ryo_language::NameText;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;

#[test]
fn not_lent_produces_complete_lend_state_and_empty_field_projections() {
    let lend = FileLend::<RefusingFile>::NotLent;
    let state = service::lend_completeness(&lend);
    assert_eq!(state.parse, ParseRecovery::Whole);
    assert_eq!(state.completeness.kinds, ProjectionCoverage::Complete);

    let mut dict = dictionaries(Off).layer(&FrozenDictionary::default());
    let mut fields = WordSlice::default();
    super::factory::new(dictionaries(Off), Off).refresh_file_fields(
        &lend,
        FieldVocabulary::PerFile,
        &mut dict,
        &mut fields,
    );
    assert_eq!(fields.as_ref(), []);
}

#[test]
fn is_normalizable_bare_word_ignores_comments_and_strings_but_flags_identifiers() {
    for safe in ["", "eval", "# \u{00e9}tude", "\"\u{00e9}tude\""] {
        assert_eq!(
            is_normalizable_bare_word(NameText::from(safe)),
            NonAsciiBareWord::Absent,
            "token {safe:?} must not trigger NonAsciiBareWord"
        );
    }
    for risky in [
        "\u{ff45}\u{ff56}\u{ff41}\u{ff4c}",
        "\\u0066oo",
        "\u{00e4}\\u0062",
    ] {
        assert_eq!(
            is_normalizable_bare_word(NameText::from(risky)),
            NonAsciiBareWord::Present,
            "token {risky:?} must trigger NonAsciiBareWord"
        );
    }
}
