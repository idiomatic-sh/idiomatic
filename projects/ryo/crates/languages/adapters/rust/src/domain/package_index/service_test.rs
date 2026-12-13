//! The `links` index's cases: which package holds a file.

use crate::domain::package_index::interface::PackageIndex as _;
use std::collections::{BTreeMap, BTreeSet};

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::paths::types::RepoPath;

/// The file whose package is asked for.
type Fixture = &'static str;
/// The directory of the package that holds it, or `none`.
type Value = &'static str;
type Failure = ();

/// The rows of this part's cases.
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
    .map(|each| ryo_language::FilePath::from((*each).to_owned()))
    .collect();
    let roots = BTreeMap::from([
        (
            RepoPath(Box::default()),
            BTreeSet::from([RepoPath("src/lib.rs".into())]),
        ),
        (
            RepoPath("inner".into()),
            BTreeSet::from([RepoPath("inner/src/lib.rs".into())]),
        ),
    ]);
    let builder = crate::package_index(crate::fixtures::contract::QuietKit);
    let project = builder.build(&files, &[RepoPath("target".into())], &roots);
    assert_eq!(project.owners.directories.len(), 2);
    assert_eq!(project.kept.len(), 4);
    assert!(
        !project
            .kept
            .contains(&RepoPath("target/fake/src/lib.rs".into()))
    );
    builder
        .package_of(&project.owners, &RepoPath(file.into()))
        .map_or("none", |package| Box::leak(package.0.clone()))
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| {
        Ok(match input {
            Scenario::Original(fixture) => subject(fixture),
            Scenario::Injected => selected_targets_extend_ownership_to_their_directories(),
        })
    });
}

/// A target enumerator whose manifest declares an external crate root.
struct ExternalTarget;
impl crate::domain::rust_targets::interface::Batch for ExternalTarget {
    type Instruments = ();
    type Paths = ();
    fn new((): (), (): ()) -> Self {
        Self
    }
    fn visit_roots(
        &self,
        _: &BTreeSet<RepoPath>,
        _: &BTreeMap<RepoPath, BTreeSet<RepoPath>>,
        mut emit: impl FnMut(RepoPath, Vec<RepoPath>),
    ) {
        emit(
            RepoPath("app".into()),
            vec![RepoPath("external/lib.rs".into())],
        );
    }
}

fn selected_targets_extend_ownership_to_their_directories() -> Value {
    use crate::fixtures::contract::QuietKit;
    let files = ["app/Cargo.toml", "external/lib.rs"]
        .map(|file| ryo_language::FilePath::from(file.to_owned()));
    let file = RepoPath("external/lib.rs".into());
    let baseline = crate::package_index(QuietKit);
    let original = baseline.build(&files, &[], &BTreeMap::new());
    assert_eq!(baseline.package_of(&original.owners, &file), None);
    let selected = super::service::PackageIndexService::new(
        crate::domain::paths::service::PathsService,
        ExternalTarget,
        QuietKit,
    );
    let changed = selected.build(&files, &[], &BTreeMap::new());
    assert_eq!(
        selected.package_of(&changed.owners, &file),
        Some(&RepoPath("app".into()))
    );
    "selected"
}
