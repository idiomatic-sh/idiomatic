//! Storage of owned source facts.
use super::schema::{FactDomain, FactStorage, ItemText};
use ryo_language::walk::concepts::syntax_stream::schema::{SyntaxItem, SyntaxItemKey, SyntaxValue};
use ryo_language::{SyntaxProperty, connection::errors::WalkError};
#[test]
fn catalog_accounts_for_reserved_text() {
    let value = SyntaxValue::Text(String::with_capacity(128));
    assert_eq!(FactStorage::from(&value).0, 128);
    assert_eq!(FactStorage::from(&SyntaxValue::Absent).0, 0);
}

#[test]
fn closed_facts_reject_source_strings_even_when_the_spelling_matches() {
    for (property, label) in [
        (SyntaxProperty::PatternStatus, "valid"),
        (SyntaxProperty::BindingState, "builtin"),
        (SyntaxProperty::BindingAccess, "read"),
        (SyntaxProperty::PatternSequence, "surrogate-pair"),
        (SyntaxProperty::PatternReference, "preceding"),
        (SyntaxProperty::PatternIssue, "malformed"),
        (SyntaxProperty::PatternClass, "empty"),
        (SyntaxProperty::PatternCharacter, "literal U+0020"),
    ] {
        assert!(matches!(
            FactDomain::try_from((property, &SyntaxValue::Text(label.to_owned()))),
            Err(WalkError::Library)
        ));
        assert!(matches!(
            ItemText::try_from((
                property,
                &SyntaxItem {
                    span: ryo_language::ByteSpan {
                        start: 0_u32.into(),
                        end: 1_u32.into()
                    },
                    key: SyntaxItemKey::Text(label.into())
                }
            )),
            Err(WalkError::Library)
        ));
    }
}
