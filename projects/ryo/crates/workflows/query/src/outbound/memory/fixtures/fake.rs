//! In-memory fake implementation of `MemoryOutboundPort` for unit tests.

use super::super::errors::MemoryError;
use super::super::interface::MemoryOutboundPort;
use super::super::types::MemoryBytes;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};

/// Local zero-cost `Instruments` implementation for memory unit tests.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NoopInstruments;

impl Instruments for NoopInstruments {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, _point: PointName, _outcome: OutcomeName) {}
}

/// Genuine in-memory fake of [`MemoryOutboundPort`] returning deterministic budget and resident figures.
#[derive(Clone, Debug)]
pub(crate) struct MemoryFake {
    /// Answer returned by `budget()`.
    budget_answer: Result<MemoryBytes, MemoryError>,
    /// Answer returned by `resident_bytes()`.
    resident_answer: Result<MemoryBytes, MemoryError>,
}

impl MemoryFake {
    /// Builds a healthy fake with fixed `budget` and `resident` byte counts.
    pub(crate) const fn with_bytes(budget: MemoryBytes, resident: MemoryBytes) -> Self {
        Self {
            budget_answer: Ok(budget),
            resident_answer: Ok(resident),
        }
    }

    /// Builds a fake that returns scripted results for `budget` and `resident_bytes`.
    pub(crate) const fn scripted(
        budget_answer: Result<MemoryBytes, MemoryError>,
        resident_answer: Result<MemoryBytes, MemoryError>,
    ) -> Self {
        Self {
            budget_answer,
            resident_answer,
        }
    }
}

impl MemoryOutboundPort for MemoryFake {
    fn budget(&self) -> Result<MemoryBytes, MemoryError> {
        self.budget_answer.clone()
    }

    fn resident_bytes(&self) -> Result<MemoryBytes, MemoryError> {
        self.resident_answer.clone()
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
