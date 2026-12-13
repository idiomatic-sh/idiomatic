//! Restored unit tests for `BuildersService` properties, implied nodes, and diagnostics.

use super::interface::Builders as _;
use super::service::{BuildersService, diagnose_with_metadata, enter_implied_node};
use crate::author::concepts::decoded::interface::Decoded as _;
use crate::author::concepts::decoded::service::DecodedService;
use crate::author::concepts::decoded::types::DecodedText;
use crate::author::concepts::diagnostics::constants::UNSPECIFIED_CODE;
use crate::author::concepts::diagnostics::types::SyntaxCompleteness;
use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service::{
    ElementReadsService, has_incomplete_syntax, origin_at, source_order,
};
use crate::author::concepts::element_reads::types::TableBuilder;
use crate::author::concepts::element_reads::types::{Elements, SourceOrder};
use crate::author::concepts::symbol_table::interface::SymbolTable as _;
use crate::author::concepts::symbol_table::service::SymbolTableService;
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::service_test::completion::fixtures::intern_decoded;
use crate::author::types::ByteSlice;
use crate::{FileTreeFactory, FileTrees as _};
use ryo_relations::ReportText;
use ryo_table::{Count, NO_SPAN, NameText, Offset, Position};
use ryo_tree::tree_write::service::{finished, writer};
use ryo_tree::{
    DiagnosticCode, DiagnosticMetadata, DiagnosticPhase, ElementOrigin, KindBits, PropertyId,
    TreeImpact,
};
use ryo_tree::{FileTree, TreeText, TreeWrite as _};

/// Test formatter that writes partial text then returns `fmt::Error`.
struct RefusingScalar;

