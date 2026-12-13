//! Normalize the requested paths before the host observes them.

use super::interface::CandidateInventory;
use crate::author::types::ProjectEntries;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};

/// Canonicalizes a batch of requested paths before the host observes their states.
#[derive(Clone, Debug)]
pub struct CandidateInventoryService<I> {
    /// Worker kit of the requesting port.
    instruments: I,
}

impl<I: Instruments> CandidateInventoryService<I> {
    /// Binds the requesting worker.
    #[must_use = "use the inventory to normalize candidate paths"]
    pub const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}
impl<I: Instruments> CandidateInventory for CandidateInventoryService<I> {
    fn normalize(&self, entries: &mut ProjectEntries) {
        if entries.0.len() < 2 {
            return;
        }
        let count = CountAmount::from(u64::try_from(entries.0.len()).unwrap_or(u64::MAX));
        let start = self
            .instruments
            .enter(PointName::from(LanguagePoint::ProjectCandidates));
        entries.0.sort();
        entries.0.dedup();
        self.instruments.leave(
            start,
            &[MeasurementCount {
                name: CountName::from(LanguageCount::Entries),
                value: count,
            }],
        );
    }
}
