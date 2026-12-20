//! Batch inputs, retained programs and individual parser refusals.
use crate::program::types::FragmentPrograms;
use crate::program::types::WrittenProgram;
use crate::query_tokens::types::QuerySourceId;
use crate::query_tokens::types::QueryText;
use crate::ryo_ql_syntax::errors::SyntaxError;
use std::sync::Arc;
/// Source presence of one rule.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum RuleText {
    /// Rule supplied no query.
    Missing,
    /// Original text.
    Written(QueryText),
}
/// Independent outcome for a rule.
#[derive(Clone, Debug)]
pub enum RuleProgram {
    /// Successfully parsed root.
    Parsed(SharedProgram),
    /// Parser refusal or missing query.
    Unread(UnreadQuery),
}

/// Ordered parsing outcomes for a batch of rules.
#[repr(transparent)]
#[derive(Clone, Debug, Default)]
pub struct RulePrograms(pub Vec<RuleProgram>);

impl From<Vec<RuleProgram>> for RulePrograms {
    fn from(value: Vec<RuleProgram>) -> Self {
        Self(value)
    }
}

impl From<RulePrograms> for Vec<RuleProgram> {
    fn from(value: RulePrograms) -> Self {
        value.0
    }
}

impl AsRef<[RuleProgram]> for RulePrograms {
    fn as_ref(&self) -> &[RuleProgram] {
        &self.0
    }
}

/// Immutable shared parsed root.
#[derive(Clone, Debug)]
pub struct SharedProgram(pub(super) Arc<WrittenProgram>);
impl AsRef<WrittenProgram> for SharedProgram {
    fn as_ref(&self) -> &WrittenProgram {
        &self.0
    }
}

/// Immutable parsed fragment collection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedModules(pub(super) Arc<FragmentPrograms>);
impl AsRef<FragmentPrograms> for ParsedModules {
    fn as_ref(&self) -> &FragmentPrograms {
        &self.0
    }
}

/// Failure of a rule to parse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadQuery(String);
impl From<String> for UnreadQuery {
    fn from(value: String) -> Self {
        Self(value)
    }
}
impl From<UnreadQuery> for String {
    fn from(value: UnreadQuery) -> Self {
        value.0
    }
}
/// First unread source of a catalog.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UnreadFragment {
    /// Name of the source.
    pub id: QuerySourceId,
    /// Original, located parse error.
    pub error: SyntaxError,
}

impl AsRef<str> for UnreadQuery {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

/// Measuring points recorded by `ryoql`'s services.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum RyoqlPoint {
    /// `ryoql.parse.modules`.
    ParseModules,
    /// `ryoql.parse.rules`.
    ParseRules,
    /// `ryoql.syntax.read`.
    SyntaxRead,
    /// `ryoql.syntax.fragment`.
    SyntaxFragment,
    /// `ryoql.syntax.bundle`.
    SyntaxBundle,
    /// `ryoql.syntax.root`.
    SyntaxRoot,
    /// `ryoql.check`.
    Check,
    /// `ryoql.check.parsed`.
    CheckParsed,
    /// `ryoql.check.link`.
    CheckLink,
    /// `ryoql.check.inputs`.
    CheckInputs,
    /// `ryoql.check.validate`.
    CheckValidate,
    /// `ryoql.check.locate`.
    Locate,
    /// `ryoql.check.summary`.
    CheckSummary,
}

/// Measurement count names recorded by `ryoql`'s services.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum RyoqlCount {
    /// `rows_in`.
    RowsIn,
    /// `rows_out`.
    RowsOut,
}

/// Outcome names recorded by `ryoql`'s services.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub(crate) enum RyoqlOutcome {
    /// `accepted`.
    Accepted,
    /// `refused`.
    Refused,
    /// `parsed`.
    Parsed,
    /// `unread`.
    Unread,
}
