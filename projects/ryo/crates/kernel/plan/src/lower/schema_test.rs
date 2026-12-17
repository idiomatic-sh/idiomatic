//! Checked rule identifiers retain their spelling and reject blank input.
use super::errors::RuleIdSchemaError;
use crate::lower::errors::WrittenText;
use crate::lower::schema::RuleId;

#[test]
fn rule_ids_require_a_nonblank_spelling() {
    let text = WrittenText::from(String::from(" alpha "));
    assert_eq!(text.as_ref(), " alpha ");
    assert_eq!(text.to_string(), " alpha ");
    let rule = RuleId::try_from(text.clone()).expect("non-blank rule id");
    assert_eq!(rule.to_string(), " alpha ");
    assert_eq!(String::from(text), " alpha ");
    for bad in ["", "   \t\n", "\u{2003}"] {
        let err = RuleId::try_from(WrittenText::from(String::from(bad)))
            .expect_err("blank rule id must be refused");
        match err {
            RuleIdSchemaError::Blank => {}
        }
        assert!(std::error::Error::source(&err).is_none());
        assert_eq!(err.to_string(), "a rule id is not blank");
    }
}
