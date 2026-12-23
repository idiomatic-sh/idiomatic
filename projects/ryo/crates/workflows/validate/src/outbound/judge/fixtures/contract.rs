//! What every judge adapter must pass.
use super::super::interface::JudgeOutboundPort;
use super::fake;
use ryo_plan::lower::errors::PlanError;
use ryo_relations::description::types::{KindVocabularies, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::query_tokens::types::{StepIdentified, StepName, StepSpelling};

/// Runs the shared behavioral contract against any `JudgeOutboundPort` implementation.
pub(crate) fn check(adapter: &impl JudgeOutboundPort) {
    let checked = fake::sample_checked_query();

    let empty_kinds = KindVocabularies(Vec::new());
    let judged = adapter
        .judge(&checked, &empty_kinds)
        .expect("empty kind vocabularies accept the checked query");
    assert!(u64::from(judged.steps) > 0);

    let matching_kinds = KindVocabularies(vec![KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("demo")),
        kinds: vec![KindWord::from(String::from("function_item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }]);
    let matched = adapter
        .judge(&checked, &matching_kinds)
        .expect("matching kind vocabulary accepts the checked query");
    assert!(u64::from(matched.steps) > 0);

    let mismatched_kinds = KindVocabularies(vec![KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("demo")),
        kinds: vec![KindWord::from(String::from("struct_item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }]);
    let unknown = adapter.judge(&checked, &mismatched_kinds);
    assert!(
        matches!(
            &unknown,
            Err(PlanError::UnknownKind(entry)) if entry.word.as_ref() == "function_item"
        ),
        "mismatched kind vocabulary must return PlanError::UnknownKind, got {unknown:?}"
    );

    let bad_column = fake::checked_query_from(
        "let nodes = select no_such_col from \"syntax-tree\";\nemit nodes subject id key(id);",
    );
    let refused = adapter.judge(&bad_column, &empty_kinds);
    assert!(
        matches!(refused, Err(PlanError::Refused(_))),
        "unknown selected column must return PlanError::Refused, got {refused:?}"
    );

    let bad_project = fake::checked_query_from(
        "let nodes = select id, kind from \"syntax-tree\";\nlet bad = project(from=nodes, columns=[\"missing_col\"]);\nemit bad subject id key(id);",
    );
    let mut admission_query = checked.clone();
    admission_query.root = bad_project.root;
    let admission = adapter.judge(&admission_query, &empty_kinds);
    assert!(
        matches!(admission, Err(PlanError::Admission { .. })),
        "operator shape failure in root expansion must return PlanError::Admission, got {admission:?}"
    );

    let mut missing_emit_query = checked;
    missing_emit_query.root.emit.step = StepName(
        StepSpelling::from(String::new()),
        StepIdentified::Unassigned,
    );
    let uncompilable = adapter.judge(&missing_emit_query, &empty_kinds);
    assert!(
        matches!(
            uncompilable,
            Err(PlanError::MissingEmit | PlanError::Unplanned(_))
        ),
        "missing emit target must return PlanError::MissingEmit or PlanError::Unplanned, got {uncompilable:?}"
    );
    ryo_replay::report::contract_subject(module_path!(), adapter);
}
