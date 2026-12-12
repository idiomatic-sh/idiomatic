//! Public report sink handle types for `query report`.

use super::connections::SessionLineConnection;
use core::marker::PhantomData;
// ignore: idiomatic.arch/no-concrete-collaborator-in-core - public SDK edge API names default uninstrumented type parameter
use instrumentation::{Instruments, Off as InstrumentsOff};
use ryo_query::{RoundTally, SessionReportPort};

/// Decoded result of checking a round count through [`super::schemas::RoundCountSchema`].
pub(super) enum RoundPresence {
    /// At least one round was executed.
    NonZero,
    /// Zero rounds were executed.
    Zero,
}

/// Shareable `CHECK_SESSION live` report sink whose clones observe the same bounded round history.
#[derive(Clone, Debug)]
pub struct CheckSessionLineReport<I: Instruments = InstrumentsOff> {
    /// Shared bounded tally buffer connection (kept opaque to callers).
    pub(super) connection: SessionLineConnection,
    /// Measuring kit forwarded to the session-report adapter.
    pub(super) instruments: I,
}

/// Silent session report sink discarding every round tally.
#[derive(Debug)]
pub struct OffReport<I: Instruments, R> {
    /// Underlying discard report adapter.
    pub(super) inner: R,
    /// Marker tying this report sink to its instrumentation kit type.
    pub(super) kit: PhantomData<I>,
}

impl<I: Instruments, R: SessionReportPort> SessionReportPort for OffReport<I, R> {
    fn round(&self, tally: &RoundTally) {
        self.inner.round(tally);
    }
}

/// Tracing session report sink emitting `ryo::node_counters` events.
#[derive(Debug)]
pub struct NodeCountersEventReport<I: Instruments, R> {
    /// Underlying node-counters tracing report adapter.
    pub(super) inner: R,
    /// Marker tying this report sink to its instrumentation kit type.
    pub(super) kit: PhantomData<I>,
}

impl<I: Instruments, R: SessionReportPort> SessionReportPort for NodeCountersEventReport<I, R> {
    fn round(&self, tally: &RoundTally) {
        self.inner.round(tally);
    }
}

/// SDK operations on the retained session history.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum ReportPoint {
    /// Write the caller-visible report.
    Write,
}

impl From<ReportPoint> for instrumentation::PointName {
    fn from(point: ReportPoint) -> Self {
        match point {
            ReportPoint::Write => const { instrumentation::point_literal(super::constants::WRITE) },
        }
    }
}
