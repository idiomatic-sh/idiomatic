//! Verify byte matching and malformed pattern diagnostics.
use super::schema::ByteMatcher;
use crate::compare::types::LiteralText;
use crate::operator_catalog::errors::OperatorFault;
use regex::bytes::Regex;

#[test]
fn validates_bytes_and_reports_invalid_patterns() {
    let valid = LiteralText::from(String::from("^abc$"));
    let regex = Regex::from(ByteMatcher::try_from(&valid).expect("valid regex compiles"));
    assert!(regex.is_match(b"abc"));
    assert!(!regex.is_match(b"xabc"));
    let invalid = LiteralText::from(String::from("[unclosed"));
    assert!(matches!(
        ByteMatcher::try_from(&invalid),
        Err(OperatorFault::InvalidPattern(_))
    ));
}
