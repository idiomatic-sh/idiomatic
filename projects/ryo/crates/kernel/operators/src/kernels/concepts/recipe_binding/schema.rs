//! Checked byte patterns used by replace and source matching.
use crate::compare::types::LiteralText;
use crate::operator_catalog::errors::{InvalidPatternFault, OperatorFault};
use regex::bytes::Regex;

/// Matcher validated against the authored bytes.
#[derive(Debug)]
pub(crate) struct ByteMatcher(Regex);

impl From<ByteMatcher> for Regex {
    fn from(value: ByteMatcher) -> Self {
        value.0
    }
}
/// Retain the original pattern and parser diagnostic on failure.
impl TryFrom<&LiteralText> for ByteMatcher {
    type Error = OperatorFault;
    fn try_from(pattern: &LiteralText) -> Result<Self, Self::Error> {
        Regex::new(pattern.as_ref()).map(Self).map_err(|error| {
            OperatorFault::InvalidPattern(Box::new(InvalidPatternFault {
                pattern: pattern.clone(),
                reason: error.to_string().into(),
            }))
        })
    }
}
