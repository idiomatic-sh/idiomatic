//! An empty spelling retains a slot distinct from a missing spelling.
use super::types::TokenWordSpelling;
use ryo_table::table::types::NameText;
#[test]
fn empty_text_is_present() {
    let empty = NameText::from("");
    assert_ne!(TokenWordSpelling::Text(empty), TokenWordSpelling::Omitted);
    assert_eq!(
        TokenWordSpelling::Text(empty),
        TokenWordSpelling::Text(NameText::from(""))
    );
}
