//! The `dependencies` service's cases, on values alone.

use crate::domain::dependencies::interface::Dependencies as _;
use crate::domain::dependencies::interface::ReadDeclarations as _;
use crate::domain::dependencies::service::DependenciesService;
use ryo_language::{DependencyKind, DependencyOrigin, Optionality};

use super::types::Shared;
use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::paths::types::RepoPath;
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::types::BindingName;
use crate::domain::rust_targets::types::Checkout;
use crate::domain::rust_targets::types::DependencySection;
use crate::domain::rust_targets::types::Inheritance;
use crate::domain::rust_targets::types::Manifest;
use crate::domain::rust_targets::types::PackageName;
use crate::domain::rust_targets::types::Patch;
use crate::domain::rust_targets::types::Platform;
use crate::domain::rust_targets::types::Replacement;
use crate::domain::rust_targets::types::Revision;
use crate::domain::rust_targets::types::Source;
use crate::domain::rust_targets::types::Version;
use crate::domain::rust_targets::types::WorkspaceDependency;
use crate::domain::rust_targets::types::WrittenPath;
use crate::domain::workspaces::fixtures::answering;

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
    let dependencies = DependenciesService::new(crate::fixtures::contract::QuietKit);
    if let Scenario::Externs = scenario {
        return externs();
    }
    if let Scenario::Requirement(written) = scenario {
        let requirement = if written.is_empty() {
            Section::Absent
        } else {
            Section::Present(Version(written.into()))
        };
        return if dependencies.exactness(&requirement) == ryo_language::Flag::Raised {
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
    let found = answering(&[], |looking| {
        crate::declarations(crate::fixtures::contract::QuietKit).declared_of(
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
                    <&str>::from(dependencies.catalog_text(each.inheritance)),
                    <&str>::from(dependencies.replacement_text(&each.replacement)),
                    <&str>::from(dependencies.revision_text(&each.checkout.branch)),
                    <&str>::from(dependencies.revision_text(&each.checkout.tag)),
                    <&str>::from(dependencies.revision_text(&each.checkout.rev)),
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

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Both the current package and its neighbor have a library, but only the neighbor is external.
fn externs() -> Value {
    use super::interface::Batch as _;
    use super::types::Dependency;
    use crate::domain::conditions::types::PlatformCondition;
    use crate::domain::rust_targets::types::{Library, TargetName};
    let source = RepoPath("app/Cargo.toml".into());
    let target = RepoPath("dep/Cargo.toml".into());
    let library = Library {
        root: RepoPath("dep/src/lib.rs".into()),
        name: TargetName("library".into()),
    };
    let libraries = std::collections::BTreeMap::from([
        (source.clone(), library.clone()),
        (target.clone(), library),
    ]);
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
    let mut selected = Vec::new();
    super::types::DependencyBatch::new(RenamedTargets, crate::fixtures::contract::QuietKit)
        .visit_externs(&dependencies, &libraries, |_, _, _, name| {
            selected.push(name.0);
        });
    assert_eq!(selected.join(", "), "library, alternate");
    let mut actual = Vec::new();
    crate::dependency_batch(crate::fixtures::contract::QuietKit).visit_externs(
        &dependencies,
        &libraries,
        |_, _, _, name| {
            actual.push(name.0);
        },
    );
    Box::leak(actual.join(", ").into_boxed_str())
}

/// Use a recognizable spelling for the default dependency condition.
struct AlternateConditions;
impl crate::domain::conditions::interface::Conditions for AlternateConditions {
    fn resolve(
        &self,
        _pending: &mut crate::domain::paths::types::Asked<
            Platform,
            crate::domain::conditions::types::PlatformCondition,
        >,
        _show: impl FnMut(&Platform) -> crate::domain::conditions::types::PlatformCondition,
    ) {
        panic!("declaration reading cannot resolve pending platform requests")
    }

    fn unconditional(&self) -> crate::domain::conditions::types::PlatformCondition {
        crate::domain::conditions::types::PlatformCondition("selected".into())
    }
}

/// Give aliases a spelling independent of the package name.
struct RenamedTargets;
impl crate::domain::rust_targets::interface::RustTargets for RenamedTargets {
    type Batch<I: ryo_language::Instruments, P: crate::domain::paths::interface::Paths> =
        crate::domain::rust_targets::types::TargetBatch<I, P>;
    type Discovery<P: crate::domain::paths::interface::Paths> =
        crate::domain::rust_targets::types::TargetDiscovery<P>;
    fn crate_name(&self, _: &PackageName) -> crate::domain::rust_targets::types::TargetName {
        crate::domain::rust_targets::types::TargetName("alternate".into())
    }
}

/// Verify both dependencies against the inherited path declaration.
fn verify_selection(directory: &RepoPath, manifest: &Manifest, shared: Shared<'_>) {
    let reader = super::types::DeclarationReader::new(
        crate::fixtures::project::RestrictedPaths(
            crate::domain::paths::service::PathsService::new(crate::fixtures::contract::QuietKit),
        ),
        AlternateConditions,
    );
    let found = reader.declared_of(
        directory,
        manifest,
        shared,
        &mut crate::domain::paths::types::Asked::default(),
    );
    assert_eq!(found.len(), 1);
    assert!(found[0].target.is_none());
    assert_eq!(&*found[0].condition.0, "selected");
}
