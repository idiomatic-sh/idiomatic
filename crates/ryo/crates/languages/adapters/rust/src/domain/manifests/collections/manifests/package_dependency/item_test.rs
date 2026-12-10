//! Unit tests for the `package_dependency` manifest item.

use super::item::PackageDependencyItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{ManifestItem, Relation, RelationsItem};

/// Test scenario for `PackageDependencyItem`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Checks that the item targets `Relation::PackageDependency`.
    RelationKind,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = Relation;
/// Case failure type.
type Failure = ();

/// Case table for `package_dependency`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("binds_package_dependency_relation"),
    word: Word::Succeeds,
    input: || Scenario::RelationKind,
    expect: Expect::Value(Relation::PackageDependency),
}];

/// Runs one `package_dependency` test scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::RelationKind => {
            <<PackageDependencyItem as ManifestItem>::Relation as RelationsItem>::relation()
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
