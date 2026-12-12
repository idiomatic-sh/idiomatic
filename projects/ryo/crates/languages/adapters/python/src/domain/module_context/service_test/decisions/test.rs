//! Pure module decisions preserve marker boundaries and Given isolation.

use super::fixtures::{
    disk_requests_every_marker_then_retains_initializer_component,
    disk_stops_at_repository_root_when_root_has_init_py,
    dotted_nonpackage_directory_does_not_create_module_context,
    given_knows_nested_packages_but_never_an_unnamed_root_package,
    given_partial_inventory_returns_unknown_for_unlisted_marker,
    paths_above_root_remain_real_relative_dependencies,
    raw_basenames_and_directory_components_are_not_filename_stems,
    root_basename_preserves_contiguous_boundary_and_namespace_prefix,
    standalone_is_complete_empty_and_pyi_is_not_a_marker,
    the_filesystem_root_is_joined_without_a_doubled_separator,
    verbatim_markers_are_joined_with_the_native_separator,
};
use crate::cases::{Case, CaseName, Expect, Word, run};

/// Which scenario a row runs.
#[derive(Clone, Copy, Debug)]
enum Scenario {
    /// The `disk_requests_every_marker_then_retains_initializer_component` scenario.
    DiskRequestsEveryMarkerThenRetainsInitializerComponent,
    /// The `standalone_is_complete_empty_and_pyi_is_not_a_marker` scenario.
    StandaloneIsCompleteEmptyAndPyiIsNotAMarker,
    /// The `given_knows_nested_packages_but_never_an_unnamed_root_package` scenario.
    GivenKnowsNestedPackagesButNeverAnUnnamedRootPackage,
    /// The `paths_above_root_remain_real_relative_dependencies` scenario.
    PathsAboveRootRemainRealRelativeDependencies,
    /// The `raw_basenames_and_directory_components_are_not_filename_stems` scenario.
    RawBasenamesAndDirectoryComponentsAreNotFilenameStems,
    /// The `dotted_nonpackage_directory_does_not_create_module_context` scenario.
    DottedNonpackageDirectoryDoesNotCreateModuleContext,
    /// The `root_basename_preserves_contiguous_boundary_and_namespace_prefix` scenario.
    RootBasenamePreservesContiguousBoundaryAndNamespacePrefix,
    /// The `the_filesystem_root_is_joined_without_a_doubled_separator` scenario.
    TheFilesystemRootIsJoinedWithoutADoubledSeparator,
    /// The `verbatim_markers_are_joined_with_the_native_separator` scenario.
    VerbatimMarkersAreJoinedWithTheNativeSeparator,
    /// Disk mode stops at repository root when `<root>/__init__.py` exists.
    DiskStopsAtRepositoryRootWhenRootHasInitPy,
    /// Given mode with `Partial` inventory returns `Unknown` when marker is unlisted.
    GivenPartialInventoryReturnsUnknownForUnlistedMarker,
}
/// What a row is given.
type Input = Scenario;
/// What the scenario observed, each check in order, joined by `|`.
type Value = &'static str;
/// A scenario is never refused.
type Failure = ();

