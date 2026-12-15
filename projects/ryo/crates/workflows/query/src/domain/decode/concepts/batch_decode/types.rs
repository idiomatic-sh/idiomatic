//! Plain types for batched decoding of per-file and cross-file engine answers.
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_engine::RuleOutcome;
use ryo_table::table::types::Count;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

/// Per-file rule outcomes emitted by a scan worker.
pub struct FileOutcomes<S: Tables> {
    /// Zero-based file ordinal within the slot.
    pub file_index: Count,
    /// Rule outcomes produced for this file.
    pub outcomes: Vec<RuleOutcome<S>>,
}

impl<S: Tables> Debug for FileOutcomes<S> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileOutcomes))
            .finish_non_exhaustive()
    }
}

/// Failure message returned when a rule answer was refused by the engine during decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeRefusal(pub String);
