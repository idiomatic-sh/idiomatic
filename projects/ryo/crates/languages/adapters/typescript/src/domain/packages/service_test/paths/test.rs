//! Locate package directories and resolve references at path boundaries.

use super::super::super::interface::{PackageLocationsServicePort, RelativePathsServicePort};
use super::super::super::types::{Containment, Directory, ManifestPath, RepositoryPath};
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::fixtures::contract::QuietKit;

type Input = RepositoryPath<'static>;
type Value = Directory<'static>;
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[Case {
    name: CaseName("root_manifest_has_an_empty_directory"),
    word: Word::Succeeds,
    input: || RepositoryPath("package.json"),
    expect: Expect::Value(Directory("")),
}];

fn subject(path: Input) -> Value {
    crate::fixtures::contracts::packages().directory(path)
}

#[test]
fn succeeds() {
    check(&super::super::super::factory::new(
        QuietKit,
        crate::domain::manifests::factory::new(QuietKit),
    ));
    run(CASES, Word::Succeeds, |path| Ok(subject(path)));
}

fn check(service: &(impl PackageLocationsServicePort + RelativePathsServicePort)) {
    assert_eq!(
        service.directory(RepositoryPath("app/package.json")),
        Directory("app")
    );
    assert_eq!(
        service.within(Directory("app"), RepositoryPath("app/index.ts")),
        Containment::Inside
    );
    assert_eq!(
        service.within(Directory("app"), RepositoryPath("apple/index.ts")),
        Containment::Outside
    );
    assert_eq!(
        service.relative(Directory("app"), RepositoryPath("../lib/package.json")),
        ManifestPath("lib/package.json".into())
    );
}
