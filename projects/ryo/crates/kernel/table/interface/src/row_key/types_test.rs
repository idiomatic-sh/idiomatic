//! Converting wide storage into a key keeps the original allocation.
use super::types::{InlineKey, Storage};
use crate::table::types::CellWord;

#[test]
fn a_wide_key_keeps_its_original_cell_allocation() {
    let words = vec![CellWord::from(41); 5];
    let address = words.as_ptr();
    let key = InlineKey::from(Storage::Heap(words));
    let Storage::Heap(retained) = key.as_ref() else {
        panic!("wide key lost its heap storage");
    };
    assert_eq!(retained.as_ptr(), address);
    assert_eq!(retained, &[CellWord::from(41); 5]);
}