impl std::fmt::Display for RefusingScalar {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("must roll back")?;
        Err(std::fmt::Error)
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
        DecodedService.property_at(&elements, Position::from(0_u32), PropertyId::from(2_u16)),
        DecodedText::Text(NameText::from("17:23")),
        "previous property value must survive rollback"
    );
    assert_eq!(
        DecodedService.property_at(&elements, Position::from(0_u32), PropertyId::from(3_u16)),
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
    enter_implied_node(&mut builder, KindBits::from(2_u16));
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
    intern_decoded(&mut elements, &mut symbols, source);

    assert_eq!(
        ElementReadsService.start_at(&elements, Position::from(1_u32)),
        NO_SPAN.start,
        "implied node keeps NO_SPAN start"
    );
    assert_eq!(
        ElementReadsService.end_at(&elements, Position::from(1_u32)),
        NO_SPAN.end,
        "implied node keeps NO_SPAN end"
    );
    assert_eq!(
        origin_at(&elements, Position::from(1_u32)),
        ElementOrigin::Implied,
        "implied node reports Implied origin"
    );
    assert_eq!(
        source_order(&elements),
        SourceOrder::Reordered,
        "implied NO_SPAN marks source order reordered"
    );
    assert_eq!(
        DecodedService.property_at(&elements, Position::from(1_u32), PropertyId::from(2_u16)),
        DecodedText::Text(NameText::from("markup")),
        "scalar property is preserved on implied node"
    );
    assert_eq!(
        SymbolTableService.text_of(
            &symbols,
            source,
            ElementReadsService.text_at(&elements, Position::from(1_u32)),
        ),
        SymbolText::Text(NameText::from("decoded &")),
        "decoded node value is interned as symbol"
    );
    assert_eq!(
        SymbolTableService.text_of(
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
    diagnose_with_metadata(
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
    diagnose_with_metadata(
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
    use crate::author::concepts::names::{interface::Names as _, service::NamesService};
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let old = ByteSlice::from(&b"old"[..]);
    let source = ByteSlice::from(&b"new"[..]);
    let start = Offset::from(0_u32);
    let end = Offset::from(3_u32);
    let mut dirty = BuildersService.table_builder(&mut elements, &mut symbols, old);
    BuildersService.enter_node(&mut dirty, KindBits::from(2_u16), start);
    BuildersService.token(&mut dirty, KindBits::from(3_u16), start, end);
    BuildersService.diagnose(&mut dirty, ReportText::from("old error"), start, end);
    let kit = crate::author::service_test::completion::fixtures::LeafLog::default();
    let mut fresh = super::service::TableBuilderService::new(&kit).table_builder(
        &mut elements,
        &mut symbols,
        source,
    );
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
        usize::from(NamesService.name_count(&symbols)),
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
        SymbolTableService.text_of(&symbols, source, ElementReadsService.text_at(&elements, at)),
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

/// Whether any diagnostic on a finished `TreeText` compromises syntax completeness.
fn incomplete_syntax_of_tree(tree: &impl TreeText) -> SyntaxCompleteness {
    if tree
        .diagnostics()
        .any(|diagnostic| diagnostic.metadata.impact != TreeImpact::Preserved)
    {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    }
}

/// Whether any diagnostic on a finished `TreeText` compromises lexical completeness.
fn incomplete_lexical_stream_of_tree(tree: &impl TreeText) -> SyntaxCompleteness {
    if tree
        .diagnostics()
        .any(|diagnostic| diagnostic.metadata.impact == TreeImpact::Incomplete)
    {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    }
}

/// Derive lexical completeness from the diagnostics actually exposed by the reader.
fn incomplete_lexical_stream(elements: &Elements) -> SyntaxCompleteness {
    if ElementReadsService
        .diagnostics(elements)
        .any(|entry| entry.metadata.impact == TreeImpact::Incomplete)
    {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    }
}

/// Records one validation diagnostic with a fixture code and the chosen impact.
fn record_fixture(found: &mut TableBuilder<'_>, impact: TreeImpact, message: &str) {
    diagnose_with_metadata(
        found,
        DiagnosticMetadata {
            phase: DiagnosticPhase::Validation,
            impact,
            code: DiagnosticCode::from("fixture.code"),
        },
        ReportText::from(message),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
}

#[test]
fn reports_are_listed_in_order_and_cleared() {
    let mut elements = Elements::default();
    let mut symbols = Symbols::default();
    let mut found = BuildersService.table_builder(
        &mut elements,
        &mut symbols,
        ByteSlice::from(&b"hello, world"[..]),
    );
    record_fixture(&mut found, TreeImpact::Preserved, "first");
    record_fixture(&mut found, TreeImpact::Incomplete, "second");
    let listing: Vec<_> = ElementReadsService
        .diagnostics(found.engine_mut().elements)
        .collect();
    assert_eq!(listing.len(), 2_usize, "two diagnostics should be recorded");
    assert_eq!(
        listing.first().map(|entry| <&str>::from(entry.message)),
        Some("first"),
        "first message should preserve order"
    );
    assert_eq!(
        listing.get(1).map(|entry| <&str>::from(entry.message)),
        Some("second"),
        "second message should preserve order"
    );
    assert_eq!(
        listing.get(1).map(|entry| entry.metadata.code),
        Some(DiagnosticCode::from("fixture.code")),
        "diagnostic code should be retained"
    );
    assert_eq!(
        ElementReadsService.diagnostic_count(found.engine_mut().elements),
        Count::from(2_usize),
        "count should match"
    );
    BuildersService.clear_elements(found.engine_mut().elements);
    assert_eq!(
        ElementReadsService.diagnostic_count(found.engine_mut().elements),
        Count::from(0_usize),
        "clearing should reset count"
    );
    assert!(
        ElementReadsService
            .diagnostics(found.engine_mut().elements)
            .next()
            .is_none(),
        "clearing should leave no diagnostics"
    );
}

#[test]
fn completeness_follows_the_impact_of_the_reports() {
    let mut elements = Elements::default();
    let mut symbols = Symbols::default();
    let mut found = BuildersService.table_builder(
        &mut elements,
        &mut symbols,
        ByteSlice::from(&b"hello, world"[..]),
    );
    assert_eq!(
        has_incomplete_syntax(found.engine_mut().elements),
        SyntaxCompleteness::Complete,
        "empty diagnostics leave syntax complete"
    );
    record_fixture(&mut found, TreeImpact::Preserved, "kept");
    assert_eq!(
        has_incomplete_syntax(found.engine_mut().elements),
        SyntaxCompleteness::Complete,
        "preserved impact leaves syntax complete"
    );
    assert_eq!(
        incomplete_lexical_stream(found.engine_mut().elements),
        SyntaxCompleteness::Complete,
        "preserved impact leaves lexical stream complete"
    );
    record_fixture(&mut found, TreeImpact::LexicallyComplete, "recovered");
    assert_eq!(
        has_incomplete_syntax(found.engine_mut().elements),
        SyntaxCompleteness::Incomplete,
        "lexically-complete impact makes syntax incomplete"
    );
    assert_eq!(
        incomplete_lexical_stream(found.engine_mut().elements),
        SyntaxCompleteness::Complete,
        "lexically-complete impact leaves lexical stream complete"
    );
    record_fixture(&mut found, TreeImpact::Incomplete, "lost");
    assert_eq!(
        incomplete_lexical_stream(found.engine_mut().elements),
        SyntaxCompleteness::Incomplete,
        "incomplete impact makes lexical stream incomplete"
    );

    let mut tree: FileTree<instrumentation::Off> =
        FileTreeFactory::new(instrumentation::Off).empty();
    let mut sink = writer(&mut tree, Count::from(4_usize));
    sink.enter_node(0_u16.into(), 0_u16.into(), Offset::from(0_u32));
    sink.diagnose_with_metadata(
        Offset::from(0_u32),
        Offset::from(1_u32),
        "recovered".into(),
        DiagnosticMetadata {
            phase: DiagnosticPhase::Validation,
            impact: TreeImpact::LexicallyComplete,
            code: DiagnosticCode::from("fixture.tree"),
        },
    );
    sink.leave_node(Offset::from(1_u32));
    let built = finished(&mut sink);
    assert_eq!(
        incomplete_syntax_of_tree(built),
        SyntaxCompleteness::Incomplete,
        "tree diagnostic with lexically-complete impact marks syntax incomplete"
    );
    assert_eq!(
        incomplete_lexical_stream_of_tree(built),
        SyntaxCompleteness::Complete,
        "tree diagnostic with lexically-complete impact keeps lexical stream complete"
    );
}

#[test]
fn diagnostic_reuse_resets_all_columns_after_a_large_file() {
    let mut elements = Elements::default();
    let mut symbols = Symbols::default();
    let mut found = BuildersService.table_builder(
        &mut elements,
        &mut symbols,
        ByteSlice::from(&b"hello, world"[..]),
    );
    for _ in 0_usize..300_usize {
        record_fixture(
            &mut found,
            TreeImpact::Incomplete,
            "oversized fixture message",
        );
    }
    BuildersService.clear_elements(found.engine_mut().elements);
    let metadata = DiagnosticMetadata {
        phase: DiagnosticPhase::Parse,
        impact: TreeImpact::Preserved,
        code: DiagnosticCode::from("new.file"),
    };
    diagnose_with_metadata(
        &mut found,
        metadata,
        ReportText::from("échec"),
        Offset::from(7),
        Offset::from(12),
    );
    assert_eq!(
        ElementReadsService.diagnostic_count(found.engine_mut().elements),
        Count::from(1_usize)
    );
    assert_eq!(
        has_incomplete_syntax(found.engine_mut().elements),
        SyntaxCompleteness::Complete
    );
    assert_eq!(
        incomplete_lexical_stream(found.engine_mut().elements),
        SyntaxCompleteness::Complete
    );
    let entry = ElementReadsService
        .diagnostics(found.engine_mut().elements)
        .next()
        .expect("one diagnostic after reuse");
    assert_eq!(entry.metadata, metadata);
    assert_eq!(entry.start, Offset::from(7));
    assert_eq!(entry.end, Offset::from(12));
    assert_eq!(<&str>::from(entry.message), "échec");
}
