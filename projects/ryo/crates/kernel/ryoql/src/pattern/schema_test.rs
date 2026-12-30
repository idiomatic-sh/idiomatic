//! Proof of pure data conversions in `pattern::schema`.
use super::constants::Terminal;
use super::schema::{CaptureSeen, DeclarationKind, PropertyClass};
use super::types::{NodeProperty, PatternError};
use crate::query_tokens::types::{ByteOffset, WordText};

#[test]
fn classifies_reserved_properties_declaration_kinds_and_capture_state() {
    assert_eq!(PropertyClass::from("text"), PropertyClass::Reserved);
    assert_eq!(PropertyClass::from("custom_fact"), PropertyClass::Open);

    assert_eq!(Terminal::from(DeclarationKind::Pattern).0, "pattern");
    assert_eq!(Terminal::from(DeclarationKind::Step).0, "step");
    assert_eq!(Terminal::from(DeclarationKind::Const).0, "const");

    assert_eq!(CaptureSeen::from(&[][..]), CaptureSeen::Absent);
    assert_eq!(
        CaptureSeen::from(&[NodeProperty::Capture(WordText::from("([a-z]+)"))][..]),
        CaptureSeen::Present
    );

    assert_eq!(
        PatternError::from(ByteOffset::from(12)),
        PatternError::Rule(ByteOffset::from(12))
    );
}
