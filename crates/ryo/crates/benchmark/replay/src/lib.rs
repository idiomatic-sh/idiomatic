//! Run verified captures through production Ryo operations.
mod capture;
pub mod report;
#[cfg(test)]
mod report_test;
mod suite;
#[cfg(test)]
mod suite_test;

pub use capture::Capture;
use ryo_measure::Instruments;
pub use suite::{RecordingKit, Suite};

/// Stable identifier for a selectable production operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OperationId(&'static str);

impl OperationId {
    /// Names one production operation.
    #[must_use = "use this ID to name the operation in its replay case"]
    pub const fn new(name: &'static str) -> Self {
        Self(name)
    }
}

/// Invalid capture, collector configuration or replay result.
#[derive(Debug)]
pub struct ReplayError(String);

impl ReplayError {
    /// Describe the failed expectation or operation.
    pub fn new(message: impl Into<String>) -> Self {
        Self(message.into())
    }
}

impl From<std::io::Error> for ReplayError {
    fn from(error: std::io::Error) -> Self {
        Self(error.to_string())
    }
}

impl std::fmt::Display for ReplayError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}
impl std::error::Error for ReplayError {}

/// One repeatable production workload with a separately checked answer.
pub trait ReplayCase<I: Instruments> {
    /// Name used for selection and comparison.
    const OPERATION: OperationId;
    /// Inputs and mutable state restored before each sample.
    type Prepared;
    /// Independent observations from the reference.
    type Expected;
    /// Completed output, possibly borrowed from prepared state.
    type Output<'a>
    where
        Self::Prepared: 'a;

    /// Restore inputs and pre-operation state.
    ///
    /// # Errors
    ///
    /// Reports an unreadable capture or incompatible starting state.
    fn prepare(capture: &Capture, kit: I) -> Result<(Self::Prepared, Self::Expected), ReplayError>;
    /// Execute the production work.
    fn run(state: &mut Self::Prepared) -> Self::Output<'_>;
    /// Verify outside the collection interval.
    ///
    /// # Errors
    ///
    /// Reports a result that differs from the independently recorded expectation.
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>) -> Result<(), ReplayError>
    where
        Self::Prepared: 'a;
}
