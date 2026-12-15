//! Checked rule identifiers and the reserved identifier for a standalone query.
use super::concepts::refusal::types::WrittenText;
use super::constants::SYNTHETIC_QUERY;
use super::errors::RuleIdSchemaError;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// A validated non-blank rule identifier.
#[derive(Clone, Debug, PartialOrd, Ord, PartialEq, Eq, Hash)]
pub struct RuleId(String);

/// Rules created by the planner have a fixed spelling.
#[derive(Debug)]
pub(super) enum BuiltinRule {
    /// The single rule in a standalone query.
    Query,
}

impl From<BuiltinRule> for RuleId {
    fn from(rule: BuiltinRule) -> Self {
        match rule {
            BuiltinRule::Query => Self(SYNTHETIC_QUERY.to_owned()),
        }
    }
}

impl TryFrom<WrittenText> for RuleId {
    type Error = RuleIdSchemaError;

    fn try_from(value: WrittenText) -> Result<Self, Self::Error> {
        let text = String::from(value);
        if text.trim().is_empty() {
            Err(RuleIdSchemaError::Blank)
        } else {
            Ok(Self(text))
        }
    }
}

impl Display for RuleId {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}
