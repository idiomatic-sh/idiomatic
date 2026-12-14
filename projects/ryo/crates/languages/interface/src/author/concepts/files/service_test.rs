//! Unit tests for `FilesService::primary_role_from_manifests`.

use super::interface::FilesServicePort;
use crate::author::types::{ManifestName, PrimaryFileRole, SourcePath};

#[test]
fn a_file_named_for_a_manifest_in_a_directory_is_configuration() {
    check(&super::factory::new(instrumentation::Off));
}

/// Every classifier must match a complete basename at any depth.
fn check(classifier: &impl FilesServicePort) {
    let manifests = [ManifestName::from("manifest.cfg")];
    assert_eq!(
        classifier.primary_role_from_manifests(
            SourcePath::from("pkg/member/manifest.cfg"),
            manifests.into_iter(),
        ),
        PrimaryFileRole::Configuration,
        "matching basename in subdirectory is Configuration"
    );
}

#[test]
fn a_file_named_for_no_manifest_is_source() {
    let manifests = [ManifestName::from("manifest.cfg")];
    assert_eq!(
        super::factory::new(instrumentation::Off).primary_role_from_manifests(
            SourcePath::from("pkg/member/code.src"),
            manifests.into_iter(),
        ),
        PrimaryFileRole::Source,
        "non-matching basename is Source"
    );
}

#[test]
fn a_language_without_manifests_reads_every_file_as_source() {
    assert_eq!(
        super::factory::new(instrumentation::Off)
            .primary_role_from_manifests(SourcePath::from("manifest.cfg"), core::iter::empty(),),
        PrimaryFileRole::Source,
        "empty manifest list classifies every file as Source"
    );
}

#[test]
fn a_matching_suffix_is_not_a_manifest_basename() {
    let classifier = super::factory::new(instrumentation::Off);
    assert_eq!(
        classifier.primary_role_from_manifests(
            SourcePath::from("pkg/NotCargo.toml"),
            [ManifestName::from("Cargo.toml")].into_iter(),
        ),
        PrimaryFileRole::Source,
        "a suffix is not an exact basename match"
    );
}
