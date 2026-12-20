//! Plain data types crossing the `query_headings` port boundary.
use super::constants::{
    QUERY_HEADINGS_HEADINGS_COUNT, QUERY_HEADINGS_REFUSED_OUTCOME, QUERY_HEADINGS_RESOLVE_POINT,
    QUERY_HEADINGS_RESOLVED_OUTCOME,
};
use core::ops::{Deref, DerefMut};
use core::slice::Iter as SliceIter;
use instrumentation::{CountName, OutcomeName, PointName};
use std::fmt::{Display, Formatter, Result as FmtResult};
use std::vec::IntoIter as VecIntoIter;

/// One ordered projection column heading for a `query run` table.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Heading(pub Box<str>);

impl From<String> for Heading {
    fn from(name: String) -> Self {
        Self(name.into_boxed_str())
    }
}

impl From<&str> for Heading {
    fn from(name: &str) -> Self {
        Self(Box::from(name))
    }
}

impl AsRef<str> for Heading {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Display for Heading {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// Ordered projection column headings returned by [`super::interface::QueryHeadingsOutboundPort::headings`].
#[repr(transparent)]
#[derive(Clone, Debug, Default, Hash, PartialEq, Eq)]
pub(crate) struct QueryHeadings(pub Vec<Heading>);

impl Deref for QueryHeadings {
    type Target = Vec<Heading>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl DerefMut for QueryHeadings {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl From<Vec<Heading>> for QueryHeadings {
    fn from(value: Vec<Heading>) -> Self {
        Self(value)
    }
}

impl From<QueryHeadings> for Vec<Heading> {
    fn from(value: QueryHeadings) -> Self {
        value.0
    }
}

impl FromIterator<Heading> for QueryHeadings {
    fn from_iter<T>(iter: T) -> Self
    where
        T: IntoIterator<Item = Heading>,
    {
        Self(iter.into_iter().collect())
    }
}

impl IntoIterator for QueryHeadings {
    type Item = Heading;
    type IntoIter = VecIntoIter<Heading>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.into_iter()
    }
}

impl<'a> IntoIterator for &'a QueryHeadings {
    type Item = &'a Heading;
    type IntoIter = SliceIter<'a, Heading>;

    fn into_iter(self) -> Self::IntoIter {
        self.0.iter()
    }
}

impl PartialEq<Vec<Heading>> for QueryHeadings {
    fn eq(&self, other: &Vec<Heading>) -> bool {
        self.0 == *other
    }
}

/// Diagnostic wording preserved when a query cannot produce headings.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Message(pub Box<str>);

impl From<String> for Message {
    fn from(text: String) -> Self {
        Self(text.into_boxed_str())
    }
}

impl From<&str> for Message {
    fn from(text: &str) -> Self {
        Self(Box::from(text))
    }
}

impl AsRef<str> for Message {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Display for Message {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// Measuring points recorded by `query_headings` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueryHeadingsPoint {
    /// Resolving projection headings for one query.
    Resolve,
}

impl From<QueryHeadingsPoint> for PointName {
    fn from(point: QueryHeadingsPoint) -> Self {
        match point {
            QueryHeadingsPoint::Resolve => {
                const { instrumentation::point_literal(QUERY_HEADINGS_RESOLVE_POINT) }
            }
        }
    }
}

/// Count names recorded by `query_headings` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueryHeadingsCount {
    /// Number of headings resolved.
    Headings,
}

impl From<QueryHeadingsCount> for CountName {
    fn from(count: QueryHeadingsCount) -> Self {
        match count {
            QueryHeadingsCount::Headings => {
                const { instrumentation::count_literal(QUERY_HEADINGS_HEADINGS_COUNT) }
            }
        }
    }
}

/// Outcome names recorded by `query_headings` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum QueryHeadingsOutcome {
    /// Projection headings resolved cleanly.
    Resolved,
    /// Query refused before headings could be resolved.
    Refused,
}

impl From<QueryHeadingsOutcome> for OutcomeName {
    fn from(outcome: QueryHeadingsOutcome) -> Self {
        match outcome {
            QueryHeadingsOutcome::Resolved => {
                const { instrumentation::outcome_literal(QUERY_HEADINGS_RESOLVED_OUTCOME) }
            }
            QueryHeadingsOutcome::Refused => {
                const { instrumentation::outcome_literal(QUERY_HEADINGS_REFUSED_OUTCOME) }
            }
        }
    }
}
