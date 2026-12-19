//! Checked wire shapes for the `query lint` entry.

use super::errors::PathGlobsError;
use super::types::{Glob, GlobSchema, Message, QueryRequest, RuleId, RuleIdSchema};
use ryo_plan::lower::errors::{RuleIdSchemaError, WrittenText};
use ryo_plan::lower::schema::RuleId as CoreRuleId;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Refusal message emitted when a caller supplies an empty glob pattern.
const EMPTY_GLOB_MESSAGE: &str = "glob pattern must not be empty";

/// Only nonempty batches reach the workflow and its dispatch clock.
pub(super) fn read(requests: Vec<QueryRequest>) -> Result<Vec<QueryRequest>, LintSchemaError> {
    Vec::try_from(LintSchema(requests))
}

/// Caller-supplied batch of lint requests.
pub(super) struct LintSchema(pub(super) Vec<QueryRequest>);

/// No requests require dispatch.
#[derive(Debug, PartialEq, Eq)]
pub(super) enum LintSchemaError {
    /// The caller submitted no work.
    Empty,
}

impl TryFrom<LintSchema> for Vec<QueryRequest> {
    type Error = LintSchemaError;

    fn try_from(batch: LintSchema) -> Result<Self, Self::Error> {
        if batch.0.is_empty() {
            Err(LintSchemaError::Empty)
        } else {
            Ok(batch.0)
        }
    }
}

impl TryFrom<&str> for RuleId {
    type Error = RuleIdSchemaError;

    fn try_from(text: &str) -> Result<Self, Self::Error> {
        CoreRuleId::try_from(WrittenText::from(text.to_owned())).map(Self::from)
    }
}

impl TryFrom<RuleIdSchema> for RuleId {
    type Error = RuleIdSchemaError;

    fn try_from(schema: RuleIdSchema) -> Result<Self, Self::Error> {
        CoreRuleId::try_from(WrittenText::from(schema.0)).map(Self::from)
    }
}

impl TryFrom<&str> for Glob {
    type Error = PathGlobsError;

    fn try_from(pattern: &str) -> Result<Self, Self::Error> {
        if pattern.trim().is_empty() {
            return Err(PathGlobsError {
                pattern: Message::from(pattern),
                reason: Message::from(EMPTY_GLOB_MESSAGE),
            });
        }
        Ok(Self(pattern.to_owned()))
    }
}

impl TryFrom<GlobSchema> for Glob {
    type Error = PathGlobsError;

    fn try_from(schema: GlobSchema) -> Result<Self, Self::Error> {
        Self::try_from(schema.0.as_str())
    }
}
