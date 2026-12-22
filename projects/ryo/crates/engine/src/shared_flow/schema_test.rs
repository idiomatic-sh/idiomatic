//! Storage of owned source facts.
use super::schema::FactStorage;
use ryo_language::walk::concepts::syntax_stream::schema::SyntaxValue;
#[test]
fn catalog_accounts_for_reserved_text() {
    let value = SyntaxValue::Text(String::with_capacity(128));
    assert_eq!(FactStorage::from(&value).0, 128);
    assert_eq!(FactStorage::from(&SyntaxValue::Absent).0, 0);
}
