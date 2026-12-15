//! The exact diagnostic of a `go.mod` the tool refuses, for the project in `manifests/invalid-module/`.
use super::contract;
use super::contract::{ManifestDiagnosticExpectedRow, ManifestExpected};

/// The rows every manifest relation must give for the project in `manifests/invalid-module/`: the one diagnostic of the refused `go.mod`.
pub(super) fn expected() -> ManifestExpected {
    ManifestExpected::of("invalid-module").rows(&[ManifestDiagnosticExpectedRow {
        file: contract::file("go.mod"),
        span: contract::span((1, 1), (1, 1)),
        location_kind: contract::name("file-origin"),
        phase: contract::name("parse"),
        schema: contract::name("go-module"),
        code: contract::name("invalid-go-mod"),
        message: contract::name("line 3: the `require (` block is not closed"),
    }])
}
