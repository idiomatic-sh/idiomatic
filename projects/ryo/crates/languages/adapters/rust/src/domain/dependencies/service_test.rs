//! The `dependencies` service's cases, on values alone.
use super::interface::BatchServicePort as _;
use super::interface::ReadDeclarationsServicePort as _;
use super::types::{Dependency, PackageLibraries, Shared};
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::conditions::interface::ConditionsServicePort as Conditions;
use crate::domain::conditions::types::{PendingPlatforms, PlatformCondition};
use crate::domain::dependencies::interface::DependenciesServicePort;
use crate::domain::paths::types::{Asked, RepoPath, Section};
use crate::domain::rust_targets::interface::CrateNamesServicePort as RustTargets;
use crate::domain::rust_targets::types::{
    BindingName, Checkout, DependencySection, Inheritance, Library, Manifest, PackageName, Patch,
    Platform, Replacement, Revision, Source, TargetName, Version, WorkspaceDependency, WrittenPath,
};
use crate::domain::workspaces::fixtures;
use crate::fixtures::contract::QuietKit;
use crate::fixtures::project::RestrictedPaths;
use ryo_language::DependencyKind;
use ryo_language::DependencyOrigin;
use ryo_language::Flag;
use ryo_language::Optionality;
use std::collections::BTreeMap;

