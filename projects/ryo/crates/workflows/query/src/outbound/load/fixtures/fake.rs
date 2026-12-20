//! In-memory fake of the `load` port and test kernel loader delegation.
use super::super::interface::LoadOutboundPort;
use super::super::types::LoadGroups;
use crate::cases_test::catalog;
use crate::cases_test::loader;
use instrumentation::{Instruments, Off};
use ryo_programs::load::interface::LoadServicePort;
use ryo_programs::load::types::{LoadedRules, ProgramParts, Programs};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes};
use std::collections::VecDeque;
use std::sync::{Mutex, PoisonError};

/// Builds a real `LoadServicePort` backed by the crate's test plan wiring.
pub(crate) fn real_loader(kit: impl Instruments) -> impl LoadServicePort {
    loader::load(kit)
}

/// Builds an empty [`LoadedRules`] value via [`Programs::from`].
#[must_use = "supply this empty LoadedRules value to a test double"]
pub(crate) fn empty_loaded_rules() -> LoadedRules {
    let words = catalog::dictionaries(Off);
    let mut dict = words.layer(&FrozenDictionary::default());
    let absent = words.reserve(&mut dict, TextBytes::from(&[][..]));
    let frozen = words.freeze(dict);
    LoadedRules {
        programs: Programs::from(ProgramParts {
            symbols: frozen,
            absent,
            catalogs: Vec::new(),
            rules: Vec::new(),
        }),
        refused: Vec::new(),
    }
}

/// Deterministic in-memory double of [`LoadOutboundPort`] with scripted FIFO results and call count.
#[derive(Debug, Default)]
pub(crate) struct LoadFake {
    scripted: Mutex<VecDeque<LoadedRules>>,
    groups_loaded: Mutex<usize>,
}

impl LoadFake {
    /// Builds a fake returning empty [`LoadedRules`] for every requested group.
    #[must_use = "exercise this load fake in tests"]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// Builds a fake returning `scripted` results in FIFO order before falling back to empty rules.
    #[must_use = "exercise this scripted load fake in tests"]
    pub(crate) fn scripted(scripted: Vec<LoadedRules>) -> Self {
        Self {
            scripted: Mutex::new(VecDeque::from(scripted)),
            groups_loaded: Mutex::new(0_usize),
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
    fn load(&self, groups: LoadGroups<'_>) -> super::super::types::LoadedRuleGroups {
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
        super::super::types::LoadedRuleGroups(out)
    }
}

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;
