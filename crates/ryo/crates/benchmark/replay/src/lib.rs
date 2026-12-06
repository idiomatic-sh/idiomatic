//! Run verified captures through production Ryo operations.
mod capture;
mod case;
mod collector;
#[cfg(test)]
mod collector_test;
mod error;
mod operation;
pub mod report;
#[cfg(test)]
mod report_test;
mod suite;
#[cfg(test)]
mod suite_test;

pub use capture::Capture;
pub use case::ReplayCase;
pub use error::ReplayError;
pub use operation::OperationId;
pub use suite::{RecordingKit, ReplaySuite as Suite};
