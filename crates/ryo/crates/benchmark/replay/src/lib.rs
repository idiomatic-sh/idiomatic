//! Run production Ryo cases with the typed measurement adapter.
pub use ryo_replay_core::{Capture, OperationId, Preparation, ReplayError, report};
mod case;
pub use case::ReplayCase;
mod registration;
#[cfg(test)]
mod registration_test;
pub use registration::{InstrumentedSuite as Suite, RecordingKit};
