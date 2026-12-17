//! Restored unit tests for `BuildersService` properties, implied nodes, and diagnostics.
use super::interface::Builders as _;
use super::service;
use super::service::{BuildersService, TableBuilderService};
use crate::author::concepts::decoded;
use crate::author::concepts::decoded::interface::DecodedServicePort as _;
use crate::author::concepts::decoded::types::DecodedText;
use crate::author::concepts::diagnostics::constants::UNSPECIFIED_CODE;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service::{
    ElementReadsService, has_incomplete_syntax, origin_at, source_order,
};
use crate::author::concepts::element_reads::types::{Elements, SourceOrder};
use crate::author::concepts::names::interface::NamesServicePort as _;
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::service_test::completion::fixtures;
use crate::author::service_test::completion::fixtures::LeafLog;
use crate::author::types::ByteSlice;
use instrumentation::Off;
use ryo_relations::row_writer::types::ReportText;
use ryo_table::table::types::{Count, NameText, Offset, Position};
use ryo_tree::tree_read::types::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, ElementOrigin, KindBits, PropertyId,
    TreeImpact,
};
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
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let mut builder =
        BuildersService.table_builder(&mut elements, &mut symbols, ByteSlice::from(&b"x"[..]));
    BuildersService.enter_node(&mut builder, KindBits::from(1_u16), Offset::from(0_u32));
    let () = BuildersService
        .node_property_fmt(
            &mut builder,
            PropertyId::from(2_u16),
            format_args!("{}:{}", 17_u8, 23_u8),
        )
        .expect("formatting into memory should succeed");
    assert_eq!(
        BuildersService.node_property_fmt(
            &mut builder,
            PropertyId::from(2_u16),
            format_args!("{RefusingScalar}"),
        ),
        Err(std::fmt::Error),
        "refusing formatter should return fmt::Error"
    );
    let () = BuildersService
        .node_property_fmt(
            &mut builder,
            PropertyId::from(3_u16),
            format_args!("{}", 42_u8),
        )
        .expect("subsequent formatting should reuse storage");
    BuildersService.leave_node(&mut builder, Offset::from(1_u32));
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
        <&[u8]>::from(elements.inner().engine.decoded_text.as_slice()),
        b"17:2342",
        "rolled-back bytes must not remain in retained storage"
    );
}

#[test]
fn implied_nodes_keep_properties_without_claiming_bytes() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let source = ByteSlice::from(&b"<p>&amp;"[..]);
    let mut builder = BuildersService.table_builder(&mut elements, &mut symbols, source);
    BuildersService.enter_node(&mut builder, KindBits::from(1_u16), Offset::from(0_u32));
    service::enter_implied_node(&mut builder, KindBits::from(2_u16));
    BuildersService.node_property(
        &mut builder,
        PropertyId::from(2_u16),
        NameText::from("markup"),
    );
    BuildersService.node_property(
        &mut builder,
        PropertyId::from(0_u16),
        NameText::from("decoded &"),
    );
    BuildersService.leave_node(&mut builder, Offset::from(8_u32));
    BuildersService.token(
        &mut builder,
        KindBits::from(3_u16),
        Offset::from(0_u32),
        Offset::from(3_u32),
    );
    BuildersService.token(
        &mut builder,
        KindBits::from(3_u16),
        Offset::from(3_u32),
        Offset::from(8_u32),
    );
    BuildersService.leave_node(&mut builder, Offset::from(8_u32));
    fixtures::intern_decoded(&mut elements, &mut symbols, source);

    assert_eq!(
        ElementReadsService.start_at(&elements, Position::from(1_u32)),
        ryo_table::table::types::ByteSpan::NO_SPAN.start,
        "implied node keeps ryo_table::table::types::ByteSpan::NO_SPAN start"
    );
    assert_eq!(
        ElementReadsService.end_at(&elements, Position::from(1_u32)),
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
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off
        )
        .text_of(
            &symbols,
            source,
            ElementReadsService.text_at(&elements, Position::from(1_u32)),
        ),
        SymbolText::Text(NameText::from("decoded &")),
        "decoded node value is interned as symbol"
    );
    assert_eq!(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off
        )
        .text_of(
            &symbols,
            source,
            ElementReadsService.text_at(&elements, Position::from(2_u32)),
        ),
        SymbolText::Text(NameText::from("<p>")),
        "token text stays intact"
    );
    assert_eq!(
        ElementReadsService.positions(&elements).count(),
        4_usize,
        "four elements exist in preorder"
    );
}

