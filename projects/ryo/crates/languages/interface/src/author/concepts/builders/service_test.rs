//! Restored unit tests for `BuildersService` properties, implied nodes, and diagnostics.
use super::interface::BuildersServicePort;
use super::service;
use crate::author::concepts::diagnostics::types::Diagnostics;
use crate::author::concepts::element_reads::types::RegionSource;
use crate::author::types_test::author_fixture;
use crate::walk::concepts::syntax_stream::schema::FlowEdge;

use crate::author::concepts::decoded;
use crate::author::concepts::decoded::interface::DecodedServicePort as _;
use crate::author::concepts::decoded::types::DecodedText;
use crate::author::concepts::diagnostics::constants::UNSPECIFIED_CODE;
use crate::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use crate::author::concepts::element_reads::service_test::{
    has_incomplete_syntax, origin_at, source_order, syntax_acceptance,
};
use crate::author::concepts::element_reads::types::{
    BuilderEngine, DecodedRetention, Numbers, TableBuilder, TableWriting,
};
use crate::author::concepts::element_reads::types::{Elements, SourceOrder};
use crate::author::concepts::flow::types::{
    BlockNumber, EdgeOrdinal, FlowBlockFact, FlowEdgeFact, FlowGraph, FlowMemberFact, FlowStepFact,
    FlowStepKind, StepOrdinal,
};
use crate::author::concepts::names::interface::NamesServicePort as _;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::service_test::completion::fixtures;
use crate::author::service_test::completion::fixtures::LeafLog;
use crate::author::types::ByteSlice;
use crate::author::types::SyntaxCompleteness;
use instrumentation::Off;
use ryo_relations::cells::types::Flag;
use ryo_relations::row_writer::types::ReportText;
use ryo_table::table::types::{Count, NameText, Offset, Position};
use ryo_tree::tree_read::types::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, ElementOrigin, KindBits, PropertyId,
    TreeImpact,
};
use ryo_tree::tree_read::types::{Extent, SyntaxAcceptance};
use std::fmt::{Display, Error as FmtError, Formatter, Result as FmtResult};

/// Test formatter that writes partial text then returns `fmt::Error`.
struct RefusingScalar;

impl Display for RefusingScalar {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str("must roll back")?;
        Err(FmtError)
    }
}

#[test]
fn failed_scalar_formatter_preserves_old_property_and_retained_bytes() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let mut builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(&b"x"[..]),
    );
    author_fixture::writer(Off).enter_node(
        &mut builder,
        KindBits::from(1_u16),
        Offset::from(0_u32),
    );
    let () = author_fixture::writer(Off)
        .node_property_fmt(
            &mut builder,
            PropertyId::from(2_u16),
            format_args!("{}:{}", 17_u8, 23_u8),
        )
        .expect("formatting into memory should succeed");
    assert_eq!(
        author_fixture::writer(Off).node_property_fmt(
            &mut builder,
            PropertyId::from(2_u16),
            format_args!("{RefusingScalar}"),
        ),
        Err(std::fmt::Error),
        "refusing formatter should return fmt::Error"
    );
    let () = author_fixture::writer(Off)
        .node_property_fmt(
            &mut builder,
            PropertyId::from(3_u16),
            format_args!("{}", 42_u8),
        )
        .expect("subsequent formatting should reuse storage");
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(1_u32));
    assert_eq!(
        decoded::factory::new(Off).property_at(
            &elements,
            Position::from(0_u32),
            PropertyId::from(2_u16)
        ),
        DecodedText::Text(NameText::from("17:23")),
        "previous property value must survive rollback"
    );
    assert_eq!(
        decoded::factory::new(Off).property_at(
            &elements,
            Position::from(0_u32),
            PropertyId::from(3_u16)
        ),
        DecodedText::Text(NameText::from("42")),
        "later property value must be recorded"
    );
    assert_eq!(
        elements.0.engine.decoded_text.as_ref(),
        b"17:2342",
        "rolled-back bytes must not remain in retained storage"
    );
}

