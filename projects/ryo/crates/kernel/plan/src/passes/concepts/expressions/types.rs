//! Data types for expression and column-mention walks across marking passes.

use ryo_operators::{AliasName, PlanConstant};

/// Number of steps marked by one pass.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MarkCount(pub usize);

/// Borrowed column name inspected during pass analysis.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ColumnTarget<'a>(pub &'a str);

/// Whether an expression or step mentions the inspected column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Mention {
    /// The column is mentioned.
    Found,
    /// The column is not mentioned.
    Absent,
}

/// Alias under which an expression reads a column during pass analysis.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(crate) enum ReadAlias {
    /// Unqualified column read.
    Unaliased,
    /// Qualified alias name.
    Named(AliasName),
    /// Constant appearing in an alias slot of a legacy list constant.
    Other(PlanConstant),
}
