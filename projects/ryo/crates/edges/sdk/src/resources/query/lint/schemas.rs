//! Checked wire shapes for the `query lint` entry.

use super::errors::PathGlobsError;
use super::types::{Glob, GlobSchema, Message, QueryRequest, RuleId, RuleIdSchema};
use core::iter::Peekable;
use core::str::Chars;
use ryo_plan::lower::errors::{RuleIdSchemaError, WrittenText};
use ryo_plan::lower::schema::RuleId as CoreRuleId;

#[cfg(test)]
#[path = "schemas_test.rs"]
mod tests;

/// Refusal message emitted when a caller supplies an empty glob pattern.
const EMPTY_GLOB_MESSAGE: &str = "glob pattern must not be empty";
/// Refusal message emitted when a glob character class is never closed.
const UNCLOSED_CLASS_MESSAGE: &str = "unclosed character class `[`";
/// Refusal message emitted when a glob character class has no items.
const EMPTY_CLASS_MESSAGE: &str = "empty character class `[]`";
/// Refusal message emitted when a glob character range has start > end.
const REVERSED_RANGE_MESSAGE: &str = "character class range start exceeds end";
/// Refusal message emitted when a glob character class chains two ranges (`[a-z-A]`).
const CHAINED_RANGE_MESSAGE: &str = "chained character class range is not valid";
/// Refusal message emitted when a glob alternation brace is never closed.
const UNCLOSED_ALT_MESSAGE: &str = "unclosed alternation `{`";
/// Refusal message emitted when a glob alternation nests braces (`{a,{b}}`).
const NESTED_ALT_MESSAGE: &str = "nested alternation `{` is not supported";
/// Refusal message emitted when a closing alternation brace has no opener.
const UNMATCHED_ALT_MESSAGE: &str = "unmatched closing brace `}`";
/// Refusal message emitted when a glob ends with a dangling escape backslash.
const DANGLING_ESCAPE_MESSAGE: &str = "trailing escape character `\\`";

/// Validates glob syntax (`[...]`, `{...}`, escapes) matching `globset` before accepting a [`Glob`].
fn validate_glob_syntax(pattern: &str) -> Result<(), &'static str> {
    if pattern.trim().is_empty() {
        return Err(EMPTY_GLOB_MESSAGE);
    }
    let mut chars = pattern.chars().peekable();
    let mut brace_depth = 0_usize;
    while let Some(ch) = chars.next() {
        match ch {
            '\\' => {
                if chars.next().is_none() {
                    return Err(DANGLING_ESCAPE_MESSAGE);
                }
            }
            '{' => {
                if brace_depth > 0_usize {
                    return Err(NESTED_ALT_MESSAGE);
                }
                brace_depth = 1_usize;
            }
            '}' => {
                if brace_depth == 0_usize {
                    return Err(UNMATCHED_ALT_MESSAGE);
                }
                brace_depth = 0_usize;
            }
            '[' => validate_char_class(&mut chars)?,
            _ => {}
        }
    }
    if brace_depth > 0_usize {
        return Err(UNCLOSED_ALT_MESSAGE);
    }
    Ok(())
}

/// Validates a `[...]` character class starting just after `[` (matching `globset`: a leading `]`
/// after optional `!`/`^` is literal, reversed and chained ranges are rejected).
fn validate_char_class(chars: &mut Peekable<Chars<'_>>) -> Result<(), &'static str> {
    #[derive(Clone, Copy, PartialEq, Eq)]
    enum RangeState {
        Start,
        Literal(char),
        AfterRange,
    }

    if matches!(chars.peek(), Some('!' | '^')) {
        let _neg = chars.next();
    }
    let mut state = RangeState::Start;
    if matches!(chars.peek(), Some(']')) {
        let _literal_close = chars.next();
        state = RangeState::Literal(']');
    }
    while let Some(ch) = chars.next() {
        if ch == ']' {
            return match state {
                RangeState::Start => Err(EMPTY_CLASS_MESSAGE),
                RangeState::Literal(_) | RangeState::AfterRange => Ok(()),
            };
        }
        let item = if ch == '\\' {
            chars.next().ok_or(DANGLING_ESCAPE_MESSAGE)?
        } else {
            ch
        };
        if item == '-' && !matches!(chars.peek(), Some(']')) {
            match state {
                RangeState::Literal(start) => {
                    let next_raw = chars.next().ok_or(UNCLOSED_CLASS_MESSAGE)?;
                    let end = if next_raw == '\\' {
                        chars.next().ok_or(DANGLING_ESCAPE_MESSAGE)?
                    } else {
                        next_raw
                    };
                    if start > end {
                        return Err(REVERSED_RANGE_MESSAGE);
                    }
                    state = RangeState::AfterRange;
                }
                RangeState::AfterRange => return Err(CHAINED_RANGE_MESSAGE),
                RangeState::Start => state = RangeState::Literal(item),
            }
        } else {
            state = RangeState::Literal(item);
        }
    }
    Err(UNCLOSED_CLASS_MESSAGE)
}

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
        if let Err(reason) = validate_glob_syntax(pattern) {
            return Err(PathGlobsError {
                pattern: Message::from(pattern),
                reason: Message::from(reason),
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
