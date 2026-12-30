//! Proof of pure data conversions in `pattern::schema`.
use super::constants::Terminal;
use super::schema::{DeclarationKind, PropertyClass};
use super::types::PatternError;
use crate::query_tokens::types::ByteOffset;

#[test]
fn classifies_reserved_properties_and_declaration_kinds() {
    assert_eq!(PropertyClass::from("text"), PropertyClass::Reserved);
    assert_eq!(PropertyClass::from("custom_fact"), PropertyClass::Open);

    assert_eq!(Terminal::from(DeclarationKind::Pattern).0, "pattern");
    assert_eq!(Terminal::from(DeclarationKind::Step).0, "step");
    assert_eq!(Terminal::from(DeclarationKind::Const).0, "const");

    assert_eq!(
        PatternError::from(ByteOffset::from(12)),
        PatternError::Rule(ByteOffset::from(12))
    );
}
