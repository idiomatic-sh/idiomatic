//! Checked rule identifiers and the reserved identifier for a standalone query.

use super::constants::SYNTHETIC_QUERY;
use super::errors::RuleIdSchemaError;
use super::types::{RuleId, RuleIdText, WrittenText};
use std::fmt;

/// A standalone query has a fixed identifier instead of a user-supplied spelling.
#[derive(Debug)]
pub(super) struct SyntheticQuery;

impl From<SyntheticQuery> for RuleId {
    fn from(_: SyntheticQuery) -> Self {
        Self(RuleIdText(SYNTHETIC_QUERY.to_owned()))
    }
}

impl TryFrom<WrittenText> for RuleId {
    type Error = RuleIdSchemaError;

    fn try_from(value: WrittenText) -> Result<Self, Self::Error> {
        let text = String::from(value);
        if text.trim().is_empty() {
            Err(RuleIdSchemaError::Blank)
        } else {
            Ok(Self(RuleIdText(text)))
        }
    }
}

impl fmt::Display for RuleId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_ref().as_ref())
    }
}
