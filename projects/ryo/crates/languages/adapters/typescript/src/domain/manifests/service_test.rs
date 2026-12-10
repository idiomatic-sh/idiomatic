//! Unit cases for `ManifestsService`.

use super::interface::Manifests as _;
use super::service::ManifestsService;
use crate::cases::{Case, CaseName, Expect, Word, run};
use ryo_language::Relation;

/// Scenarios checking TypeScript's manifest-backed relations list.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// Count of manifest-backed relations.
    Count,
    /// Includes `PackageDependency` and excludes `ModuleIdentity`.
    Membership,
}

type Input = Scenario;
type Value = usize;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("six_manifest_relations"),
        word: Word::Succeeds,
        input: || Scenario::Count,
        expect: Expect::Value(6),
    },
    Case {
        name: CaseName("contains_package_dependency_not_module_identity"),
        word: Word::Succeeds,
        input: || Scenario::Membership,
        expect: Expect::Value(1),
    },
];

fn subject(scenario: Scenario) -> usize {
    let rels = ManifestsService.relations();
    match scenario {
        Scenario::Count => rels.len(),
        Scenario::Membership => usize::from(
            rels.contains(&Relation::PackageDependency)
                && !rels.contains(&Relation::ModuleIdentity),
        ),
    }
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
