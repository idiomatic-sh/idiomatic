//! Verify that typed text policies keep each caller-selected capability.
use super::types::{BaseRoles, ExpansionRoles, FlowRoles, TargetRoles, TextRoles, WalkSelection};
use crate::{
    BuildersService, ByteSlice, CellsService, DiagnosticRowsService, ElementReadsService,
    ExpansionMarksService, LosslessTreesService, NameText, Names as _,
    ProjectInputsServicePort as _, SourcePath, SourceTextService, Targets as _, Terms,
    TermsService, Trees as _, WrittenTarget,
};
use instrumentation::Off;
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
        cells: CellsService,
        source: SourceTextService::owned(instruments.clone()),
        diagnostics: DiagnosticRowsService::new(
            instruments.clone(),
            crate::testing::dictionaries::factory::new(instruments),
        ),
        relations: TargetRoles {
            targets: crate::author::concepts::targets::factory::new(Off),
            unknown_symbol: |reason| Terms::unknown_symbol(&TermsService, reason),
        },
    };
    let text = inputs
        .source
        .readable_text(ByteSlice::from(b"word\xff".as_slice()));
    assert_eq!(<&str>::from(text.0), "word");
    let snapshot = recorder.snapshot().expect("closed prefix point");
    let point = &snapshot.threads[&std::thread::current().id()].points["language.source.prefix"];
    assert_eq!(point.calls, 1);
    assert_eq!(point.counts["bytes"], 5);
}

#[test]
fn link_and_document_policies_resolve_the_selected_path() {
    let recorder = Recorder::default();
    let calls = || {
        recorder.snapshot().expect("closed target resolution").threads.values()
            .filter_map(|thread| thread.points.get("ryo_language::author::concepts::targets::service::TargetsService.resolve_target"))
            .map(|point| point.calls)
            .sum::<u64>()
    };
    let roles = BaseRoles {
        links: crate::author::concepts::targets::factory::new(Off),
        base: crate::author::concepts::targets::factory::new(recorder.clone()),
    };
    let link = WrittenTarget(NameText::from("next"));
    let file = SourcePath::from("site/index.html");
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
    let roles = FlowRoles {
        keys: crate::author::concepts::keys::factory::new(Off),
        flow_source: LosslessTreesService,
        decoded: crate::factory::new(Off).decoded(),
    };
    let input = ByteSlice::from(b"word\xff".as_slice());
    assert_eq!(
        roles.flow_source.readable_text(input).0,
        NameText::from("word")
    );
}

#[test]
fn expansion_names_start_with_an_empty_symbol_table() {
    let roles = ExpansionRoles {
        elements: ElementReadsService,
        decoded: crate::factory::new(Off).decoded(),
        symbols: crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off,
        ),
        names: crate::author::concepts::names::factory::new(
            crate::author::concepts::symbol_table::factory::new(
                crate::author::service_test::terms::new(Off),
                Off,
            ),
            Off,
        ),
        builders: BuildersService,
        expansion_marks: ExpansionMarksService,
        shapes: crate::factory::new(Off).shapes(),
        index: crate::factory::new(Off).shapes(),
    };
    assert_eq!(
        roles.names.name_count(&crate::Symbols::default()),
        crate::Count::from(0_usize)
    );
}
