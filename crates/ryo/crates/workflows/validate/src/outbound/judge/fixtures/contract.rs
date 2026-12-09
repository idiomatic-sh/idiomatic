//! What every judge adapter must pass.

use super::super::interface::JudgePort;
use super::fake::sample_checked_query;
use ryo_plan::PlanError;
use ryo_relations::{KindVocabularies, KindVocabulary, KindWord, LanguageName};

/// Runs the shared behavioral contract against any `JudgePort` implementation.
pub(crate) fn check(adapter: &impl JudgePort) {
    let checked = sample_checked_query();

    let empty_kinds = KindVocabularies(Vec::new());
    let judged = adapter
        .judge(&checked, &empty_kinds)
        .expect("empty kind vocabularies accept the checked query");
    assert!(u64::from(judged.steps) > 0);

    let mismatched_kinds = KindVocabularies(vec![KindVocabulary {
        language: LanguageName::from(String::from("demo")),
        kinds: vec![KindWord::from(String::from("struct_item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }]);
    let unknown = adapter.judge(&checked, &mismatched_kinds);
    assert!(matches!(unknown, Err(PlanError::UnknownKind(_))));
}
