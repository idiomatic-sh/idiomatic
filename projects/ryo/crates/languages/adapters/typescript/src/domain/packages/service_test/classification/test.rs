//! Classify only exact package basenames.

use super::super::super::interface::ManifestPathsServicePort;
use super::super::super::types::{ManifestKind, RepositoryPath};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;

type Input = RepositoryPath<'static>;
type Value = ManifestKind;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("partial_basename_is_not_a_package"),
    word: Word::Succeeds,
    input: || RepositoryPath("apps/otherpackage.json"),
    expect: Expect::Value(ManifestKind::Configuration),
}];

fn subject(path: Input) -> Value {
    crate::fixtures::contracts::packages().is_package(path)
}

#[test]
fn succeeds() {
    check(&super::super::super::factory::new(
        QuietKit,
        crate::domain::manifests::factory::new(QuietKit),
    ));
    run(CASES, Word::Succeeds, |path| Ok(subject(path)));
}

fn check(service: &impl ManifestPathsServicePort) {
    assert_eq!(
        service.is_package(RepositoryPath("app/package.json")),
        ManifestKind::Package
    );
    assert_eq!(
        service.is_package(RepositoryPath("app/tsconfig.json")),
        ManifestKind::Configuration
    );
}
