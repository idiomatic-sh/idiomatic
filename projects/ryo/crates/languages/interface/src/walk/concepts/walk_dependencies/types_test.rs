//! Verify that typed text policies keep each caller-selected capability.
use super::types::{TextRoles, WalkSelection};
use crate::Trees as _;

#[test]
fn standalone_input_preserves_its_recorder() {
    let selected = WalkSelection::from(instrumentation::Off);
    let WalkSelection {
        instruments,
        project: (),
        worker: (),
    } = selected;
    let inputs = TextRoles {
        dictionaries: crate::testing::dictionaries::factory::new(instruments),
        lookup: crate::testing::trees::factory::new(instruments),
        cells: crate::CellsService,
        source: crate::SourceTextService::owned(instruments),
        diagnostics: crate::DiagnosticRowsService::new(
            instruments,
            crate::testing::dictionaries::factory::new(instruments),
        ),
        relations: super::types::TargetRoles {
            targets: crate::TargetsService,
            unknown_symbol: |reason| crate::Terms::unknown_symbol(&crate::TermsService, reason),
        },
    };
    let text = inputs
        .source
        .readable_text(crate::ByteSlice::from(b"word\xff".as_slice()));
    assert_eq!(<&str>::from(text.0), "word");
}
