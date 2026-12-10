//! Unit tests for the `manifests` concept service.

use super::interface::Manifests as _;
use super::service::ManifestsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Relation;

type Input = Relation;
type Value = bool;
type Failure = ();

/// Case rows checking manifest relation coverage.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("includes_analyzed_source"),
        word: Word::Succeeds,
        input: || Relation::AnalyzedSource,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("includes_project_namespace_membership"),
        word: Word::Succeeds,
        input: || Relation::ProjectNamespaceMembership,
        expect: Expect::Value(true),
    },
    Case {
        name: CaseName("excludes_syntax_only_function_relation"),
        word: Word::Succeeds,
        input: || Relation::Function,
        expect: Expect::Value(false),
    },
];

/// Checks whether `relation` is declared in `ManifestsService::relations`.
fn subject(relation: Input) -> bool {
    let all = ManifestsService.relations();
    all.len() == 8_usize && all.contains(&relation)
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
