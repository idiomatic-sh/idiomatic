//! Unit tests for `Lossless` cursor accessors and `ReadableText`.

use super::types::{Lossless, ReadableText};
use crate::author::concepts::builders::interface::Builders as _;
use crate::author::concepts::builders::service::BuildersService;
use crate::author::concepts::element_reads::interface::ElementReads as _;
use crate::author::concepts::element_reads::service::ElementReadsService;
use crate::author::concepts::element_reads::types::Elements;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::ByteSlice;
use ryo_table::table::types::{NameText, Offset};
use ryo_tree::tree_read::types::KindBits;

#[test]
fn lossless_tracks_end_offset_and_forwards_builder_writes() {
    let (mut elements, mut symbols) = (Elements::default(), Symbols::default());
    let mut builder =
        BuildersService.table_builder(&mut elements, &mut symbols, ByteSlice::from(&b"ab"[..]));
    let mut cursor = Lossless::new(&mut builder, Offset::from(0_u32));
    assert_eq!(cursor.end(), Offset::from(0_u32), "initial end is zero");
    BuildersService.token(
        cursor.builder_mut(),
        KindBits::from(1_u16),
        Offset::from(0_u32),
        Offset::from(2_u32),
    );
    cursor.set_end(Offset::from(2_u32));
    assert_eq!(
        cursor.end(),
        Offset::from(2_u32),
        "set_end updates cursor end offset"
    );
    assert_eq!(
        ElementReadsService.positions(&elements).count(),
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
