//! Plain data types and closed instrumentation vocabularies for the `memory` outbound port.
use super::constants::{
    OUTCOME_MORE_THAN_AVAILABLE, OUTCOME_NONE_AVAILABLE, OUTCOME_OK, OUTCOME_UNREADABLE,
    POINT_MEMORY_BUDGET, POINT_MEMORY_RESIDENT_BYTES,
};
use core::fmt::{Display, Formatter, Result as FmtResult};
use instrumentation::{OutcomeName, PointName};

/// Quantity of memory measured in bytes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct MemoryBytes(pub u64);

impl From<u64> for MemoryBytes {
    #[inline]
    fn from(value: u64) -> Self {
        Self(value)
    }
}

impl From<MemoryBytes> for u64 {
    #[inline]
    fn from(value: MemoryBytes) -> Self {
        value.0
    }
}

impl Display for MemoryBytes {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{}", self.0)
    }
}

/// Diagnostic text explaining why a memory probe failed.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct MemoryFailure(pub String);

impl From<String> for MemoryFailure {
    #[inline]
    fn from(value: String) -> Self {
        Self(value)
    }
}

impl From<MemoryFailure> for String {
    #[inline]
    fn from(value: MemoryFailure) -> Self {
        value.0
    }
}

impl AsRef<str> for MemoryFailure {
    #[inline]
    fn as_ref(&self) -> &str {
        self.0.as_str()
    }
}

impl Display for MemoryFailure {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.write_str(self.0.as_str())
    }
}

/// Share of total host memory expressed in basis points (`0..=10_000`, where `10_000` is 100%).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub(crate) struct BudgetBasisPoints(pub u16);

impl From<u16> for BudgetBasisPoints {
    #[inline]
    fn from(value: u16) -> Self {
        Self(value)
    }
}

impl From<BudgetBasisPoints> for u16 {
    #[inline]
    fn from(value: BudgetBasisPoints) -> Self {
        value.0
    }
}

impl Display for BudgetBasisPoints {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        write!(f, "{} bps", self.0)
    }
}

/// Memory budget policy injected into a [`super::interface::MemoryOutboundPort`] adapter at construction.
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MemoryBudget {
    /// No memory cap is imposed (`u64::MAX` bytes).
    Unbounded,
    /// Use all currently available machine memory.
    Machine,
    /// Use at most this explicit byte count (refused if it exceeds available machine memory).
    Bytes(MemoryBytes),
    /// Use this fraction of total machine memory expressed in [`BudgetBasisPoints`].
    FractionOfTotal(BudgetBasisPoints),
}

/// Closed vocabulary of `memory` measuring points mapped to `instrumentation::PointName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MemoryPoint {
    /// `memory.budget`.
    Budget,
    /// `memory.resident_bytes`.
    ResidentBytes,
}

impl From<MemoryPoint> for PointName {
    fn from(value: MemoryPoint) -> Self {
        match value {
            MemoryPoint::Budget => const { instrumentation::point_literal(POINT_MEMORY_BUDGET) },
            MemoryPoint::ResidentBytes => {
                const { instrumentation::point_literal(POINT_MEMORY_RESIDENT_BYTES) }
            }
        }
    }
}

/// Closed vocabulary of `memory` outcomes mapped to `instrumentation::OutcomeName`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) enum MemoryOutcome {
    /// Memory reading succeeded.
    Ok,
    /// Host memory could not be read.
    Unreadable,
    /// Host reported zero available memory.
    NoneAvailable,
    /// Requested budget exceeded available memory.
    MoreThanAvailable,
}

impl From<MemoryOutcome> for OutcomeName {
    fn from(value: MemoryOutcome) -> Self {
        match value {
            MemoryOutcome::Ok => const { instrumentation::outcome_literal(OUTCOME_OK) },
            MemoryOutcome::Unreadable => {
                const { instrumentation::outcome_literal(OUTCOME_UNREADABLE) }
            }
            MemoryOutcome::NoneAvailable => {
                const { instrumentation::outcome_literal(OUTCOME_NONE_AVAILABLE) }
            }
            MemoryOutcome::MoreThanAvailable => {
                const { instrumentation::outcome_literal(OUTCOME_MORE_THAN_AVAILABLE) }
            }
        }
    }
}

/// Static dispatch between the live memory port and deterministic fixed test readings.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum SelectedMemory<M> {
    /// Live [`super::interface::MemoryOutboundPort`] adapter.
    Port(M),
    /// Deterministic fixed budget and resident-byte readings (or failure diagnostics).
    Fixed {
        /// Fixed budget reading or unreadable failure.
        budget: Result<MemoryBytes, MemoryFailure>,
        /// Fixed resident-bytes reading or unreadable failure.
        resident: Result<MemoryBytes, MemoryFailure>,
    },
}
