//! Unit tests for the `analyzed_source` manifest item.

use super::item::AnalyzedSourceItem;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::{ManifestItem, Relation, RelationsItem};

/// Test scenario for `AnalyzedSourceItem`.
#[derive(Clone, Copy)]
enum Scenario {
    /// Checks that the item targets `Relation::AnalyzedSource`.
    RelationKind,
}

/// Case input type.
type Input = Scenario;
/// Case value type.
type Value = Relation;
/// Case failure type.
type Failure = ();

/// Case table for `analyzed_source`.
const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("binds_analyzed_source_relation"),
    word: Word::Succeeds,
    input: || Scenario::RelationKind,
    expect: Expect::Value(Relation::AnalyzedSource),
}];

/// Runs one `analyzed_source` test scenario.
fn subject(scenario: Input) -> Value {
    match scenario {
        Scenario::RelationKind => {
            <<AnalyzedSourceItem as ManifestItem>::Relation as RelationsItem>::relation()
        }
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
