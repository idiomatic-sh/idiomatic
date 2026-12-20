//! The `link_state` service's cases, on values alone.
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::conditions::types::PlatformCondition;
use crate::domain::dependencies::types::{Dependency, PackageLibraries};
use crate::domain::link_state::interface::LinkStateServicePort;
use crate::domain::packages::interface::PackagesServicePort as _;
use crate::domain::packages::types::{Located, Packages, WorkspacePackageMembership};
use crate::domain::paths::types::{RepoPath, RepoPathSet, Section};
use crate::domain::rust_targets::types::{
    BindingName, Checkout, Inheritance, PackageName, PackageTargetRoots,
};
use crate::fixtures::contract::QuietKit;
use ryo_language::Optionality;
use ryo_language::author::types::FilePath;
use ryo_replay::PointProbe;
use std::collections::{BTreeMap, BTreeSet};

/// A scenario: what is asked of what the manifests declared, shown.
type Input = fn() -> String;
/// What it came to.
type Value = &'static str;
type Failure = ();

fn declared() -> Packages {
    Packages {
        members: vec![WorkspacePackageMembership {
            workspace: RepoPath("Cargo.toml".into()),
            package: RepoPath("a/Cargo.toml".into()),
        }],
        dependencies: vec![Dependency {
            source: RepoPath("a/Cargo.toml".into()),
            target: Some(RepoPath("b/Cargo.toml".into())),
            origin: ryo_language::DependencyOrigin::Path,
            binding: BindingName("b".into()),
            package: PackageName("b".into()),
            kind: ryo_language::DependencyKind::Build,
            condition: PlatformCondition("cfg(unix)".into()),
            optional: Optionality::Optional,
            requirement: Section::Absent,
            checkout: Checkout::default(),
            inheritance: Inheritance::Own,
            replacement: Section::Absent,
        }],
        roots: PackageTargetRoots(BTreeMap::from([(
            RepoPath("a".into()),
            BTreeSet::from([RepoPath("a/src/lib.rs".into())]),
        )])),
        libraries: PackageLibraries::default(),
        outputs: vec![RepoPath("target".into())],
        refused: Vec::new(),
    }
}

fn files() -> Vec<FilePath> {
    ["Cargo.toml", "a/Cargo.toml", "b/Cargo.toml"]
        .iter()
        .map(|each| FilePath::from((*each).to_owned()))
        .collect()
}

fn located(files: &[FilePath]) -> Located {
    let names = crate::factory::package_reader(QuietKit).named_manifests(&declared());
    crate::domain::link_state::factory::new(QuietKit).located_of(files, names, declared())
}

fn listed() -> String {
    let located = located(&files());
    format!(
        "{:?}",
        located
            .listed
            .expect("requested manifest numbering")
            .values()
            .map(|each| u32::from(*each))
            .collect::<Vec<_>>()
    )
}

fn packages_declared() -> String {
    (located(&files()).packages == declared()).to_string()
}

fn unlisted() -> String {
    let located = located(&files()[..2]);
    format!(
        "{:?}",
        located
            .listed
            .expect("requested manifest numbering")
            .get(&RepoPath("b/Cargo.toml".into()))
            .map(|each| u32::from(*each))
    )
}

/// The rows of this part's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("what_the_manifests_declared_is_what_the_readers_read"),
        word: Word::Succeeds,
        input: || packages_declared,
        expect: Expect::Value("true"),
    },
    Case {
        name: CaseName("each_manifest_has_the_number_of_its_file"),
        word: Word::Succeeds,
        input: || listed,
        expect: Expect::Value("[0, 1, 2]"),
    },
    Case {
        name: CaseName("a_manifest_the_run_does_not_list_is_numbered_after_the_files"),
        word: Word::Succeeds,
        input: || unlisted,
        expect: Expect::Value("Some(2)"),
    },
];

fn subject(scenario: Input) -> Value {
    // The answer is leaked: a case compares it with text that lives for the whole run.
    Box::leak(scenario().into_boxed_str())
}

/// Check a single measured call with no matching project names.
fn check(service: &impl LinkStateServicePort) {
    let located = service.located_of(&files(), RepoPathSet::default(), declared());
    assert_eq!(located.packages, declared());
    assert!(located.listed.is_some_and(|names| names.is_empty()));
}
#[test]
fn succeeds() {
    let name = "ryo_rust::domain::link_state::service::LinkStateService.located_of";
    let probe = PointProbe::new(name);
    let service = super::factory::new(probe.worker().at_point(name));
    probe
        .verify_once(|| check(&service))
        .expect("one measured project read");
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
