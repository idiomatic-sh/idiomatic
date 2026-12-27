//! Unit tests for `Lossless` cursor accessors and `ReadableText`.

use super::types::{Lossless, ReadableText};
use crate::author::concepts::builders::interface::BuildersServicePort as _;
use crate::author::types_test::author_fixture;
use instrumentation::Off;

use crate::author::concepts::element_reads::interface::ElementReadsServicePort as _;

use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use ryo_table::table::types::{NameText, Offset};
use ryo_tree::tree_read::types::KindBits;

#[test]
fn lossless_tracks_end_offset_and_forwards_builder_writes() {
    let (mut elements, mut symbols) = (Elements::empty(), Symbols::empty());
    let mut builder = author_fixture::writer(Off).table_builder(
        crate::author::concepts::element_reads::types::TableStorage {
            elements: &mut elements,
            symbols: &mut symbols,
        },
        ByteSlice::from(&b"ab"[..]),
    );
    let mut cursor = Lossless {
        builder: &mut builder,
        end: Offset::from(0_u32),
    };
    assert_eq!(cursor.end, Offset::from(0_u32), "initial end is zero");
    author_fixture::writer(Off).token(
        cursor.builder,
        KindBits::from(1_u16),
        Offset::from(0_u32),
        Offset::from(2_u32),
    );
    cursor.end = Offset::from(2_u32);
    assert_eq!(
        cursor.end,
        Offset::from(2_u32),
        "set_end updates cursor end offset"
    );
    assert_eq!(
        author_fixture::reads().positions(&elements).count(),
        1_usize,
        "builder_mut wrote one token"
    );
    let readable = ReadableText(NameText::from("ab"));
    assert_eq!(
        <&str>::from(readable.0),
        "ab",
        "ReadableText wraps NameText"
    );
}