/// What a row of the cases does.
#[derive(Clone, Copy)]
enum Scenario {
    /// Local bindings with and without renames, alongside absent, missing-library and self targets.
    Externs,
    /// A dependency by path, renamed, optional, for a platform.
    ByPath,
    /// A dependency that takes its path from the workspace, under another name.
    Inherited,
    /// A dependency by version alone.
    ByVersion,
    /// A dependency by version that the root manifest patches to a directory, for its source.
    Patched,
    /// A dependency by version that the root's `[patch]` takes from a git repository.
    PatchedFromGit,
    /// A version requirement as a manifest writes it, empty for none: whether it admits one version only.
    Requirement(&'static str),
}

/// What a row of the cases does.
type Input = Scenario;
/// The dependencies, shown.
type Value = &'static str;
type Failure = ();

fn dependency(key: &str) -> DependencySection {
    DependencySection {
        key: BindingName(key.into()),
        kind: DependencyKind::Normal,
        platform: Section::Absent,
        version: Section::Absent,
        path: Section::Absent,
        package: Section::Absent,
        source: Source("crates-io".into()),
        origin: DependencyOrigin::Registry,
        optional: Optionality::Required,
        workspace: Inheritance::Own,
        checkout: Checkout::default(),
    }
}

/// Builds the shared workspace dependency and patch fixtures used by `subject`.
fn shared_fixtures() -> ([WorkspaceDependency; 1], [Patch; 3]) {
    let workspace = [WorkspaceDependency {
        key: BindingName("shared".into()),
        version: Section::Absent,
        path: Section::Present(WrittenPath("shared".into())),
        package: Section::Present(PackageName("shared-real".into())),
        source: Source("crates-io".into()),
        origin: DependencyOrigin::Path,
        checkout: Checkout {
            tag: Section::Present(Revision("v1.0.0".into())),
            ..Checkout::default()
        },
    }];
    let patches = [
        Patch {
            source: Source("https://github.com/serde-rs/serde".into()),
            package: PackageName("serde".into()),
            replacement: Replacement::Directory(WrittenPath("vendor/serde".into())),
        },
        Patch {
            source: Source("crates-io".into()),
            package: PackageName("patched".into()),
            replacement: Replacement::Directory(WrittenPath("vendor/patched".into())),
        },
        Patch {
            source: Source("crates-io".into()),
            package: PackageName("fromgit".into()),
            replacement: Replacement::Repository(Source("https://example.com/fromgit".into())),
        },
    ];
    (workspace, patches)
}

/// Evaluates one dependency scenario.
fn subject(scenario: Input) -> Value {
    if let Scenario::Externs = scenario {
        return externs();
    }
    if let Scenario::Requirement(written) = scenario {
        let requirement = if written.is_empty() {
            Section::Absent
        } else {
            Section::Present(Version(written.into()))
        };
        return if Flag::from(&requirement) == Flag::Raised {
            "exact"
        } else {
            "a range"
        };
    }
    let directory = RepoPath("app".into());
    let root = RepoPath(Box::default());
    let (workspace, patches) = shared_fixtures();
    let manifest = Manifest {
        dependencies: vec![match scenario {
            Scenario::ByPath => DependencySection {
                kind: DependencyKind::Dev,
                platform: Section::Present(Platform("cfg( unix )".into())),
                path: Section::Present(WrittenPath("../helper".into())),
                origin: DependencyOrigin::Path,
                optional: Optionality::Optional,
                ..dependency("helper")
            },
            Scenario::Inherited => DependencySection {
                kind: DependencyKind::Build,
                workspace: Inheritance::Workspace,
                ..dependency("shared")
            },
            Scenario::ByVersion => DependencySection {
                version: Section::Present(Version("1".into())),
                ..dependency("serde")
            },
            Scenario::PatchedFromGit => DependencySection {
                version: Section::Present(Version("1".into())),
                ..dependency("fromgit")
            },
            Scenario::Externs | Scenario::Patched | Scenario::Requirement(_) => DependencySection {
                version: Section::Present(Version("1".into())),
                ..dependency("patched")
            },
        }],
        ..Manifest::default()
    };
    if matches!(scenario, Scenario::Inherited) {
        verify_selection(
            &directory,
            &manifest,
            Shared {
                directory: &root,
                dependencies: &workspace,
                patches: &patches,
            },
        );
    }
    let found = fixtures::answering(&[], |looking| {
        crate::factory::declarations(QuietKit).declared_of(
            &directory,
            &manifest,
            Shared {
                directory: &root,
                dependencies: &workspace,
                patches: &patches,
            },
            &mut looking.platforms,
        )
    });
    Box::leak(
        found
            .into_iter()
            .map(|each| {
                format!(
                    "{} {:?} as {} of {} {:?} [{}] {} [{}] <{}> @{},{},{}",
                    each.target.as_ref().map_or("", |target| &*target.0),
                    each.origin,
                    each.binding,
                    each.package,
                    each.kind,
                    each.condition,
                    (each.optional == Optionality::Optional),
                    <&str>::from(ryo_language::NameText::from(each.inheritance)),
                    <&str>::from(ryo_language::NameText::from(&each.replacement)),
                    <&str>::from(ryo_language::NameText::from(&each.checkout.branch)),
                    <&str>::from(ryo_language::NameText::from(&each.checkout.tag)),
                    <&str>::from(ryo_language::NameText::from(&each.checkout.rev)),
                )
            })
            .collect::<Vec<_>>()
            .join(", ")
            .into_boxed_str(),
    )
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("externs_skip_absent_self_and_missing_library_and_keep_aliases_in_order"),
        word: Word::Succeeds,
        input: || Scenario::Externs,
        expect: Expect::Value("library, renamed_crate"),
    },
    Case {
        name: CaseName(
            "a_dependency_by_path_names_the_manifest_its_kind_its_platform_and_its_optionality",
        ),
        word: Word::Succeeds,
        input: || Scenario::ByPath,
        expect: Expect::Value(
            "helper/Cargo.toml Path as helper of helper Dev [cfg(unix)] true [] <> @,,",
        ),
    },
    Case {
        name: CaseName(
            "a_dependency_from_the_workspace_takes_its_path_package_and_revision_from_it_and_says_so",
        ),
        word: Word::Succeeds,
        input: || Scenario::Inherited,
        expect: Expect::Value(
            "shared/Cargo.toml Path as shared of shared-real Build [] false [workspace = true] <> @,v1.0.0,",
        ),
    },
    Case {
        name: CaseName("a_dependency_by_version_alone_is_from_a_registry_and_names_no_directory"),
        word: Word::Succeeds,
        input: || Scenario::ByVersion,
        expect: Expect::Value(" Registry as serde of serde Normal [] false [] <> @,,"),
    },
    Case {
        name: CaseName(
            "a_dependency_by_version_the_root_patches_for_its_source_names_the_patch_directory_as_its_target_and_replacement",
        ),
        word: Word::Succeeds,
        input: || Scenario::Patched,
        expect: Expect::Value(
            "vendor/patched/Cargo.toml Registry as patched of patched Normal [] false [] <vendor/patched> @,,",
        ),
    },
    Case {
        name: CaseName(
            "a_dependency_the_root_patches_from_a_git_repository_names_its_url_as_replacement_and_no_directory",
        ),
        word: Word::Succeeds,
        input: || Scenario::PatchedFromGit,
        expect: Expect::Value(
            " Registry as fromgit of fromgit Normal [] false [] <https://example.com/fromgit> @,,",
        ),
    },
    Case {
        name: CaseName("an_equals_with_a_whole_version_is_exact"),
        word: Word::Succeeds,
        input: || Scenario::Requirement("=1.2.3"),
        expect: Expect::Value("exact"),
    },
    Case {
        name: CaseName("an_equals_with_a_pre_release_among_other_comparators_is_exact"),
        word: Word::Succeeds,
        input: || Scenario::Requirement(">=1, = 1.2.3-rc.1"),
        expect: Expect::Value("exact"),
    },
    Case {
        name: CaseName("a_bare_version_is_a_caret_range"),
        word: Word::Succeeds,
        input: || Scenario::Requirement("1.2.3"),
        expect: Expect::Value("a range"),
    },
    Case {
        name: CaseName("an_equals_with_a_partial_version_admits_its_patches"),
        word: Word::Succeeds,
        input: || Scenario::Requirement("=1.2"),
        expect: Expect::Value("a range"),
    },
    Case {
        name: CaseName("a_minimum_is_a_range"),
        word: Word::Succeeds,
        input: || Scenario::Requirement(">=1.2.3"),
        expect: Expect::Value("a range"),
    },
    Case {
        name: CaseName("no_requirement_is_not_exact"),
        word: Word::Succeeds,
        input: || Scenario::Requirement(""),
        expect: Expect::Value("a range"),
    },
];

