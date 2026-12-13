//! The `targets` service's cases, on repositories held in memory.

use crate::cases::{Case, CaseName, Expect, Word, run};
use crate::domain::paths::service::PathsService;
use crate::domain::paths::types::RepoPath;
use crate::domain::paths::types::Section;
use crate::domain::rust_targets::interface::DiscoverTargets as _;
use crate::domain::rust_targets::types::Build;
use crate::domain::rust_targets::types::Discovery;
use crate::domain::rust_targets::types::LibrarySection;
use crate::domain::rust_targets::types::Manifest;
use crate::domain::rust_targets::types::PackageName;
use crate::domain::rust_targets::types::PackageSection;
use crate::domain::rust_targets::types::TargetDiscovery;
use crate::domain::rust_targets::types::TargetName;
use crate::domain::rust_targets::types::TargetSection;
use crate::domain::rust_targets::types::WrittenPath;
use crate::domain::workspaces::fixtures::answering;

/// What a row of the cases does: the files of the package and the manifest it has.
#[derive(Clone, Copy)]
enum Scenario {
    /// Normalize target roots against the retained repository files, keeping even packages without roots.
    Retained,
    /// A library, a main file, a binary found, an example and a test, all by their place.
    Found,
    /// A nested package with redundant separators and unrelated files in the repository root.
    Nested,
    /// An invalid explicit library path must not trigger implicit library discovery.
    EscapingLibrary,
    /// A binary declared with a path, the tests left out and the build script named.
    Declared,
    /// A library declared where it is not found.
    DeclaredLibrary,
    /// A library path with `./` and `..` normalizes cleanly, while climbing above root is rejected.
    NormalizedLibraryPath,
}

/// What a row of the cases does.
type Input = Scenario;
/// The source files, in order.
type Value = &'static str;
type Failure = ();

fn package(name: &str) -> PackageSection {
    PackageSection {
        name: PackageName(name.into()),
        autolib: Discovery::Automatic,
        autobins: Discovery::Automatic,
        autoexamples: Discovery::Automatic,
        autotests: Discovery::Automatic,
        autobenches: Discovery::Automatic,
        ..PackageSection::default()
    }
}

fn library(path: &str) -> Section<LibrarySection> {
    Section::Present(LibrarySection {
        path: Section::Present(WrittenPath(path.into())),
        name: Section::Absent,
    })
}

fn subject(scenario: Input) -> Value {
    let (directory, files, manifest, package) = match scenario {
        Scenario::Retained => return retained(),
        Scenario::Found => (
            "",
            vec![
                "src/lib.rs",
                "src/main.rs",
                "src/bin/extra.rs",
                "src/bin/dir/main.rs",
                "examples/demo.rs",
                "tests/it.rs",
                "build.rs",
            ],
            Manifest::default(),
            package("p"),
        ),
        Scenario::Nested => (
            "nested//",
            vec!["lib.rs", "main.rs", "src/main.rs", "nested/src/lib.rs"],
            Manifest::default(),
            package("nested"),
        ),
        Scenario::EscapingLibrary => (
            "",
            vec!["src/lib.rs", "src/main.rs"],
            Manifest {
                lib: library("../outside.rs"),
                ..Manifest::default()
            },
            package("p"),
        ),
        Scenario::Declared => (
            "",
            vec![
                "src/lib.rs",
                "tests/it.rs",
                "gen.rs",
                "tools/tool.rs",
                "src/bin/extra.rs",
            ],
            Manifest {
                bins: vec![TargetSection {
                    name: Section::Present(TargetName("tool".into())),
                    path: Section::Present(WrittenPath("tools/tool.rs".into())),
                }],
                ..Manifest::default()
            },
            PackageSection {
                autotests: Discovery::Declared,
                build: Build::At(WrittenPath("gen.rs".into())),
                ..package("p")
            },
        ),
        Scenario::DeclaredLibrary => (
            "",
            vec!["lib/mine.rs"],
            Manifest {
                lib: library("./lib/mine.rs"),
                ..Manifest::default()
            },
            package("p"),
        ),
        Scenario::NormalizedLibraryPath => (
            "",
            vec!["src/lib.rs"],
            Manifest {
                lib: library("src/./nested/../lib.rs"),
                bins: vec![TargetSection {
                    name: Section::Present(TargetName("escape".into())),
                    path: Section::Present(WrittenPath("../../outside.rs".into())),
                }],
                ..Manifest::default()
            },
            package("p"),
        ),
    };
    let held: &'static [(&'static str, &'static str)] = Box::leak(
        files
            .into_iter()
            .map(|path| (path, ""))
            .collect::<Vec<_>>()
            .into_boxed_slice(),
    );
    let found = answering(held, |looking| {
        TargetDiscovery::new(PathsService::new(crate::fixtures::contract::QuietKit)).targets_of(
            &RepoPath(directory.into()),
            &manifest,
            &package,
            &mut looking.directories,
        )
    });
    // The answer is leaked: a case compares it with text that lives for the whole run.
    Box::leak(
        found
            .into_iter()
            .map(|path| path.0)
            .collect::<Vec<_>>()
            .join(" ")
            .into_boxed_str(),
    )
}

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("visit_only_present_normalized_targets_under_manifests"),
        word: Word::Succeeds,
        input: || Scenario::Retained,
        expect: Expect::Value("app=app/src/lib.rs;empty="),
    },
    Case {
        name: CaseName("implicit_targets_use_the_normalized_package_source_directory"),
        word: Word::Succeeds,
        input: || Scenario::Nested,
        expect: Expect::Value("nested/src/lib.rs"),
    },
    Case {
        name: CaseName("an_escaping_library_path_does_not_fall_back_to_the_implicit_library"),
        word: Word::Succeeds,
        input: || Scenario::EscapingLibrary,
        expect: Expect::Value("src/main.rs"),
    },
    Case {
        name: CaseName("targets_are_found_by_their_place"),
        word: Word::Succeeds,
        input: || Scenario::Found,
        expect: Expect::Value(
            "build.rs examples/demo.rs src/bin/dir/main.rs src/bin/extra.rs src/lib.rs src/main.rs tests/it.rs",
        ),
    },
    Case {
        name: CaseName("targets_are_declared_by_name_and_left_out_by_the_flags"),
        word: Word::Succeeds,
        input: || Scenario::Declared,
        expect: Expect::Value("gen.rs src/bin/extra.rs src/lib.rs tools/tool.rs"),
    },
    Case {
        name: CaseName("a_library_is_where_it_is_declared_to_be"),
        word: Word::Succeeds,
        input: || Scenario::DeclaredLibrary,
        expect: Expect::Value("lib/mine.rs"),
    },
    Case {
        name: CaseName("target_paths_normalize_dots_and_drop_paths_climbing_above_root"),
        word: Word::Succeeds,
        input: || Scenario::NormalizedLibraryPath,
        expect: Expect::Value("src/lib.rs"),
    },
];

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}

