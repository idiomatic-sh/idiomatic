//! Registration binds the recorder to the production instrumentation contract.
use crate::case::{BoundCase, ReplayCase};
use ryo_replay_core::{Capture, OperationId, ReplayError};
use std::{
    ffi::OsString,
    io::{self, Write},
    path::Path,
};
/// The typed development adapter that forwards production observations to the core recorder.
#[derive(Clone, Debug, Default)]
pub struct RecordingKit(ryo_replay_core::ReplayObservations);

impl From<ryo_replay_core::ReplayObservations> for RecordingKit {
    fn from(value: ryo_replay_core::ReplayObservations) -> Self {
        Self(value)
    }
}

impl ryo_measure::Instruments for RecordingKit {
    type Start = ryo_replay_core::ObservationStart;
    fn enter(&self, point: ryo_measure::PointName) -> Self::Start {
        self.0.enter(<&str>::from(point).into())
    }
    fn leave(
        &self,
        start: Self::Start,
        rows_in: ryo_measure::RowsIn,
        rows_out: ryo_measure::RowsOut,
    ) {
        self.0
            .leave(start, u64::from(rows_in).into(), u64::from(rows_out).into());
    }
    fn outcome(&self, point: ryo_measure::PointName, outcome: ryo_measure::OutcomeName) {
        self.0
            .outcome(<&str>::from(point).into(), <&str>::from(outcome).into());
    }
}

impl RecordingKit {
    /// Check point totals against the independent capture.
    ///
    /// # Errors
    ///
    /// Reports unexpected, omitted or mismatched observations.
    pub fn verify_points(
        &self,
        capture: &Capture,
        operation: OperationId,
    ) -> Result<(), ReplayError> {
        self.0.verify_points(capture, operation)
    }
}

/// Typed facade used by the package bench entry point.
#[derive(Debug)]
pub struct InstrumentedSuite<W = io::Stdout>(ryo_replay_core::Suite<W>);

impl<W: Write> InstrumentedSuite<W> {
    /// Select captured cases using Cargo's bench options.
    ///
    /// # Errors
    ///
    /// Reports invalid command-line options.
    pub fn from_env(output: W) -> Result<Self, ReplayError> {
        ryo_replay_core::Suite::from_env(output).map(Self)
    }
    /// Select captured cases using explicit native argument values.
    ///
    /// # Errors
    ///
    /// Reports invalid options or invalid native text.
    pub fn from_args(
        args: impl IntoIterator<Item = impl Into<OsString>>,
        output: W,
    ) -> Result<Self, ReplayError> {
        ryo_replay_core::Suite::from_args(args, output).map(Self)
    }
    /// Register and execute a case with the concrete Ryo instrumentation adapter.
    ///
    /// A case implemented for an unrelated kit cannot be registered.
    ///
    /// ```compile_fail,E0277
    /// use ryo_replay::{ReplayCase, ReplayError, Suite};
    /// struct Unwired;
    /// fn register<C: ReplayCase<Unwired>>(suite: &mut Suite, path: &std::path::Path) -> Result<(), ReplayError> {
    ///     suite.run::<C>(path)
    /// }
    /// ```
    ///
    /// # Errors
    ///
    /// Reports capture, verification, or output errors.
    pub fn run<C>(&mut self, manifest: impl AsRef<Path>) -> Result<(), ReplayError>
    where
        C: ReplayCase<RecordingKit>,
    {
        self.0.run::<BoundCase<C>, _>(manifest, RecordingKit::from)
    }
    /// Check that a requested case actually matched.
    ///
    /// # Errors
    ///
    /// Reports a misspelled or absent case.
    pub fn finish(self) -> Result<(), ReplayError> {
        self.0.finish()
    }
}
