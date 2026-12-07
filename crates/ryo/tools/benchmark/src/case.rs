//! Contract for a repeatable production operation.
use super::{capture::Capture, error::ReplayError, operation::OperationId};
use instrumentation::Instruments;

/// Restored input state and the answer independently recorded by the reference.
#[derive(Clone, Copy, Debug)]
pub struct Preparation<State, Oracle> {
    /// Fresh state supplied to the measured production operation.
    pub prepared: State,
    /// Independent oracle consumed after the measured interval.
    pub expected: Oracle,
}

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
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError>;
    /// Execute the production work.
    fn run(state: &mut Self::Prepared) -> Self::Output<'_>;
    /// Record each independent reference expectation outside the collection interval.
    /// Give one meaningful name to each logical check, including comparisons of entire sequences.
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a;
}

/// Independent correctness decisions for one replay sample.
#[derive(Debug, Default)]
pub struct OracleChecks {
    /// Keep every decision, including a failure following an earlier failure.
    pub(crate) rows: Vec<CheckResult>,
}

/// A named comparison with its observed verdict and explanation.
#[derive(Debug)]
pub(crate) struct CheckResult {
    /// Stable requirement within the operation.
    pub name: String,
    /// A success description or the reason for failure.
    pub result: Result<String, ReplayError>,
}

impl OracleChecks {
    /// Record one logical expectation. Each name must be nonempty and unique in this sample.
    pub fn check(&mut self, name: &str, result: Result<(), ReplayError>) {
        self.record(name.to_owned(), result.map(|()| String::from("matched")));
    }

    /// Keep structured reference comparisons, including expected and actual quantities.
    pub(crate) fn record(&mut self, name: String, result: Result<String, ReplayError>) {
        let result = if name.trim().is_empty() {
            Err(ReplayError::new("empty requirement name"))
        } else if self.rows.iter().any(|row| row.name == name) {
            Err(ReplayError::new(format!("duplicate requirement {name}")))
        } else {
            result
        };
        self.rows.push(CheckResult { name, result });
    }

    /// Verify that the case declared at least one requirement and all recorded checks passed.
    ///
    /// # Errors
    ///
    /// Includes the names and reasons of all unmet expectations.
    pub fn finish(&self) -> Result<(), ReplayError> {
        if self.rows.is_empty() {
            return Err(ReplayError::new("no oracle expectations were recorded"));
        }
        let errors: Vec<_> = self
            .rows
            .iter()
            .filter_map(|row| {
                row.result
                    .as_ref()
                    .err()
                    .map(|error| format!("{}: {error}", row.name))
            })
            .collect();
        if errors.is_empty() {
            Ok(())
        } else {
            Err(ReplayError::new(errors.join("; ")))
        }
    }
}
