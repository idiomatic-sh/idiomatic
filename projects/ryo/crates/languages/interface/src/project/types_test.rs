//! Verify that typed text policies keep each caller-selected capability.
use super::types::{
    BaseRoles, ExpansionRoles, FlowRoles, ReaderRoles, TargetRoles, TextRoles, WalkSelection,
};
use crate::author::concepts::flow::interface::FlowServicePort as _;
use crate::author::concepts::names::interface::NamesServicePort as _;
use crate::author::concepts::source_trees::interface::SourceTreesServicePort as _;
use crate::author::concepts::targets::interface::TargetsServicePort as _;
use crate::author::concepts::targets::types::WrittenTarget;
use crate::author::types::{ByteSlice, SourcePath};
use crate::author::types_test::author_fixture;
use crate::walk::concepts::syntax_stream::schema::FlowEdge;

use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_relations::terms::interface::TermsServicePort as Terms;
use ryo_table::table::types::NameText;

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
        dictionaries: crate::author::types_test::fixture_symbols::new(instruments.clone()),
        lookup: crate::author::types_test::fixture_trees::new(instruments.clone()),
        cells: ryo_relations::cells::factory::new(Off),
        source: crate::author::concepts::source_trees::factory::new(
            instruments.clone(),
            author_fixture::writer(Off),
            |_, _, _| {},
        ),
        diagnostics: crate::author::concepts::diagnostics::factory::new(
            instruments.clone(),
            crate::author::types_test::fixture_symbols::new(instruments),
            ryo_relations::cells::factory::new(Off),
        ),
        relations: TargetRoles {
            targets: crate::author::concepts::targets::factory::new(Off),
            unknown_symbol: |reason| {
                Terms::unknown_symbol(&crate::author::types_test::fixture_terms::new(Off), reason)
            },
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
        terms: crate::author::types_test::fixture_terms::new(Off),
        flow_words: crate::author::concepts::flow::factory::new(Off),
        keys: crate::author::concepts::keys::factory::new(Off),
        flow_source: crate::author::concepts::source_trees::factory::new(
            Off,
            author_fixture::writer(Off),
            |_, _, _| {},
        ),
        decoded: crate::author::types_test::fixture_inputs::decoded(Off),
    };
    assert_eq!(
        <&str>::from(roles.flow_words.flow_edge_word(FlowEdge::Control)),
        "control"
    );
    let input = ByteSlice::from(b"word\xff".as_slice());
    assert_eq!(
        roles.flow_source.readable_text(input).0,
        NameText::from("word")
    );
}

#[test]
fn expansion_names_start_with_an_empty_symbol_table() {
    let roles = ExpansionRoles {
        elements: author_fixture::reads(),
        decoded: crate::author::types_test::fixture_inputs::decoded(Off),
        symbols: author_fixture::table(),
        names: author_fixture::names(),
        builders: author_fixture::writer(Off),
        expansion_marks: author_fixture::marks(Off),
        shapes: crate::author::types_test::fixture_inputs::shapes(Off),
        index: crate::author::types_test::fixture_inputs::shapes(Off),
    };
    assert_eq!(
        roles
            .names
            .name_count(&crate::author::concepts::symbol_table::types::Symbols::default()),
        ryo_table::table::types::Count::from(0_usize)
    );
}

#[test]
fn relation_reader_keeps_the_selected_vocabulary_and_filter() {
    let reader = ReaderRoles {
        terms: "symbol catalog",
        selector: "same file",
    };
    let bound = reader.clone();
    assert_eq!(bound.terms, "symbol catalog");
    assert_eq!(bound.selector, "same file");
}
