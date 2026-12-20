//! In-memory fake of the `query_headings` port for core unit tests.

use super::super::errors::QueryHeadingsError;
use super::super::interface::QueryHeadingsOutboundPort;
use super::super::types::{Heading, QueryHeadings};
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use std::sync::{Arc, Mutex, PoisonError};

/// Genuine in-memory fake implementing [`QueryHeadingsOutboundPort`] with configurable answers.
#[derive(Clone, Debug)]
pub(crate) struct QueryHeadingsFake {
    /// Configured answer returned for every `headings` call.
    answer: Result<Vec<Heading>, QueryHeadingsError>,
    /// Number of invocations observed.
    calls: Arc<Mutex<usize>>,
}

impl QueryHeadingsFake {
    /// Creates a fake answering an empty heading list.
    #[must_use = "use QueryHeadingsFake in unit tests"]
    pub(crate) fn empty() -> Self {
        Self::answering(Ok(Vec::new()))
    }

    /// Creates a fake answering `answer` on every `headings` call.
    #[must_use = "use configured QueryHeadingsFake in unit tests"]
    pub(crate) fn answering(answer: Result<Vec<Heading>, QueryHeadingsError>) -> Self {
        Self {
            answer,
            calls: Arc::new(Mutex::new(0_usize)),
        }
    }

    /// Returns how many times `headings` was called.
    #[must_use = "inspect the recorded headings call count"]
    pub(crate) fn calls(&self) -> usize {
        *self.calls.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl QueryHeadingsOutboundPort for QueryHeadingsFake {
    fn headings(&self, _query: &RyoQlQuery) -> Result<QueryHeadings, QueryHeadingsError> {
        let mut count = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
        *count += 1_usize;
        drop(count);
        self.answer.clone().map(QueryHeadings)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
