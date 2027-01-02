//! Run verified captures through production Ryo operations.
mod allocations;
#[cfg(test)]
mod allocations_test;
mod arguments;
mod artifacts;
mod audit;
#[cfg(test)]
mod audit_test;
#[cfg(feature = "paired-inputs")]
pub mod benches;
mod capture;
mod case;
mod collector;
#[cfg(test)]
mod collector_test;
mod composition;
mod error;
pub mod index_span;
mod operation;
mod outbound;
mod recording;
#[cfg(test)]
mod registration_test;
pub mod report;
#[cfg(test)]
mod report_test;
pub mod rows;
#[cfg(test)]
mod rows_test;
mod suite;
#[cfg(test)]
mod suite_test;
pub mod verify;
#[cfg(test)]
mod verify_test;

pub use allocations::{AllocationOutcome, emit_allocation_sample, run_allocations};
pub use arguments::{bench_args, list_conformance, selected_from_args};
pub use artifacts::CorpusManifest;
pub use audit::Counterexample;
pub use capture::{Capture, standard_corpora};
pub use case::{Preparation, ReplayCase};
pub use collector::{Elapsed, Timed, sample};
pub use error::ReplayError;
pub use operation::{CorpusName, OperationId};
pub use recording::{
    ComponentKit, KeySlot, PointProbe, RecordingKit, RecordingStart, verify_snapshot,
};
pub use report::checks::OracleChecks;
pub use suite::ReplaySuite as Suite;