/// The rows of this group's cases.
const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("disk_requests_every_marker_then_retains_initializer_component"),
        word: Word::Succeeds,
        input: || Scenario::DiskRequestsEveryMarkerThenRetainsInitializerComponent,
        expect: Expect::Value(
            "Need(\"/boundary/pkg/sub/__init__.py\")|Need(\"/boundary/__init__.py\")|Known(Some(PackageModule { path: ModuleDottedPath(\"pkg.sub.__init__\"), package_root_name: PackageRootName(\"pkg\") }))",
        ),
    },
    Case {
        name: CaseName("standalone_is_complete_empty_and_pyi_is_not_a_marker"),
        word: Word::Succeeds,
        input: || Scenario::StandaloneIsCompleteEmptyAndPyiIsNotAMarker,
        expect: Expect::Value("Known(None)|Known(None)"),
    },
    Case {
        name: CaseName("given_knows_nested_packages_but_never_an_unnamed_root_package"),
        word: Word::Succeeds,
        input: || Scenario::GivenKnowsNestedPackagesButNeverAnUnnamedRootPackage,
        expect: Expect::Value(
            "Known(None)|Known(Some(PackageModule { path: ModuleDottedPath(\"pkg.mod\"), package_root_name: PackageRootName(\"pkg\") }))|Unknown",
        ),
    },
    Case {
        name: CaseName("paths_above_root_remain_real_relative_dependencies"),
        word: Word::Succeeds,
        input: || Scenario::PathsAboveRootRemainRealRelativeDependencies,
        expect: Expect::Value("Some(\"../__init__.py\")"),
    },
    Case {
        name: CaseName("raw_basenames_and_directory_components_are_not_filename_stems"),
        word: Word::Succeeds,
        input: || Scenario::RawBasenamesAndDirectoryComponentsAreNotFilenameStems,
        expect: Expect::Value(
            "Some(Basenames { module: NameText(\"mod.with.dot\"), package: NameText(\"nested.name\") })|Known(Some(PackageModule { path: ModuleDottedPath(\"pkg.with.dot.nested.name.mod.with.dot\"), package_root_name: PackageRootName(\"pkg.with.dot\") }))|Some(Basenames { module: NameText(\"__init__\"), package: NameText(\"pkg.with.dot\") })|None",
        ),
    },
    Case {
        name: CaseName("dotted_nonpackage_directory_does_not_create_module_context"),
        word: Word::Succeeds,
        input: || Scenario::DottedNonpackageDirectoryDoesNotCreateModuleContext,
        expect: Expect::Value("Known(None)|Known(None)"),
    },
    Case {
        name: CaseName("root_basename_preserves_contiguous_boundary_and_namespace_prefix"),
        word: Word::Succeeds,
        input: || Scenario::RootBasenamePreservesContiguousBoundaryAndNamespacePrefix,
        expect: Expect::Value(
            "\"pkg.root\"|true|true|\"pkg.root\"|true|true|\"pkg.root\"|true|true|\"pkg.root\"|true|true",
        ),
    },
    Case {
        name: CaseName("the_filesystem_root_is_joined_without_a_doubled_separator"),
        word: Word::Succeeds,
        input: || Scenario::TheFilesystemRootIsJoinedWithoutADoubledSeparator,
        expect: Expect::Value("Need(\"/__init__.py\")"),
    },
    Case {
        name: CaseName("verbatim_markers_are_joined_with_the_native_separator"),
        word: Word::Succeeds,
        input: || Scenario::VerbatimMarkersAreJoinedWithTheNativeSeparator,
        expect: Expect::Value("marker_is_native_join=true|marker_is_native_join=true"),
    },
    Case {
        name: CaseName("disk_stops_at_repository_root_when_root_has_init_py"),
        word: Word::Succeeds,
        input: || Scenario::DiskStopsAtRepositoryRootWhenRootHasInitPy,
        expect: Expect::Value("disk:Unknown"),
    },
    Case {
        name: CaseName("given_partial_inventory_returns_unknown_for_unlisted_marker"),
        word: Word::Succeeds,
        input: || Scenario::GivenPartialInventoryReturnsUnknownForUnlistedMarker,
        expect: Expect::Value("partial:Unknown"),
    },
];

/// Runs the scenario the row names.
fn subject(given: Input) -> &'static str {
    let observed = match given {
        Scenario::DiskRequestsEveryMarkerThenRetainsInitializerComponent => {
            disk_requests_every_marker_then_retains_initializer_component()
        }
        Scenario::StandaloneIsCompleteEmptyAndPyiIsNotAMarker => {
            standalone_is_complete_empty_and_pyi_is_not_a_marker()
        }
        Scenario::GivenKnowsNestedPackagesButNeverAnUnnamedRootPackage => {
            given_knows_nested_packages_but_never_an_unnamed_root_package()
        }
        Scenario::PathsAboveRootRemainRealRelativeDependencies => {
            paths_above_root_remain_real_relative_dependencies()
        }
        Scenario::RawBasenamesAndDirectoryComponentsAreNotFilenameStems => {
            raw_basenames_and_directory_components_are_not_filename_stems()
        }
        Scenario::DottedNonpackageDirectoryDoesNotCreateModuleContext => {
            dotted_nonpackage_directory_does_not_create_module_context()
        }
        Scenario::RootBasenamePreservesContiguousBoundaryAndNamespacePrefix => {
            root_basename_preserves_contiguous_boundary_and_namespace_prefix()
        }
        Scenario::TheFilesystemRootIsJoinedWithoutADoubledSeparator => {
            the_filesystem_root_is_joined_without_a_doubled_separator()
        }
        Scenario::VerbatimMarkersAreJoinedWithTheNativeSeparator => {
            verbatim_markers_are_joined_with_the_native_separator()
        }
        Scenario::DiskStopsAtRepositoryRootWhenRootHasInitPy => {
            disk_stops_at_repository_root_when_root_has_init_py()
        }
        Scenario::GivenPartialInventoryReturnsUnknownForUnlistedMarker => {
            given_partial_inventory_returns_unknown_for_unlisted_marker()
        }
    };
    Box::leak(observed.into_boxed_str())
}

#[test]
fn succeeds() {
    run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