#[test]
fn implied_nodes_keep_properties_without_claiming_bytes() {
    check(&author_fixture::writer(Off));
}
fn check(subject: &impl BuildersServicePort) {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let source = ByteSlice::from(&b"<p>&amp;"[..]);
    let mut builder = subject.table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        source,
    );
    subject.enter_node(&mut builder, KindBits::from(1_u16), Offset::from(0_u32));
    service::enter_implied_node(&mut builder, KindBits::from(2_u16));
    subject.node_property(
        &mut builder,
        PropertyId::from(2_u16),
        NameText::from("markup"),
    );
    subject.node_property(
        &mut builder,
        PropertyId::from(0_u16),
        NameText::from("decoded &"),
    );
    subject.leave_node(&mut builder, Offset::from(8_u32));
    subject.token(
        &mut builder,
        KindBits::from(3_u16),
        Offset::from(0_u32),
        Offset::from(3_u32),
    );
    subject.token(
        &mut builder,
        KindBits::from(3_u16),
        Offset::from(3_u32),
        Offset::from(8_u32),
    );
    subject.leave_node(&mut builder, Offset::from(8_u32));
    assert_eq!(
        elements.0.size.values,
        [3_u32, 0, 0, 0].map(Extent::from),
        "the root covers the implied child and both physical tokens",
    );
    fixtures::intern_decoded(&mut elements, &mut symbols, source);

    assert_eq!(
        author_fixture::reads().start_at(&elements, Position::from(1_u32)),
        ryo_table::table::types::ByteSpan::NO_SPAN.start,
        "implied node keeps ryo_table::table::types::ByteSpan::NO_SPAN start"
    );
    assert_eq!(
        author_fixture::reads().end_at(&elements, Position::from(1_u32)),
        ryo_table::table::types::ByteSpan::NO_SPAN.end,
        "implied node keeps ryo_table::table::types::ByteSpan::NO_SPAN end"
    );
    assert_eq!(
        origin_at(&elements, Position::from(1_u32)),
        ElementOrigin::Implied,
        "implied node reports Implied origin"
    );
    assert_eq!(
        source_order(&elements),
        SourceOrder::Reordered,
        "implied ryo_table::table::types::ByteSpan::NO_SPAN marks source order reordered"
    );
    assert_eq!(
        decoded::factory::new(Off).property_at(
            &elements,
            Position::from(1_u32),
            PropertyId::from(2_u16)
        ),
        DecodedText::Text(NameText::from("markup")),
        "scalar property is preserved on implied node"
    );
    assert_eq!(
        author_fixture::table().text_of(
            &symbols,
            source,
            author_fixture::reads().text_at(&elements, Position::from(1_u32)),
        ),
        SymbolText::Text(NameText::from("decoded &")),
        "decoded node value is interned as symbol"
    );
    assert_eq!(
        author_fixture::table().text_of(
            &symbols,
            source,
            author_fixture::reads().text_at(&elements, Position::from(2_u32)),
        ),
        SymbolText::Text(NameText::from("<p>")),
        "token text stays intact"
    );
    assert_eq!(
        author_fixture::reads().positions(&elements).count(),
        4_usize,
        "four elements exist in preorder"
    );
}

