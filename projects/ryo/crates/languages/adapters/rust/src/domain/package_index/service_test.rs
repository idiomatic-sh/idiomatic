//! The `links` index's cases: which package holds a file.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::package_index::interface::PackageIndexServicePort;
use crate::domain::package_index::types::OwningPackage;
use crate::domain::paths::types::{RepoPath, RepoPathSet};
use crate::domain::rust_targets::interface::BatchServicePort as Batch;
use crate::domain::rust_targets::types::{Package, PackageTargetRoots, TargetPackages};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::types::FilePath;
use std::collections::{BTreeMap, BTreeSet};

/// The file whose package is asked for.
type Fixture = &'static str;
/// The directory of the package that holds it, or `none`.
type Value = &'static str;
type Failure = ();

/// The production worker and its substitution control.
#[derive(Clone, Copy)]
enum Scenario {
    /// Original project fixtures.
    Original(Fixture),
    /// Swap one project collaborator and compare outcomes.
    Injected,
}

/// Case input for the worker fixtures and substitution control.
type Input = Scenario;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("selected_targets_extend_ownership_to_their_directories"),
        word: Word::Succeeds,
        input: || Scenario::Injected,
        expect: Expect::Value("selected"),
    },
    Case {
        name: CaseName("the_innermost_package_holds_a_file"),
        word: Word::Succeeds,
        input: || Scenario::Original("inner/src/lib.rs"),
        expect: Expect::Value("inner"),
    },
    Case {
        name: CaseName("a_file_outside_the_inner_package_is_held_by_the_outer"),
        word: Word::Succeeds,
        input: || Scenario::Original("src/lib.rs"),
        expect: Expect::Value(""),
    },
];

fn subject(file: Fixture) -> Value {
    let files: Vec<_> = [
        "target/fake/Cargo.toml",
        "target/fake/src/lib.rs",
        "Cargo.toml",
        "inner/Cargo.toml",
        "inner/src/lib.rs",
        "src/lib.rs",
    ]
    .iter()
    .map(|each| FilePath::from((*each).to_owned()))
    .collect();
    let roots = PackageTargetRoots(BTreeMap::from([
        (
            RepoPath(Box::default()),
            BTreeSet::from([RepoPath("src/lib.rs".into())]),
        ),
        (
            RepoPath("inner".into()),
            BTreeSet::from([RepoPath("inner/src/lib.rs".into())]),
        ),
    ]));
    let builder = crate::factory::package_index(QuietKit);
    let project = builder.build(&files, &[RepoPath("target".into())], &roots);
    assert_eq!(project.owners.directories.len(), 2);
    assert_eq!(project.kept.len(), 4);
    assert!(
        !project
            .kept
            .contains(&RepoPath("target/fake/src/lib.rs".into()))
    );
    match builder.package_of(&project.owners, &RepoPath(file.into())) {
        OwningPackage::Owned(package) => Box::leak(package.0.clone()),
        OwningPackage::Outside => "none",
    }
}

fn check(service: &impl PackageIndexServicePort) {
    let project = service.build(&[], &[], &PackageTargetRoots::default());
    assert!(project.kept.is_empty());
    assert_eq!(project.owners.extents.len(), 0);
}

#[test]
fn succeeds() {
    let service = crate::factory::package_index(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| {
        Ok(match input {
            Scenario::Original(fixture) => subject(fixture),
            Scenario::Injected => selected_targets_extend_ownership_to_their_directories(),
        })
    });
}

/// A target enumerator whose manifest declares an external crate root.
struct ExternalTarget;
impl Batch for ExternalTarget {
    fn visit_roots(&self, _: &RepoPathSet, _: &PackageTargetRoots) -> TargetPackages {
        TargetPackages(vec![Package {
            directory: RepoPath("app".into()),
            roots: vec![RepoPath("external/lib.rs".into())],
        }])
    }
}

fn selected_targets_extend_ownership_to_their_directories() -> Value {
    let files = ["app/Cargo.toml", "external/lib.rs"].map(|file| FilePath::from(file.to_owned()));
    let file = RepoPath("external/lib.rs".into());
    let baseline = crate::factory::package_index(QuietKit);
    let original = baseline.build(&files, &[], &PackageTargetRoots::default());
    assert_eq!(
        baseline.package_of(&original.owners, &file),
        OwningPackage::Outside
    );
    let selected = crate::domain::package_index::factory::new(
        crate::domain::paths::factory::new(QuietKit),
        ExternalTarget,
        QuietKit,
    );
    let changed = selected.build(&files, &[], &PackageTargetRoots::default());
    assert_eq!(
        selected.package_of(&changed.owners, &file),
        OwningPackage::Owned(&RepoPath("app".into()))
    );
    "selected"
}
