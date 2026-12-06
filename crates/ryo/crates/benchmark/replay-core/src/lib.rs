//! Run verified captures through production Ryo operations.
mod arguments;
mod artifacts;
mod capture;
mod case;
mod collector;
#[cfg(test)]
mod collector_test;
mod composition;
mod error;
mod operation;
mod outbound;
pub mod report;
#[cfg(test)]
mod report_test;
mod suite;
#[cfg(test)]
mod suite_test;

pub use artifacts::{CapturedInputRows, CapturedOutputRows};
pub use capture::Capture;
pub use case::{Preparation, ReplayCase};
pub use error::ReplayError;
pub use operation::OperationId;
pub use suite::{ObservationLabel, ObservationStart, ReplayObservations, ReplaySuite as Suite};
