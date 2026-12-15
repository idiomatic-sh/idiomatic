//! Unit tests for `builders` helper types and `DecodedBuffer` formatting.

use super::types::{DecodedBuffer, ElementPlacement, Parent};
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::ChildOrdinal;
use std::fmt::Write as _;

#[test]
fn decoded_buffer_appends_formatted_utf8_bytes() {
    let mut storage = Vec::new();
    let mut buffer = DecodedBuffer(&mut storage);
    let () = write!(buffer, "value=42").expect("writing into DecodedBuffer succeeds");
    assert_eq!(storage, b"value=42", "bytes match formatted output");
}

#[test]
fn element_placement_retains_parent_and_ordinal() {
    let placement = ElementPlacement {
        parent: Parent::Of(Position::from(3_u32)),
        ordinal: ChildOrdinal::from(2_u32),
    };
    assert_eq!(
        placement.parent,
        Parent::Of(Position::from(3_u32)),
        "parent position is preserved"
    );
    assert_eq!(
        placement.ordinal,
        ChildOrdinal::from(2_u32),
        "sibling ordinal is preserved"
    );
    assert_ne!(placement.parent, Parent::Root, "child differs from root");
}
