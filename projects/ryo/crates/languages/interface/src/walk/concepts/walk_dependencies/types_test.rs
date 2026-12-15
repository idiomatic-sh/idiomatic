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

#[test]
fn link_and_document_policies_resolve_the_selected_path() {
    use crate::Targets as _;
    let roles = super::types::BaseRoles {
        links: crate::TargetsService,
        base: crate::author::concepts::targets::service::TargetResolutionService::owned(
            instrumentation::Off,
        ),
    };
    let link = crate::WrittenTarget(crate::NameText::from("next"));
    let file = crate::SourcePath::from("site/index.html");
    assert_eq!(
        String::from(roles.links.resolve_target(file, link)),
        "site/next"
    );
    assert_eq!(
        String::from(roles.base.resolve_target(file, link)),
        "site/next"
    );
}
