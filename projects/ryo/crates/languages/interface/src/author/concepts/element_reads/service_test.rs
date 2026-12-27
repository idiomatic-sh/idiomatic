//! Unit tests for `ElementReadsService`, foreign-position safety, and embedded bisection.
use super::interface::ElementReadsServicePort;
use crate::author::concepts::element_reads::types::ExpansionBoundary;
use crate::author::types_test::author_fixture;
use ryo_relations::terms::types::Symbol;
use ryo_tree::tree_read::types::Flags;

use super::types::SourceOrder;
use super::types::{Elements, FirstToken};
use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::concepts::diagnostics::types::Diagnostics;
use ryo_tree::tree_read::types::Diagnostic;

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use crate::author::types::SyntaxCompleteness;
use core::ops::Range;
use instrumentation::Off;
use ryo_table::table::types::Count;
use ryo_table::table::types::{Offset, Position};
use ryo_tree::tree_read::types::{ElementOrigin, TreeImpact};
use ryo_tree::tree_read::types::{EmbeddedMapping, EmbeddedSource, KindBits, SyntaxAcceptance};

/// Native elements end at this position; embedded source `i` spans `NATIVE + 4i .. +3`.
const NATIVE: u32 = 1000;

#[test]
fn a_node_with_a_token_is_two_positions_with_its_root() {
    check(&super::factory::new(Off));
}
fn check(subject: &impl ElementReadsServicePort) {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let source = ByteSlice::from(&b"fn"[..]);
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
        Offset::from(2_u32),
    );
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(2_u32));
    assert_eq!(
        subject.end_of(&elements),
        Position::from(2_u32),
        "table has two positions"
    );
    assert_eq!(
        subject.positions(&elements).count(),
        2_usize,
        "positions iterates two elements"
    );
    assert_eq!(
        subject.children(&elements, Position::from(0_u32)).count(),
        1_usize,
        "root has one direct child"
    );
    assert_eq!(
        subject.start_at(&elements, Position::from(1_u32)),
        Offset::from(0_u32),
        "token start offset matches"
    );
    assert_eq!(
        subject.end_at(&elements, Position::from(1_u32)),
        Offset::from(2_u32),
        "token end offset matches"
    );
    assert_eq!(
        subject.kind_at(&elements, Position::from(1_u32)),
        KindBits::from(2_u16),
        "token kind matches"
    );
}

#[test]
fn a_child_is_found_by_its_kind_and_a_node_holds_the_text_of_its_first_token() {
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
        Offset::from(2_u32),
    );
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(2_u32));
    assert_eq!(
        child_of_kind(&elements, Position::from(0_u32), KindBits::from(2_u16)),
        Some(Position::from(1_u32)),
        "matching child kind is located"
    );
    assert_eq!(
        child_of_kind(&elements, Position::from(0_u32), KindBits::from(9_u16)),
        None,
        "absent child kind returns none"
    );
    let tokens = author_fixture::reads();
    assert_eq!(
        tokens.first_token_text(&elements, Position::from(0_u32)),
        FirstToken::Text(author_fixture::reads().text_at(&elements, Position::from(1_u32))),
        "first direct token child supplies text"
    );
    assert_eq!(
        tokens.first_token_text(&elements, Position::from(1_u32)),
        FirstToken::NoToken,
        "leaf token has no child token"
    );
}

#[test]
fn an_embedded_source_is_found_in_logarithmic_comparisons() {
    let rows = 1024_u32;
    let spans = 1024_u32;
    let mut elements = Elements::empty();
    elements.0.engine.embedded = (0_u32..spans)
        .map(|index| EmbeddedSource {
            host: Position::from(index),
            root: Position::from(NATIVE + 4_u32 * index),
            end: Position::from(NATIVE + 4_u32 * index + 3_u32),
            mapping: EmbeddedMapping::WholeHost,
        })
        .collect();
    let mut comparisons = 0_u64;
    let last = u64::from(NATIVE + 4_u32 * spans);
    for row in 0_u64..u64::from(rows) {
        let raw = u32::try_from(row * last / u64::from(rows)).unwrap_or(u32::MAX);
        let at = Position::from(raw);
        let expected = raw
            .checked_sub(NATIVE)
            .filter(|offset| offset % 4_u32 < 3_u32)
            .map(|offset| Position::from(offset / 4_u32));
        let counted = holding(&elements.0.engine.embedded, at, |source| {
            comparisons += 1_u64;
            source.root..source.end
        });
        let found = embedded_source_at(&elements, at);
        assert_eq!(found, counted, "bisection matches counted search");
        assert_eq!(
            found.map(|source| source.host),
            expected,
            "carrier host matches expected span"
        );
    }
    let depth = u64::from((spans + 1_u32).next_power_of_two().trailing_zeros());
    assert!(
        comparisons <= u64::from(rows) * (depth + 2_u64),
        "embedded source lookups stay logarithmic"
    );
}

