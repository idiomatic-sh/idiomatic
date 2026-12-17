//! An empty spelling retains a slot distinct from a missing spelling.
use super::types::TokenWordSpelling;
use ryo_table::table::types::NameText;
#[test]
fn empty_text_is_present() {
    let empty = NameText::from("");
    assert_eq!(TokenWordSpelling::from(None), TokenWordSpelling::Omitted);
    assert_eq!(
        TokenWordSpelling::from(Some(empty)),
        TokenWordSpelling::Text(empty)
    );
}
