//! The exact diagnostic of a `Cargo.toml` the reader refuses, for the project in `manifests/invalid-manifest/`.
use super::super::contract;
use super::super::contract::{ManifestDiagnosticExpectedRow, ManifestExpected};

/// The rows every manifest relation must give for the project in `manifests/invalid-manifest/`: the one diagnostic of the refused
/// `Cargo.toml`.
pub(super) fn expected() -> ManifestExpected {
    ManifestExpected::of("invalid-manifest").rows(&[ManifestDiagnosticExpectedRow {
        file: contract::file("Cargo.toml"),
        span: contract::span((1, 1), (1, 1)),
        location_kind: contract::name("file-origin"),
        phase: contract::name("parse"),
        schema: contract::name("cargo-manifest"),
        code: contract::name("unreadable-manifest"),
        message: contract::name("unclosed table, expected `]`"),
    }])
}