#[test]
fn diagnostics_retain_metadata_and_reset_between_sources() {
    use crate::author::concepts::element_reads::types::TableStorage;
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let writer = author_fixture::writer(Off);
    let mut builder = writer.table_builder(
        TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(&b"x"[..]),
    );
    writer.diagnose(
        &mut builder,
        ReportText::from("old provider"),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    let sem_meta = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: DiagnosticCode::from("fixture.semantic"),
    };
    service::diagnose_with_metadata(
        &mut builder,
        sem_meta,
        ReportText::from("complete tree"),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    let before: Vec<_> = author_fixture::reads().diagnostics(&elements).collect();
    assert_eq!(before.len(), 2_usize, "two diagnostics should be retained");
    assert_eq!(
        before.first().map(|entry| entry.metadata),
        Some(DiagnosticMetadata {
            phase: DiagnosticPhase::Parse,
            impact: TreeImpact::Incomplete,
            code: UNSPECIFIED_CODE,
        }),
    );
    assert_eq!(before.get(1).map(|entry| entry.metadata), Some(sem_meta));
    assert_eq!(
        has_incomplete_syntax(&elements),
        SyntaxCompleteness::Incomplete,
    );

    let (mut next_symbols, next_source) = (Symbols::empty(), ByteSlice::from(&b"valid"[..]));
    let _next_builder = author_fixture::writer(Off).table_builder(
        TableStorage {
            elements: &mut elements,
            symbols: &mut next_symbols,
        },
        next_source,
    );
    assert_eq!(
        has_incomplete_syntax(&elements),
        SyntaxCompleteness::Complete
    );
    assert_eq!(
        author_fixture::reads().diagnostic_count(&elements),
        Count::from(0_usize)
    );
    assert!(
        author_fixture::reads()
            .diagnostics(&elements)
            .next()
            .is_none()
    );

    let mut validation_builder = author_fixture::writer(Off).table_builder(
        TableStorage {
            elements: &mut elements,
            symbols: &mut next_symbols,
        },
        next_source,
    );
    let val_meta = DiagnosticMetadata {
        phase: DiagnosticPhase::Validation,
        impact: TreeImpact::Preserved,
        code: DiagnosticCode::from("fixture.validation"),
    };
    service::diagnose_with_metadata(
        &mut validation_builder,
        val_meta,
        ReportText::from("still complete"),
        Offset::from(0_u32),
        Offset::from(5_u32),
    );
    assert_eq!(
        has_incomplete_syntax(&elements),
        SyntaxCompleteness::Complete
    );
    assert_eq!(
        author_fixture::reads().diagnostic_count(&elements),
        Count::from(1_usize)
    );
    let first = author_fixture::reads().diagnostics(&elements).next();
    assert_eq!(first.map(|entry| entry.metadata), Some(val_meta));
}

#[test]
fn reopening_a_dirty_table_keeps_only_the_new_source_and_its_first_symbol() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let old = ByteSlice::from(&b"old"[..]);
    let source = ByteSlice::from(&b"new"[..]);
    let start = Offset::from(0_u32);
    let end = Offset::from(3_u32);
    let mut dirty = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        old,
    );
    author_fixture::writer(Off).enter_node(&mut dirty, KindBits::from(2_u16), start);
    author_fixture::writer(Off).token(&mut dirty, KindBits::from(3_u16), start, end);
    author_fixture::writer(Off).diagnose(&mut dirty, ReportText::from("old error"), start, end);
    let kit = LeafLog::default();
    let mut fresh = author_fixture::writer(kit.clone()).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        source,
    );
    author_fixture::writer(Off).token(&mut fresh, KindBits::from(7_u16), start, end);
    assert_eq!(
        author_fixture::reads().positions(&elements).count(),
        1,
        "old open node and token cleared"
    );
    assert_eq!(
        usize::from(author_fixture::reads().diagnostic_count(&elements)),
        0,
        "old diagnostics cleared"
    );
    assert_eq!(
        usize::from(author_fixture::names().name_count(&symbols)),
        1,
        "old symbols cleared"
    );
    let at = Position::from(0_u32);
    assert_eq!(
        author_fixture::reads().kind_at(&elements, at),
        KindBits::from(7_u16),
        "new kind"
    );
    assert_eq!(
        author_fixture::table().text_of(
            &symbols,
            source,
            author_fixture::reads().text_at(&elements, at)
        ),
        SymbolText::Text(NameText::from("new")),
        "new spelling"
    );
    assert_eq!(
        *kit.0
            .read()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        [instrumentation::PointName::from(
            "ryo_language::author::concepts::builders::service::BuildersService.table_builder"
        )],
        "one table initialization through the requesting worker"
    );
}
#[test]
fn a_cleared_graph_writes_no_row() {
    let graph = FlowGraph {
        blocks: vec![FlowBlockFact {
            reachable: Flag::Raised,
            live: Flag::Raised,
            implicit_return: Flag::Lowered,
        }],
        edges: vec![FlowEdgeFact {
            source: BlockNumber::from(0_u32),
            target: BlockNumber::from(0_u32),
            kind: FlowEdge::Exception,
            ordinal: EdgeOrdinal::from(0_u32),
        }],
        steps: vec![FlowStepFact {
            block: BlockNumber::from(0_u32),
            ordinal: StepOrdinal::from(0_u32),
            kind: FlowStepKind::Statement,
            node: Position::from(1_u32),
        }],
        members: vec![FlowMemberFact {
            node: Position::from(1_u32),
            block: BlockNumber::from(0_u32),
        }],
    };
    let mut elements = Elements::empty();
    elements.0.engine.flow = graph;
    author_fixture::writer(Off).clear_elements(&mut elements);
    let cleared = &elements.0.engine.flow;
    assert_eq!(
        cleared.blocks.len() + cleared.edges.len() + cleared.steps.len() + cleared.members.len(),
        0_usize,
        "clearing empties every flow vector"
    );
}
pub(crate) fn set_number<T>(column: &mut Numbers<T>, at: Position, value: T) {
    service::write_fixture(column, at, value);
}

