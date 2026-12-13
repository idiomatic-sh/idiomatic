//! The `link_state` service: what the language hands from its resolving of the project to the readers of the manifests' relations: what
//! the manifests declared, read in process on every run. Nothing of it is kept for another run.

use crate::domain::packages::types::{Located, Packages};
use crate::domain::paths::types::RepoPath;
use std::collections::BTreeMap;
/// Resolves manifest numbers using the reader's worker.
#[derive(Debug)]
pub(crate) struct LinkStateService<'i, I> {
    /// The provider's selected worker.
    instruments: &'i I,
}

impl<'i, I> LinkStateService<'i, I> {
    /// Bind the worker that requested the relation.
    pub(crate) const fn new(instruments: &'i I) -> Self {
        Self { instruments }
    }
}

impl<I: ryo_language::Instruments> super::interface::LinkState for LinkStateService<'_, I> {
    fn located_of(
        &self,
        listed: &BTreeMap<RepoPath, ryo_language::FileId>,
        packages: &Packages,
    ) -> Located {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LinkStateService.located_of)
            )),
            || Located {
                packages: packages.clone(),
                listed: listed.clone(),
            },
        )
    }
}