#[test]
fn diagnostics_retain_metadata_and_reset_between_sources() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let mut builder =
        BuildersService.table_builder(&mut elements, &mut symbols, ByteSlice::from(&b"x"[..]));
    BuildersService.diagnose(
        &mut builder,
        ReportText::from("old provider"),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    service::diagnose_with_metadata(
        &mut builder,
        DiagnosticMetadata {
            phase: DiagnosticPhase::Validation,
            impact: TreeImpact::Preserved,
            code: DiagnosticCode::from("fixture.semantic"),
        },
        ReportText::from("complete tree"),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    let before: Vec<_> = ElementReadsService.diagnostics(&elements).collect();
    assert_eq!(before.len(), 2_usize, "two diagnostics should be retained");
    assert_eq!(
        before.first().map(|entry| entry.metadata),
        Some(DiagnosticMetadata {
            phase: DiagnosticPhase::Parse,
            impact: TreeImpact::Incomplete,
            code: UNSPECIFIED_CODE,
        }),
        "untyped diagnose uses conservative parse defaults"
    );
    assert_eq!(
        before.get(1).map(|entry| entry.metadata),
        Some(DiagnosticMetadata {
            phase: DiagnosticPhase::Validation,
            impact: TreeImpact::Preserved,
            code: DiagnosticCode::from("fixture.semantic"),
        }),
        "metadata diagnostic preserves explicit phase, impact, and code"
    );
    assert_eq!(
        has_incomplete_syntax(&elements),
        SyntaxCompleteness::Incomplete,
        "incomplete diagnostic marks syntax incomplete"
    );

    let (mut next_symbols, next_source) = (Symbols::default(), ByteSlice::from(&b"valid"[..]));
    let _next_builder =
        BuildersService.table_builder(&mut elements, &mut next_symbols, next_source);
    assert_eq!(
        has_incomplete_syntax(&elements),
        SyntaxCompleteness::Complete,
        "rebuilding table clears prior syntax incompleteness"
    );
    assert_eq!(
        ElementReadsService.diagnostic_count(&elements),
        Count::from(0_usize),
        "rebuilding table resets diagnostic count"
    );
    assert!(
        ElementReadsService.diagnostics(&elements).next().is_none(),
        "rebuilding table clears diagnostics"
    );

    let mut validation_builder =
        BuildersService.table_builder(&mut elements, &mut next_symbols, next_source);
    service::diagnose_with_metadata(
        &mut validation_builder,
        DiagnosticMetadata {
            phase: DiagnosticPhase::Validation,
            impact: TreeImpact::Preserved,
            code: DiagnosticCode::from("fixture.validation"),
        },
        ReportText::from("still complete"),
        Offset::from(0_u32),
        Offset::from(5_u32),
    );
    assert_eq!(
        has_incomplete_syntax(&elements),
        SyntaxCompleteness::Complete,
        "preserved validation diagnostic keeps syntax complete"
    );
    assert_eq!(
        ElementReadsService.diagnostic_count(&elements),
        Count::from(1_usize),
        "one validation diagnostic is counted"
    );
    let first = ElementReadsService.diagnostics(&elements).next();
    assert_eq!(
        first.map(|entry| entry.metadata),
        Some(DiagnosticMetadata {
            phase: DiagnosticPhase::Validation,
            impact: TreeImpact::Preserved,
            code: DiagnosticCode::from("fixture.validation"),
        }),
        "validation diagnostic metadata matches"
    );
}

#[test]
fn reopening_a_dirty_table_keeps_only_the_new_source_and_its_first_symbol() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let old = ByteSlice::from(&b"old"[..]);
    let source = ByteSlice::from(&b"new"[..]);
    let start = Offset::from(0_u32);
    let end = Offset::from(3_u32);
    let mut dirty = BuildersService.table_builder(&mut elements, &mut symbols, old);
    BuildersService.enter_node(&mut dirty, KindBits::from(2_u16), start);
    BuildersService.token(&mut dirty, KindBits::from(3_u16), start, end);
    BuildersService.diagnose(&mut dirty, ReportText::from("old error"), start, end);
    let kit = LeafLog::default();
    let mut fresh =
        TableBuilderService::new(&kit).table_builder(&mut elements, &mut symbols, source);
    BuildersService.token(&mut fresh, KindBits::from(7_u16), start, end);
    assert_eq!(
        ElementReadsService.positions(&elements).count(),
        1,
        "old open node and token cleared"
    );
    assert_eq!(
        usize::from(ElementReadsService.diagnostic_count(&elements)),
        0,
        "old diagnostics cleared"
    );
    assert_eq!(
        usize::from(
            crate::author::concepts::names::factory::new(
                crate::author::concepts::symbol_table::factory::new(
                    crate::author::service_test::terms::new(Off),
                    Off
                ),
                Off
            )
            .name_count(&symbols)
        ),
        1,
        "old symbols cleared"
    );
    let at = Position::from(0_u32);
    assert_eq!(
        ElementReadsService.kind_at(&elements, at),
        KindBits::from(7_u16),
        "new kind"
    );
    assert_eq!(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off
        )
        .text_of(&symbols, source, ElementReadsService.text_at(&elements, at)),
        SymbolText::Text(NameText::from("new")),
        "new spelling"
    );
    assert_eq!(
        *kit.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner),
        [instrumentation::PointName::from(
            "ryo_language::author::concepts::builders::service::TableBuilderService.table_builder"
        )],
        "one table initialization through the requesting worker"
    );
}