/// Opens a discarding builder that ignores all writes for parser-cost tests.
#[cfg(test)]
pub(crate) fn discarding_builder<'a>(
    elements: &'a mut Elements,
    symbols: &'a mut Symbols,
    source: ByteSlice<'a>,
) -> TableBuilder<'a> {
    TableBuilder(BuilderEngine {
        keep_decoded: DecodedRetention::Keep,
        elements,
        symbols,
        source,
        logical_source: RegionSource::File,
        writing: TableWriting::Discards,
    })
}

/// Records the parser's syntax acceptance verdict on the underlying table.
#[cfg(test)]
pub(crate) fn set_syntax_acceptance(builder: &mut TableBuilder<'_>, acceptance: SyntaxAcceptance) {
    builder.0.elements.0.engine.syntax_acceptance = acceptance;
}
#[test]
fn syntax_acceptance_is_separate_and_resets_conservatively() {
    let mut elements = Elements::empty();
    assert_eq!(
        syntax_acceptance(&elements),
        SyntaxAcceptance::Undetermined,
        "fresh table defaults to Undetermined"
    );
    let mut symbols = Symbols::empty();
    {
        let mut builder = author_fixture::writer(Off).table_builder(
            crate::author::concepts::element_reads::types::TableStorage {
                elements: &mut elements,
                symbols: &mut symbols,
            },
            ByteSlice::from(&b"x"[..]),
        );
        set_syntax_acceptance(&mut builder, SyntaxAcceptance::Rejected);
    }
    assert_eq!(
        syntax_acceptance(&elements),
        SyntaxAcceptance::Rejected,
        "explicit acceptance verdict is retained"
    );
    author_fixture::writer(Off).clear_elements(&mut elements);
    assert_eq!(
        syntax_acceptance(&elements),
        SyntaxAcceptance::Undetermined,
        "clearing resets acceptance to Undetermined"
    );
}

#[test]
fn a_foreign_position_read_returns_default_and_write_is_ignored() {
    let mut elements = Elements::empty();
    set_number(
        &mut elements.0.size,
        Position::from(3_u32),
        Extent::from(1_u32),
    );
    assert_eq!(
        elements.0.size.values.len(),
        0,
        "foreign position write leaves empty table untouched"
    );
    assert_eq!(
        author_fixture::reads().kind_at(&elements, Position::from(3_u32)),
        KindBits::ZERO,
        "foreign position kind returns default"
    );
}

pub(crate) fn clear_reports(found: &mut Diagnostics) {
    service::clear_reports(found);
}
pub(crate) fn record_report(
    found: &mut Diagnostics,
    metadata: DiagnosticMetadata,
    message: ReportText<'_>,
    start: Offset,
    end: Offset,
) {
    service::record_report(found, metadata, message, start, end);
}
