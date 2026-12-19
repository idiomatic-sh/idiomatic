//! Unit tests for the `manifests` domain service.
use super::interface::ManifestsServicePort;
use crate::cases;
use crate::cases::{Case, CaseName, Expect, Word};
use crate::fixtures::contract::QuietKit;
use ryo_language::author::concepts::files::interface::FilesServicePort;
use ryo_language::author::types::ManifestName;
use ryo_language::author::types::PrimaryFileRole;
use ryo_language::author::types::SourcePath;

/// Treat even Cargo manifests as source to prove the caller chooses classification.
struct SourceOnly;

impl FilesServicePort for SourceOnly {
    fn primary_role_from_manifests(
        &self,
        path: SourcePath<'_>,
        names: impl Iterator<Item = ManifestName>,
    ) -> PrimaryFileRole {
        assert_eq!(<&str>::from(path), "packages/app/Cargo.toml");
        assert!(names.map(<&str>::from).eq(["Cargo.toml"]));
        PrimaryFileRole::Source
    }
}

/// Repository path supplied to the Rust classifier.
type Input = &'static str;
/// Classification returned by the caller's file reader.
type Value = PrimaryFileRole;
/// File role classification is infallible.
type Failure = ();

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("cargo_manifest_at_root_is_configuration"),
        word: Word::Succeeds,
        input: || "Cargo.toml",
        expect: Expect::Value(PrimaryFileRole::Configuration),
    },
    Case {
        name: CaseName("manifest_suffix_is_not_a_manifest"),
        word: Word::Succeeds,
        input: || "src/NotCargo.toml",
        expect: Expect::Value(PrimaryFileRole::Source),
    },
];

/// Rust owns the names and delegates classification of a nested manifest.
fn check(service: &impl ManifestsServicePort, expected: PrimaryFileRole) {
    assert_eq!(service.names(), &[ManifestName::literal(b"Cargo.toml")]);
    assert_eq!(
        service.primary_role(SourcePath::from("packages/app/Cargo.toml")),
        expected
    );
}

fn subject(path: Input) -> Value {
    let files = ryo_language::author::concepts::files::factory::new(QuietKit);
    super::factory::new(QuietKit, files).primary_role(SourcePath::from(path))
}

#[test]
fn succeeds() {
    let files = ryo_language::author::concepts::files::factory::new(QuietKit);
    check(
        &super::factory::new(QuietKit, files),
        PrimaryFileRole::Configuration,
    );
    check(
        &super::factory::new(QuietKit, SourceOnly),
        PrimaryFileRole::Source,
    );
    cases::run(CASES, Word::Succeeds, |input| Ok(subject(input)));
}
