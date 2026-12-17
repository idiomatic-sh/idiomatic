//! Restored unit tests for `ExpansionMarksService` and embedded source traversal.
use super::interface::ExpansionMarks as _;
use super::service;
use super::service::{ExpansionAdoptionService, ExpansionMarksService, embedded_expressions};
use crate::author::concepts::builders::interface::Builders as _;
use crate::author::concepts::builders::service as builders;
use crate::author::concepts::builders::service::BuildersService;
use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service as element_reads;
use crate::author::concepts::element_reads::service::{
    ElementReadsService, origin_at, real_count, source_order,
};
use crate::author::concepts::element_reads::types::{Elements, SourceOrder};
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::types::ByteSlice;
use instrumentation::Off;
use ryo_table::table::types::{Count, NameText, Offset, Position};
use ryo_tree::tree_read::types::{ElementOrigin, EmbeddedMapping, ExpansionId, KindBits};

#[test]
fn adopted_elements_are_marked_and_are_not_the_files_own() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let mut builder =
        BuildersService.table_builder(&mut elements, &mut symbols, ByteSlice::from(&b"fn"[..]));
    BuildersService.enter_node(&mut builder, KindBits::from(1_u16), Offset::from(0_u32));
    BuildersService.token(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    BuildersService.token(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(1_u32),
        Offset::from(2_u32),
    );
    BuildersService.leave_node(&mut builder, Offset::from(2_u32));
    ExpansionAdoptionService::new(&Off).adopt(&mut builder, Position::from(0_u32));
    BuildersService.token(
        &mut builder,
        KindBits::from(3_u16),
        Offset::from(0_u32),
        Offset::from(2_u32),
    );
    ExpansionMarksService.mark_expansion(
        &mut builder,
        Position::from(3_u32),
        Position::from(0_u32),
        ExpansionId::from(0_u32),
    );
    ExpansionMarksService.release(&mut builder);

    assert_eq!(
        u32::from(ElementReadsService.ordinal_at(&elements, Position::from(3_u32))),
        2
    );
    assert_eq!(
        ElementReadsService.end_of(&elements),
        Position::from(4_u32),
        "table includes adopted element"
    );
    assert_eq!(
        real_count(&elements),
        Count::from(3_usize),
        "adopted element is excluded from real_count"
    );
    assert_eq!(
        source_order(&elements),
        SourceOrder::Forward,
        "adopted element does not break native source order"
    );
    assert_eq!(
        origin_at(&elements, Position::from(1_u32)),
        ElementOrigin::File,
        "native token has File origin"
    );
    assert_eq!(
        origin_at(&elements, Position::from(3_u32)),
        ElementOrigin::Expansion {
            call_site: Position::from(0_u32),
            expansion: ExpansionId::from(0_u32),
        },
        "marked element reports Expansion origin"
    );
}

#[test]
fn embedded_text_and_physical_spans_are_independent() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let source = ByteSlice::from(&b"\"\\x61\""[..]);
    let mut builder = BuildersService.table_builder(&mut elements, &mut symbols, source);
    BuildersService.enter_node(&mut builder, KindBits::from(1_u16), Offset::from(0_u32));
    BuildersService.token(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(0_u32),
        Offset::from(6_u32),
    );
    BuildersService.leave_node(&mut builder, Offset::from(6_u32));
    service::write_embedded(
        &mut builder,
        Position::from(0_u32),
        ByteSlice::from(&b"a"[..]),
        EmbeddedMapping::WholeHost,
        |logical| {
            BuildersService.enter_node(logical, KindBits::from(3_u16), Offset::from(0_u32));
            BuildersService.token(
                logical,
                KindBits::from(4_u16),
                Offset::from(0_u32),
                Offset::from(1_u32),
            );
            BuildersService.leave_node(logical, Offset::from(1_u32));
        },
    );

    assert_eq!(
        real_count(&elements),
        Count::from(2_usize),
        "embedded elements do not change native element count"
    );
    assert_eq!(
        ElementReadsService.start_at(&elements, Position::from(3_u32)),
        Offset::from(0_u32),
        "WholeHost maps start to host start"
    );
    assert_eq!(
        ElementReadsService.end_at(&elements, Position::from(3_u32)),
        Offset::from(6_u32),
        "WholeHost maps end to host end"
    );
    assert_eq!(
        crate::author::concepts::symbol_table::factory::new(
            crate::author::service_test::terms::new(Off),
            Off
        )
        .text_of(
            &symbols,
            source,
            ElementReadsService.text_at(&elements, Position::from(3_u32)),
        ),
        SymbolText::Text(NameText::from("a")),
        "embedded token retains logical text"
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
        SymbolText::Text(NameText::from("\"\\x61\"")),
        "host token retains physical source text"
    );
    assert_eq!(
        origin_at(&elements, Position::from(3_u32)),
        ElementOrigin::Embedded {
            host: Position::from(0_u32),
        },
        "embedded token reports Embedded origin"
    );
    assert_eq!(
        embedded_expressions(&elements).count(),
        1_usize,
        "one embedded source region is recorded"
    );
    element_reads::clear_elements(&mut elements);
    assert!(
        embedded_expressions(&elements).next().is_none(),
        "clearing removes embedded regions"
    );
}

#[test]
fn discarded_embedding_never_reads_or_writes_a_host() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let mut builder =
        builders::discarding_builder(&mut elements, &mut symbols, ByteSlice::from(&[][..]));
    let mut traversed = 0_usize;
    service::write_embedded(
        &mut builder,
        Position::from(0_u32),
        ByteSlice::from(&b"x"[..]),
        EmbeddedMapping::WholeHost,
        |logical| {
            traversed += 1_usize;
            BuildersService.enter_node(logical, KindBits::from(3_u16), Offset::from(0_u32));
            BuildersService.token(
                logical,
                KindBits::from(4_u16),
                Offset::from(0_u32),
                Offset::from(1_u32),
            );
            BuildersService.leave_node(logical, Offset::from(1_u32));
        },
    );
    assert_eq!(traversed, 1_usize, "callback still executes once");
    assert_eq!(
        ElementReadsService.end_of(&elements),
        Position::from(0_u32),
        "discarding builder records no elements"
    );
    assert!(
        embedded_expressions(&elements).next().is_none(),
        "discarding builder records no embedded region"
    );
}