/// Omit missing files, absent manifests and paths that escape the repository.
fn retained() -> Value {
    use super::interface::Batch as _;
    use crate::fixtures::project::RestrictedPaths;
    let path = |name: &str| RepoPath(name.into());
    let files = [
        "app/Cargo.toml",
        "app/src/lib.rs",
        "empty/Cargo.toml",
        "other/src/main.rs",
    ]
    .map(path)
    .into_iter()
    .collect();
    let roots = std::collections::BTreeMap::from([
        (
            path("app"),
            [
                "app/./src/lib.rs",
                "app/src/missing.rs",
                "../other/src/main.rs",
            ]
            .map(path)
            .into_iter()
            .collect(),
        ),
        (
            path("other"),
            [path("other/src/main.rs")].into_iter().collect(),
        ),
    ]);
    let mut visited = Vec::new();
    super::types::TargetBatch::new(
        RestrictedPaths(PathsService::new(crate::fixtures::contract::QuietKit)),
        crate::fixtures::contract::QuietKit,
    )
    .visit_roots(&files, &roots, |directory, targets| {
        assert_eq!(targets, Vec::<RepoPath>::new());
        visited.push(directory);
    });
    assert_eq!(visited, [path("app"), path("empty")]);
    let explicit = Manifest {
        lib: library("explicit.rs"),
        ..Manifest::default()
    };
    let app = path("app");
    let package = package("app");
    let mut entries = crate::domain::paths::types::Asked::default();
    assert_eq!(
        TargetDiscovery::new(PathsService::new(crate::fixtures::contract::QuietKit)).library_of(
            &app,
            &explicit,
            &package,
            &mut entries
        ),
        Some(path("app/explicit.rs"))
    );
    assert_eq!(
        TargetDiscovery::new(RestrictedPaths(PathsService::new(
            crate::fixtures::contract::QuietKit
        )))
        .library_of(&app, &explicit, &package, &mut entries),
        None
    );
    let mut actual = Vec::new();
    crate::target_batch(crate::fixtures::contract::QuietKit).visit_roots(
        &files,
        &roots,
        |directory, roots| {
            let names = roots
                .into_iter()
                .map(|root| root.0)
                .collect::<Vec<_>>()
                .join(",");
            actual.push(format!("{}={names}", directory.0));
        },
    );
    Box::leak(actual.join(";").into_boxed_str())
}
