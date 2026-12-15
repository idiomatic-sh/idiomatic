//! Verify that typed text policies keep each caller-selected capability.
use super::types::{TextRoles, WalkSelection};
use crate::Trees as _;
use instrumentation::recording::Recorder;

#[test]
fn standalone_input_preserves_its_recorder() {
    let recorder = Recorder::default();
    let selected = WalkSelection::from(recorder.clone());
    let WalkSelection {
        instruments,
        project: (),
        worker: (),
    } = selected;
    let inputs = TextRoles {
        dictionaries: crate::testing::dictionaries::factory::new(instruments.clone()),
        lookup: crate::testing::trees::factory::new(instruments.clone()),
        cells: crate::CellsService,
        source: crate::SourceTextService::owned(instruments.clone()),
        diagnostics: crate::DiagnosticRowsService::new(
            instruments.clone(),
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
    let snapshot = recorder.snapshot().expect("closed prefix point");
    let point = &snapshot.threads[&std::thread::current().id()].points["language.source.prefix"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.counts["bytes"], 5);
}

#[test]
fn link_and_document_policies_resolve_the_selected_path() {
    use crate::Targets as _;
    let recorder = Recorder::default();
    let calls = || {
        recorder.snapshot().expect("closed target resolution").threads.values()
            .filter_map(|thread| thread.points.get("ryo_language::author::concepts::targets::service::TargetResolutionService.resolve_target"))
            .map(|point| point.calls)
            .sum::<u64>()
    };
    let roles = super::types::BaseRoles {
        links: crate::TargetsService,
        base: crate::author::concepts::targets::service::TargetResolutionService::owned(
            recorder.clone(),
        ),
    };
    let link = crate::WrittenTarget(crate::NameText::from("next"));
    let file = crate::SourcePath::from("site/index.html");
    assert_eq!(
        String::from(roles.links.resolve_target(file, link)),
        "site/next"
    );
    assert_eq!(calls(), 0);
    assert_eq!(
        String::from(roles.base.resolve_target(file, link)),
        "site/next"
    );
    assert_eq!(calls(), 1);
}

#[test]
fn flow_reparse_uses_the_valid_utf8_prefix() {
    let roles = super::types::FlowRoles {
        keys: crate::KeysService,
        flow_source: crate::LosslessTreesService,
    };
    let input = crate::ByteSlice::from(b"word\xff".as_slice());
    assert_eq!(
        roles.flow_source.readable_text(input).0,
        crate::NameText::from("word")
    );
}

#[test]
fn expansion_names_start_with_an_empty_symbol_table() {
    use crate::Names as _;
    use crate::ProjectInputsServicePort as _;
    let roles = super::types::ExpansionRoles {
        elements: crate::ElementReadsService,
        decoded: crate::DecodedService,
        symbols: crate::SymbolTableService,
        names: crate::NamesService,
        builders: crate::BuildersService,
        expansion_marks: crate::ExpansionMarksService,
        shapes: crate::ShapesService,
        index: crate::factory::new(instrumentation::Off).shapes(),
    };
    assert_eq!(
        roles.names.name_count(&crate::Symbols::default()),
        crate::Count::from(0_usize)
    );
}
