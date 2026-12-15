//! In-memory fake of the `load` port for core unit tests.
use super::super::interface::LoadOutboundPort;
use super::super::types::LoadGroups;
use instrumentation::{Instruments, Off};
use ryo_operators::SnapshotServicePort;
use ryo_operators::worker::interface::WorkerServicePort as _;
use ryo_programs::LoadedRules;
use ryo_programs::program_snapshot::interface::ProgramSnapshotServicePort;
use ryo_programs::selection::interface::SelectionServicePort as _;
use ryo_programs::selection::types::SnapshotParts;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
use ryo_tree::trees::interface::TreesServicePort as _;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, PoisonError};

/// Builds an empty [`LoadedRules`] backed by a valid frozen dictionary and reserved absent word.
#[must_use = "use the constructed empty LoadedRules in load tests"]
pub(crate) fn empty_loaded_rules() -> LoadedRules {
    let dictionary_service = ryo_symbols::factory::new(Off);
    let mut dictionary = dictionary_service.layer(&FrozenDictionary::default());
    let _empty = dictionary_service.intern(&mut dictionary, TextBytes::from(&b""[..]));
    let absent = dictionary_service.reserve(&mut dictionary, TextBytes::from(&b""[..]));
    let frozen = dictionary_service.freeze(dictionary);
    LoadedRules {
        programs: ryo_programs::programs(frozen, absent, Vec::new(), Vec::new()),
        refused: Vec::new(),
    }
}

/// Genuine in-memory fake implementing [`LoadOutboundPort`] with optional scripted responses.
#[derive(Clone, Debug, Default)]
pub(crate) struct LoadFake {
    /// Optional scripted per-group answers returned in FIFO order.
    scripted: Arc<Mutex<VecDeque<LoadedRules>>>,
    /// Number of groups seen across all `load` calls.
    groups_loaded: Arc<Mutex<usize>>,
}

impl LoadFake {
    /// Creates an in-memory fake answering one empty [`LoadedRules`] per requested group.
    #[must_use = "use LoadFake in unit tests"]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Creates a fake returning `answers` in FIFO order (falling back to empty rules if exhausted).
    #[must_use = "use scripted LoadFake in unit tests"]
    pub(crate) fn scripted(answers: Vec<LoadedRules>) -> Self {
        Self {
            scripted: Arc::new(Mutex::new(answers.into())),
            groups_loaded: Arc::new(Mutex::new(0_usize)),
        }
    }

    /// Returns the cumulative number of groups passed to `load`.
    #[must_use = "inspect the recorded group load count"]
    pub(crate) fn groups_loaded(&self) -> usize {
        *self
            .groups_loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
    }
}

impl LoadOutboundPort for LoadFake {
    fn load(&self, groups: LoadGroups<'_>) -> Vec<LoadedRules> {
        let mut count = self
            .groups_loaded
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        *count += groups.groups.len();
        drop(count);

        let mut queue = self.scripted.lock().unwrap_or_else(PoisonError::into_inner);
        let mut out = Vec::with_capacity(groups.groups.len());
        for _group in groups.groups {
            let entry = queue.pop_front().unwrap_or_else(empty_loaded_rules);
            out.push(entry);
        }
        drop(queue);
        out
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

/// Use the same worker configuration for the graph and both codec directions.
pub(crate) fn plan_snapshots(
    kit: impl Instruments,
) -> impl SnapshotServicePort + Clone + Send + Sync {
    let tables = ryo_table::factory::new(kit.clone(), IndexSpare::default());
    let trees = ryo_tree::factory::new(kit.clone(), tables.row_lookup());
    ryo_operators::factory::new(kit, trees.lookup().clone()).snapshots()
}

/// Select a matched reader and writer for this test cache.
pub(crate) fn snapshots_for<I>(
    kit: I,
) -> impl ProgramSnapshotServicePort<Instruments = I> + Send + Sync + Clone
where
    I: Instruments,
{
    ryo_programs::factory::new(SnapshotParts {
        plan_codec: plan_snapshots(kit.clone()),
        dictionaries: ryo_symbols::factory::new(kit.clone()),
        instruments: kit,
    })
    .snapshots()
}
