//! Unit tests for the `file_package` manifest item.

use super::item::FilePackageItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{ManifestItem, Relation, RelationsItem};

/// Test scenario for `FilePackageItem`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Checks that the item targets `Relation::FilePackage`.
    RelationKind,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = Relation;
/// Case failure type.
type Failure = ();

/// Case table for `file_package`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("binds_file_package_relation"),
    word: Word::Succeeds,
    input: || Scenario::RelationKind,
    expect: Expect::Value(Relation::FilePackage),
}];

/// Runs one `file_package` test scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::RelationKind => {
            <<FilePackageItem as ManifestItem>::Relation as RelationsItem>::relation()
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
