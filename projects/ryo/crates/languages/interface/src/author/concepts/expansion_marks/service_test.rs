//! Restored unit tests for `ExpansionMarksService` and embedded source traversal.
use super::interface::ExpansionMarksServicePort;
use crate::author::concepts::element_reads::types::RegionSource;
use crate::author::types_test::author_fixture;

use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::concepts::builders::service_test as builders;

use crate::author::concepts::element_reads::interface::ElementReadsServicePort as _;
use crate::author::concepts::element_reads::service_test::{origin_at, real_count, source_order};
use crate::author::concepts::element_reads::types::{
    BuilderEngine, DecodedRetention, TableBuilder, TableWriting,
};
use crate::author::concepts::element_reads::types::{Elements, SourceOrder};
use crate::author::concepts::symbol_table::interface::SymbolTableServicePort as _;
use crate::author::concepts::symbol_table::types::{SymbolText, Symbols};
use crate::author::types::ByteSlice;
use instrumentation::Off;
use ryo_table::table::types::{Count, NameText, Offset, Position};
use ryo_tree::tree_read::types::EmbeddedSource;
use ryo_tree::tree_read::types::{ElementOrigin, EmbeddedMapping, ExpansionId, KindBits};

#[test]
fn adopted_elements_are_marked_and_are_not_the_files_own() {
    check(&super::factory::new(Off, author_fixture::reads()));
}
fn check(subject: &impl ExpansionMarksServicePort) {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let mut builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(&b"fn"[..]),
    );
    author_fixture::writer(Off).enter_node(
        &mut builder,
        KindBits::from(1_u16),
        Offset::from(0_u32),
    );
    author_fixture::writer(Off).token(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    author_fixture::writer(Off).token(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(1_u32),
        Offset::from(2_u32),
    );
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(2_u32));
    subject.adopt(&mut builder, Position::from(0_u32));
    author_fixture::writer(Off).token(
        &mut builder,
        KindBits::from(3_u16),
        Offset::from(0_u32),
        Offset::from(2_u32),
    );
    subject.mark_expansion(
        &mut builder,
        Position::from(3_u32),
        Position::from(0_u32),
        ExpansionId::from(0_u32),
    );
    subject.release(&mut builder);

    assert_eq!(
        u32::from(author_fixture::reads().ordinal_at(&elements, Position::from(3_u32))),
        2
    );
    assert_eq!(
        author_fixture::reads().end_of(&elements),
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
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let source = ByteSlice::from(&b"\"\\x61\""[..]);
    let mut builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        source,
    );
    author_fixture::writer(Off).enter_node(
        &mut builder,
        KindBits::from(1_u16),
        Offset::from(0_u32),
    );
    author_fixture::writer(Off).token(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(0_u32),
        Offset::from(6_u32),
    );
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(6_u32));
    write_embedded(
        &mut builder,
        Position::from(0_u32),
        ByteSlice::from(&b"a"[..]),
        EmbeddedMapping::WholeHost,
        |logical| {
            author_fixture::writer(Off).enter_node(
                logical,
                KindBits::from(3_u16),
                Offset::from(0_u32),
            );
            author_fixture::writer(Off).token(
                logical,
                KindBits::from(4_u16),
                Offset::from(0_u32),
                Offset::from(1_u32),
            );
            author_fixture::writer(Off).leave_node(logical, Offset::from(1_u32));
        },
    );

    assert_eq!(
        real_count(&elements),
        Count::from(2_usize),
        "embedded elements do not change native element count"
    );
    assert_eq!(
        author_fixture::reads().start_at(&elements, Position::from(3_u32)),
        Offset::from(0_u32),
        "WholeHost maps start to host start"
    );
    assert_eq!(
        author_fixture::reads().end_at(&elements, Position::from(3_u32)),
        Offset::from(6_u32),
        "WholeHost maps end to host end"
    );
    assert_eq!(
        author_fixture::table().text_of(
            &symbols,
            source,
            author_fixture::reads().text_at(&elements, Position::from(3_u32)),
        ),
        SymbolText::Text(NameText::from("a")),
        "embedded token retains logical text"
    );
    assert_eq!(
        author_fixture::table().text_of(
            &symbols,
            source,
            author_fixture::reads().text_at(&elements, Position::from(1_u32)),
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
    author_fixture::writer(Off).clear_elements(&mut elements);
    assert!(
        embedded_expressions(&elements).next().is_none(),
        "clearing removes embedded regions"
    );
}

#[test]
fn discarded_embedding_never_reads_or_writes_a_host() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let mut builder =
        builders::discarding_builder(&mut elements, &mut symbols, ByteSlice::from(&[][..]));
    let mut traversed = 0_usize;
    write_embedded(
        &mut builder,
        Position::from(0_u32),
        ByteSlice::from(&b"x"[..]),
        EmbeddedMapping::WholeHost,
        |logical| {
            traversed += 1_usize;
            author_fixture::writer(Off).enter_node(
                logical,
                KindBits::from(3_u16),
                Offset::from(0_u32),
            );
            author_fixture::writer(Off).token(
                logical,
                KindBits::from(4_u16),
                Offset::from(0_u32),
                Offset::from(1_u32),
            );
            author_fixture::writer(Off).leave_node(logical, Offset::from(1_u32));
        },
    );
    assert_eq!(traversed, 1_usize, "callback still executes once");
    assert_eq!(
        author_fixture::reads().end_of(&elements),
        Position::from(0_u32),
        "discarding builder records no elements"
    );
    assert!(
        embedded_expressions(&elements).next().is_none(),
        "discarding builder records no embedded region"
    );
}
/// Parses logical embedded bytes under `host`, mapping spans without modifying native elements.
#[cfg(test)]
pub(crate) fn write_embedded(
    builder: &mut TableBuilder<'_>,
    host: Position,
    source: ByteSlice<'_>,
    mapping: EmbeddedMapping,
    write: impl FnOnce(&mut TableBuilder<'_>),
) {
    if builder.0.writing != TableWriting::Writes {
        let engine = &mut builder.0;
        let mut logical = TableBuilder(BuilderEngine {
            keep_decoded: DecodedRetention::Keep,
            elements: engine.elements,
            symbols: engine.symbols,
            source: engine.source,
            logical_source: RegionSource::Logical(source),
            writing: TableWriting::Discards,
        });
        write(&mut logical);
        return;
    }
    author_fixture::marks(Off).adopt(builder, host);
    let engine = &mut builder.0;
    let root = author_fixture::reads().end_of(engine.elements);
    let host_start = author_fixture::reads().start_at(engine.elements, host);
    let host_end = author_fixture::reads().end_at(engine.elements, host);
    {
        let mut logical = TableBuilder(BuilderEngine {
            keep_decoded: DecodedRetention::Keep,
            elements: engine.elements,
            symbols: engine.symbols,
            source: engine.source,
            logical_source: RegionSource::Logical(source),
            writing: engine.writing,
        });
        write(&mut logical);
    }
    let end = author_fixture::reads().end_of(engine.elements);
    for raw_pos in u32::from(root)..u32::from(end) {
        let index = usize::try_from(raw_pos).unwrap_or(usize::MAX);
        let inner = &mut engine.elements.0;
        if let (Some(start_slot), Some(end_slot)) = (
            inner.start.values.get_mut(index),
            inner.end.values.get_mut(index),
        ) {
            match mapping {
                EmbeddedMapping::Exact(base) => {
                    *start_slot =
                        Offset::from(u32::from(*start_slot).saturating_add(u32::from(base)));
                    *end_slot = Offset::from(u32::from(*end_slot).saturating_add(u32::from(base)));
                }
                EmbeddedMapping::WholeHost => {
                    *start_slot = host_start;
                    *end_slot = host_end;
                }
            }
        }
    }
    if root != end {
        engine.elements.0.engine.embedded.push(EmbeddedSource {
            host,
            root,
            end,
            mapping,
        });
    }
    author_fixture::marks(Off).release(builder);
}

/// Iterates embedded source regions recorded on `elements` in append order.
#[cfg(test)]
pub(crate) fn embedded_expressions(
    elements: &Elements,
) -> impl Iterator<Item = EmbeddedSource> + '_ {
    elements.0.engine.embedded.iter().copied()
}
