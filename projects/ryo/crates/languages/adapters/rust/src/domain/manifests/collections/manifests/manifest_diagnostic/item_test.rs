//! Unit tests for the `manifest_diagnostic` manifest item.

use super::item::ManifestDiagnosticItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{ManifestItem, Relation, RelationsItem};

/// Test scenario for `ManifestDiagnosticItem`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Checks that the item targets `Relation::ManifestDiagnostic`.
    RelationKind,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = Relation;
/// Case failure type.
type Failure = ();

/// Case table for `manifest_diagnostic`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("binds_manifest_diagnostic_relation"),
    word: Word::Succeeds,
    input: || Scenario::RelationKind,
    expect: Expect::Value(Relation::ManifestDiagnostic),
}];

/// Runs one `manifest_diagnostic` test scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::RelationKind => {
            <<ManifestDiagnosticItem as ManifestItem>::Relation as RelationsItem>::relation()
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
