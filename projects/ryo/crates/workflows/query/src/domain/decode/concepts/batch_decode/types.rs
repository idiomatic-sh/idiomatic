//! Plain types for batched decoding of per-file and cross-file engine answers.
use core::fmt::{Debug, Formatter, Result as FmtResult};
use ryo_engine::scan::types::RuleOutcome;
use ryo_table::table::types::Count;

/// Per-file rule outcomes emitted by a scan worker.
pub(crate) struct FileOutcomes<A> {
    /// Zero-based file ordinal within the slot.
    pub file_index: Count,
    /// Rule outcomes produced for this file.
    pub outcomes: Vec<RuleOutcome<A>>,
}

impl<A> Debug for FileOutcomes<A> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct(stringify!(FileOutcomes))
            .finish_non_exhaustive()
    }
}

/// Failure message returned when a rule answer was refused by the engine during decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DecodeRefusal(pub String);