fn check(service: &impl DependenciesServicePort) {
    let directory = RepoPath("root".into());
    let declarations = service.declared_of(
        &directory,
        &Manifest::default(),
        Shared {
            directory: &directory,
            dependencies: &[],
            patches: &[],
        },
        &mut Asked::default(),
    );
    assert_eq!(declarations.len(), 0);
}

#[test]
fn succeeds() {
    let service = crate::factory::declarations(QuietKit);
    check(&service);
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Both the current package and its neighbor have a library, but only the neighbor is external.
fn externs() -> Value {
    let source = RepoPath("app/Cargo.toml".into());
    let target = RepoPath("dep/Cargo.toml".into());
    let library = Library {
        root: RepoPath("dep/src/lib.rs".into()),
        name: TargetName("library".into()),
    };
    let libraries = PackageLibraries(BTreeMap::from([
        (source.clone(), library.clone()),
        (target.clone(), library),
    ]));
    let local = Dependency {
        source: source.clone(),
        target: Some(target),
        origin: DependencyOrigin::Path,
        binding: BindingName("dep".into()),
        package: PackageName("dep".into()),
        kind: DependencyKind::Normal,
        condition: PlatformCondition(Box::default()),
        optional: Optionality::Required,
        requirement: Section::Absent,
        checkout: Checkout::default(),
        inheritance: Inheritance::Own,
        replacement: Section::Absent,
    };
    let dependencies = [
        Dependency {
            target: None,
            ..local.clone()
        },
        Dependency {
            target: Some(source),
            ..local.clone()
        },
        local.clone(),
        Dependency {
            target: Some(RepoPath("bin/Cargo.toml".into())),
            ..local.clone()
        },
        Dependency {
            binding: BindingName("renamed-crate".into()),
            ..local
        },
    ];
    let reader = super::factory::new(
        crate::domain::paths::factory::new(QuietKit),
        AlternateConditions,
        RenamedTargets,
        QuietKit,
    );
    let selected = reader.visit_externs(&dependencies, &libraries);
    let directory = RepoPath("app".into());
    let selected = &selected.by_package[&directory];
    assert_eq!(selected.len(), 2);
    assert!(selected.keys().any(|name| &*name.0 == "alternate"));
    assert!(selected.keys().any(|name| &*name.0 == "library"));
    let actual =
        crate::factory::dependency_batch(QuietKit).visit_externs(&dependencies, &libraries);
    let actual: Vec<_> = actual.by_package[&directory]
        .keys()
        .map(|name| &*name.0)
        .collect();
    Box::leak(actual.join(", ").into_boxed_str())
}

/// Use a recognizable spelling for the default dependency condition.
struct AlternateConditions;
impl Conditions for AlternateConditions {
    fn pending(&self, asked: &mut Asked<Platform, PlatformCondition>) -> PendingPlatforms {
        PendingPlatforms(std::mem::take(&mut asked.wanted))
    }
    fn unconditional(&self) -> PlatformCondition {
        PlatformCondition("selected".into())
    }
}

/// Give aliases a spelling independent of the package name.
struct RenamedTargets;
impl RustTargets for RenamedTargets {
    fn crate_name(&self, _: &PackageName) -> TargetName {
        TargetName("alternate".into())
    }
}

/// Verify both dependencies against the inherited path declaration.
fn verify_selection(directory: &RepoPath, manifest: &Manifest, shared: Shared<'_>) {
    let reader = super::factory::new(
        RestrictedPaths(crate::domain::paths::factory::new(QuietKit)),
        AlternateConditions,
        RenamedTargets,
        QuietKit,
    );
    let found = reader.declared_of(directory, manifest, shared, &mut Asked::default());
    assert_eq!(found.len(), 1);
    assert!(found[0].target.is_none());
    assert_eq!(&*found[0].condition.0, "selected");
}
