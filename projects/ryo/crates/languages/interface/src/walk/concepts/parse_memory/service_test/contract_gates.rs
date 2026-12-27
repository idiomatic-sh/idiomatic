//! Project wanted-gate and render-capability contract tests for `ParseMemoryService`.

use super::{
    BrokenManifestProbe, Count, FillCompleteness, HeapBytes, Off, PerFileSupport,
    ProjectContractError, ProjectError, RenderContractError, RenderSupport, SourcePath,
    SyntaxCompleteness, WalkError,
};
use super::{FakeWalk, ParseMemoryServicePort as _, factory, link_fake};
use crate::author::types::ByteSlice;

#[test]
fn project_wanted_gate_and_render_capability_contracts_check_passing_and_failing_cases() {
    let linked = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: false,
    });
    factory::new(Off, &linked, |_| HeapBytes::from(0_usize))
        .check_project_wanted_gate(
            BrokenManifestProbe::Broken {
                path: SourcePath::from("bad.toml"),
                text: ByteSlice::from(&b"{{{"[..]),
            },
            PerFileSupport::Unsupported,
        )
        .expect("project wanted gate passes on unsupported per-file adapter");
    assert!(matches!(
        factory::new(Off, &linked, |_| HeapBytes::from(0_usize))
            .check_project_wanted_gate(BrokenManifestProbe::None, PerFileSupport::Supported),
        Err(ProjectContractError::PerFileSupportMismatch { .. })
    ));

    factory::new(Off, &linked, |_| HeapBytes::from(0_usize))
        .check_render_capability(
            SourcePath::from("ok.fake"),
            ByteSlice::from(&b"hello"[..]),
            RenderSupport::Unsupported,
        )
        .expect("render capability passes for non-rendering adapter");
    assert!(matches!(
        factory::new(Off, &linked, |_| HeapBytes::from(0_usize)).check_render_capability(
            SourcePath::from("ok.fake"),
            ByteSlice::from(&b"hello"[..]),
            RenderSupport::Supported,
        ),
        Err(RenderContractError::RenderSupportMismatch { .. })
    ));

    let failing_walk = link_fake(FakeWalk {
        instruments: Off,
        syntax: SyntaxCompleteness::Complete,
        fills: FillCompleteness::Complete,
        emit_element: true,
        fail_walk: true,
    });
    assert!(matches!(
        factory::new(Off, &failing_walk, |_| HeapBytes::from(0_usize)).check_render_capability(
            SourcePath::from("ok.fake"),
            ByteSlice::from(&b"hello"[..]),
            RenderSupport::Unsupported,
        ),
        Err(RenderContractError::WalkFailed(WalkError::Library))
    ));

    let project_errors = [
        ProjectContractError::UnsupportedFileRowsDidNotRefuse,
        ProjectContractError::UnrelatedProjectFailed(ProjectError::Unsupported),
        ProjectContractError::UnrelatedProjectParsedManifest {
            refused_count: Count::from(1_usize),
        },
        ProjectContractError::UnrelatedProjectEmittedOutput,
    ];
    for err in project_errors {
        assert_ne!(err.to_string(), "");
        assert!(matches!(
            err,
            ProjectContractError::UnsupportedFileRowsDidNotRefuse
                | ProjectContractError::UnrelatedProjectFailed(_)
                | ProjectContractError::UnrelatedProjectParsedManifest { .. }
                | ProjectContractError::UnrelatedProjectEmittedOutput
        ));
    }

    let render_errors = [
        RenderContractError::NonCanonicalUnsupportedOutcome,
        RenderContractError::RenderProbeFailed(WalkError::Library),
        RenderContractError::NoVisit,
    ];
    for err in render_errors {
        assert_ne!(err.to_string(), "");
        assert!(matches!(
            err,
            RenderContractError::NonCanonicalUnsupportedOutcome
                | RenderContractError::RenderProbeFailed(_)
                | RenderContractError::NoVisit
        ));
    }
}
