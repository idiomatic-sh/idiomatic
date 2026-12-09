//! Unit tests for `screening_pass::schema` lend completeness and position-word projection.

use super::schema::{
    FieldVocabulary, lend_completeness, project_position_words, refresh_file_fields,
};
use super::types::FileLend;
use crate::scan::concepts::file_inputs::types::WordSlice;
use crate::scan::types::FileBytes;
use crate::screen::types::{ParseRecovery, ProjectionCoverage};
use ryo_language::{FactSource, FillCompleteness};
use ryo_symbols::FrozenDictionary;

#[test]
fn not_lent_produces_complete_lend_state_and_empty_projections() {
    let mut lend = FileLend::<dyn FactSource>::NotLent;
    let state = lend_completeness(&mut lend);
    assert_eq!(state.parse, ParseRecovery::Whole);
    assert_eq!(state.completeness.kinds, ProjectionCoverage::Complete);
    assert_eq!(state.fills_complete, FillCompleteness::Complete);

    let mut dict = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut words = Vec::new();
    project_position_words(&lend, FileBytes::from(&b"abc"[..]), &mut dict, &mut words);
    assert_eq!(words.len(), 0_usize);

    let mut fields = WordSlice::default();
    refresh_file_fields(&lend, FieldVocabulary::PerFile, &mut dict, &mut fields);
    assert_eq!(fields.as_slice(), []);
}
