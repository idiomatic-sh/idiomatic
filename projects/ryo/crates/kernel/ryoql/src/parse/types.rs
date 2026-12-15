//! Batch inputs, retained programs and individual parser refusals.
use crate::program::types::{FragmentProgram, WrittenProgram};
use crate::query_tokens::types::{QuerySourceId, QueryText};
use crate::ryo_ql_syntax::errors::SyntaxError;
use std::{collections::BTreeMap, sync::Arc};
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
/// Immutable shared parsed root.
#[derive(Clone, Debug)]
pub struct SharedProgram(RootProgram);
/// Private field storage of `SharedProgram`.
#[derive(Clone, Debug)]
pub(super) struct RootProgram(pub Arc<WrittenProgram>);
impl AsRef<RootProgram> for SharedProgram {
    fn as_ref(&self) -> &RootProgram {
        &self.0
    }
}
impl From<RootProgram> for SharedProgram {
    fn from(value: RootProgram) -> Self {
        Self(value)
    }
}

/// Immutable parsed fragment collection.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedModules(ModulePrograms);
/// Private field storage of `ParsedModules`.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct ModulePrograms(pub Arc<BTreeMap<QuerySourceId, FragmentProgram>>);
impl AsRef<ModulePrograms> for ParsedModules {
    fn as_ref(&self) -> &ModulePrograms {
        &self.0
    }
}
impl From<ModulePrograms> for ParsedModules {
    fn from(value: ModulePrograms) -> Self {
        Self(value)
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
#[derive(Clone, Debug)]
pub struct UnreadFragment {
    /// Name of the source.
    pub id: QuerySourceId,
    /// Original, located parse error.
    pub error: SyntaxError,
}

/// A borrowed private rule refusal.
pub(super) struct UnreadReason<'a>(pub &'a str);
impl<'a> From<&'a UnreadQuery> for UnreadReason<'a> {
    fn from(value: &'a UnreadQuery) -> Self {
        Self(&value.0)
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
