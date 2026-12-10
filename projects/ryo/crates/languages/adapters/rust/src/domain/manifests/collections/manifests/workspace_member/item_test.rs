//! Unit tests for the `workspace_member` manifest item.

use super::item::WorkspaceMemberItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{ManifestItem, Relation, RelationsItem};

/// Test scenario for `WorkspaceMemberItem`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Checks that the item targets `Relation::WorkspaceMember`.
    RelationKind,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = Relation;
/// Case failure type.
type Failure = ();

/// Case table for `workspace_member`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("binds_workspace_member_relation"),
    word: Word::Succeeds,
    input: || Scenario::RelationKind,
    expect: Expect::Value(Relation::WorkspaceMember),
}];

/// Runs one `workspace_member` test scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::RelationKind => {
            <<WorkspaceMemberItem as ManifestItem>::Relation as RelationsItem>::relation()
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
