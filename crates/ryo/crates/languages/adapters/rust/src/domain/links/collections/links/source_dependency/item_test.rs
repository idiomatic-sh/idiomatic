//! Unit tests for the `source_dependency` manifest item.

use super::item::SourceDependencyItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{ManifestItem, Relation, RelationsItem};

/// Test scenario for `SourceDependencyItem`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Checks that the item targets `Relation::SourceDependency`.
    RelationKind,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = Relation;
/// Case failure type.
type Failure = ();

/// Case table for `source_dependency`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("binds_source_dependency_relation"),
    word: Word::Succeeds,
    input: || Scenario::RelationKind,
    expect: Expect::Value(Relation::SourceDependency),
}];

/// Runs one `source_dependency` test scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::RelationKind => {
            <<SourceDependencyItem as ManifestItem>::Relation as RelationsItem>::relation()
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
