//! Unit tests for the `Children` direct-child iterator.

use super::interface::ElementReadsServicePort as _;
use crate::author::types_test::author_fixture;
use instrumentation::Off;

use super::types::{ChildCursorState, Children, DecodedRetention, Elements};
use crate::author::concepts::builders::interface::BuildersServicePort as _;

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use ryo_table::table::types::{Offset, Position};
use ryo_tree::tree_read::types::KindBits;

#[test]
fn an_empty_range_has_no_child() {
    let elements = Elements::empty();
    let iter = Children {
        elements: &elements,
        next: Position::from(1_u32),
        last: Position::from(0_u32),
        state: ChildCursorState::Active,
    };
    assert_eq!(iter.count(), 0_usize, "inverted range yields no children");
    assert_ne!(
        DecodedRetention::Keep,
        DecodedRetention::Skip,
        "decoded retention distinguishes keep from skip"
    );
}

#[test]
fn children_skips_nested_subtrees() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let mut builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(&b"ab"[..]),
    );
    author_fixture::writer(Off).enter_node(
        &mut builder,
        KindBits::from(1_u16),
        Offset::from(0_u32),
    );
    author_fixture::writer(Off).enter_node(
        &mut builder,
        KindBits::from(2_u16),
        Offset::from(0_u32),
    );
    author_fixture::writer(Off).token(
        &mut builder,
        KindBits::from(3_u16),
        Offset::from(0_u32),
        Offset::from(1_u32),
    );
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(1_u32));
    author_fixture::writer(Off).token(
        &mut builder,
        KindBits::from(3_u16),
        Offset::from(1_u32),
        Offset::from(2_u32),
    );
    author_fixture::writer(Off).leave_node(&mut builder, Offset::from(2_u32));
    let direct: Vec<Position> = author_fixture::reads()
        .children(&elements, Position::from(0_u32))
        .collect();
    assert_eq!(
        direct,
        vec![Position::from(1_u32), Position::from(3_u32)],
        "direct children skip the nested token at position 2"
    );
}
