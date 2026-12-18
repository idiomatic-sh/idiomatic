//! In-memory fake of the `refusal` port for core unit tests.

use super::super::interface::RefusalOutboundPort;
use super::super::types::Refusal;
use ryo_relations::description::types::HostedRelation;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use std::sync::{Arc, Mutex, PoisonError};

/// Genuine in-memory fake implementing [`RefusalOutboundPort`] with configurable refusal answer.
#[derive(Clone, Debug)]
pub(crate) struct RefusalFake {
    /// Answer returned by `refusal`.
    answer: Refusal,
    /// Number of invocations observed.
    calls: Arc<Mutex<usize>>,
}

impl RefusalFake {
    /// Creates a fake answering [`Refusal::Unspanned`].
    #[must_use = "use RefusalFake in unit tests"]
    pub(crate) fn unspanned() -> Self {
        Self::answering(Refusal::Unspanned)
    }

    /// Creates a fake answering `answer` on every `refusal` call.
    #[must_use = "use configured RefusalFake in unit tests"]
    pub(crate) fn answering(answer: Refusal) -> Self {
        Self {
            answer,
            calls: Arc::new(Mutex::new(0_usize)),
        }
    }

    /// Returns how many times `refusal` was called.
    #[must_use = "inspect the recorded refusal call count"]
    pub(crate) fn calls(&self) -> usize {
        *self.calls.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl RefusalOutboundPort for RefusalFake {
    fn refusal(&self, _query: &RyoQlQuery, _hosted: &[HostedRelation]) -> Refusal {
        let mut count = self.calls.lock().unwrap_or_else(PoisonError::into_inner);
        *count += 1_usize;
        drop(count);
        self.answer.clone()
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
