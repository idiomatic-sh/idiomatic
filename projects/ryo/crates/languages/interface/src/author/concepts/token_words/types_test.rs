//! An empty spelling retains a slot distinct from a missing spelling.
use super::types::TokenSpelling;
use ryo_table::table::types::NameText;
#[test]
fn empty_text_is_present() {
    let empty = NameText::from("");
    assert_eq!(TokenSpelling::from(None), TokenSpelling::Omitted);
    assert_eq!(TokenSpelling::from(Some(empty)), TokenSpelling::Text(empty));
}
