//! Plain data types crossing the `refusal` port boundary.

use super::constants::{REFUSAL_EXPLAIN_POINT, REFUSAL_UNSPANNED_OUTCOME};
use instrumentation::{OutcomeName, PointName};
use ryo_ryoql::RefusedQuery;
use std::fmt::{Display, Formatter, Result as FmtResult};

/// Diagnostic wording describing why a query was refused.
#[derive(Clone, Debug, Hash, PartialEq, Eq, PartialOrd, Ord)]
pub struct RefusalMessage(pub Box<str>);

impl From<String> for RefusalMessage {
    fn from(message: String) -> Self {
        Self(message.into_boxed_str())
    }
}

impl From<&str> for RefusalMessage {
    fn from(message: &str) -> Self {
        Self(Box::from(message))
    }
}

impl AsRef<str> for RefusalMessage {
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl Display for RefusalMessage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(&self.0)
    }
}

/// Answer returned by [`super::interface::RefusalPort::refusal`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Refusal {
    /// Validation produced a spanned refusal for the query.
    Spanned(RefusedQuery),
    /// Validation could not attribute a source span; caller falls back to unrunnable wording.
    Unspanned,
}

/// Measuring points recorded by `refusal` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefusalPoint {
    /// One refusal explanation request.
    Explain,
}

impl From<RefusalPoint> for PointName {
    fn from(point: RefusalPoint) -> Self {
        match point {
            RefusalPoint::Explain => REFUSAL_EXPLAIN_POINT,
        }
    }
}

/// Outcome names recorded by `refusal` port adapters.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RefusalOutcome {
    /// An unspanned fallback was returned.
    Unspanned,
}

impl From<RefusalOutcome> for OutcomeName {
    fn from(outcome: RefusalOutcome) -> Self {
        match outcome {
            RefusalOutcome::Unspanned => REFUSAL_UNSPANNED_OUTCOME,
        }
    }
}