/// First direct child of `of` matching `kind`, if any.
#[cfg(test)]
#[must_use = "discarding the child lookup drops the matching position"]
pub(crate) fn child_of_kind(elements: &Elements, of: Position, kind: KindBits) -> Option<Position> {
    super::factory::new(Off)
        .children(elements, of)
        .find(|each| super::factory::new(Off).kind_at(elements, *each) == kind)
}

/// Parser acceptance verdict for the current file.
#[cfg(test)]
#[must_use = "discarding the verdict drops the parser syntax acceptance state"]
pub(crate) fn syntax_acceptance(elements: &Elements) -> SyntaxAcceptance {
    elements.0.engine.syntax_acceptance
}

/// Whether native preorder preserved non-decreasing source start offsets.
#[cfg(test)]
#[must_use = "discarding source order drops the monotonicity state"]
pub(crate) fn source_order(elements: &Elements) -> SourceOrder {
    elements.0.engine.source_order
}

/// Kind vocabulary names indexed by kind code.
#[cfg(test)]
#[must_use = "discarding the kind names drops the borrowed vocabulary slice"]
pub(crate) fn kind_names(elements: &Elements) -> &[Symbol] {
    &elements.0.engine.names
}

/// Positions of elements adopted after the file's own tree.
#[cfg(test)]
pub(crate) fn expanded_positions(elements: &Elements) -> impl Iterator<Item = Position> + use<> {
    let end = super::factory::new(Off).end_of(elements);
    let from = match elements.0.engine.expanded_from {
        ExpansionBoundary::Native => end,
        ExpansionBoundary::Adopted(at) => at,
    };
    (u32::from(from)..u32::from(end)).map(Position::from)
}

/// Origin of the element at `at`: file, implied, embedded, or expansion.
#[cfg(test)]
#[must_use = "discarding the origin drops the element provenance"]
pub(crate) fn origin_at(elements: &Elements, at: Position) -> ElementOrigin {
    if u16::from(super::factory::new(Off).flags_at(elements, at)) & u16::from(Flags::IMPLIED)
        != 0_u16
    {
        return ElementOrigin::Implied;
    }
    if let Some(embedded) = embedded_source_at(elements, at) {
        return ElementOrigin::Embedded {
            host: embedded.host,
        };
    }
    let expanded = &elements.0.engine.expanded;
    match expanded.binary_search_by(|each| each.element.cmp(&at)) {
        Ok(found) => expanded.get(found),
        Err(_insertion) => None,
    }
    .map_or(ElementOrigin::File, |mark| ElementOrigin::Expansion {
        call_site: mark.call_site,
        expansion: mark.expansion,
    })
}

/// Embedded source carrier enclosing `at`, if any.
#[cfg(test)]
#[must_use = "discarding the embedded carrier drops the host span lookup"]
pub(crate) fn embedded_source_at(elements: &Elements, at: Position) -> Option<EmbeddedSource> {
    let embedded = &elements.0.engine.embedded;
    if embedded.first().is_none_or(|first| at < first.root) {
        return None;
    }
    holding(embedded, at, |source| source.root..source.end)
}

/// Bisects sorted disjoint embedded carriers to locate the one holding `at`.
#[cfg(test)]
pub(crate) fn holding(
    sources: &[EmbeddedSource],
    at: Position,
    mut bounds: impl FnMut(&EmbeddedSource) -> Range<Position>,
) -> Option<EmbeddedSource> {
    let next = sources.partition_point(|source| bounds(source).start <= at);
    next.checked_sub(1_usize)
        .and_then(|index| sources.get(index))
        .filter(|source| at < bounds(source).end)
        .copied()
}

pub(crate) fn real_count(elements: &Elements) -> Count {
    Count::from(super::factory::new(Off).positions(elements).count())
}
pub(crate) fn has_incomplete_syntax(elements: &Elements) -> SyntaxCompleteness {
    if super::factory::new(Off)
        .diagnostics(elements)
        .any(|item| item.metadata.impact != TreeImpact::Preserved)
    {
        SyntaxCompleteness::Incomplete
    } else {
        SyntaxCompleteness::Complete
    }
}

pub(crate) fn listed_reports(found: &Diagnostics) -> impl Iterator<Item = Diagnostic<'_>> {
    super::service::listed_reports(found)
}
