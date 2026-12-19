//! The `link_state` service: what the language hands from its resolving of the project to the readers of the manifests' relations: what
//! the manifests declared, read in process on every run. Nothing of it is kept for another run.
use super::interface::LinkStateServicePort;
use crate::domain::packages::types::{Located, Packages};
use crate::domain::paths::types::RepoPath;
use ryo_language::FileId;
use ryo_language::Instruments;
use ryo_language::PointName;
use ryo_language::author::types::FilePath;
use std::collections::BTreeSet;

/// Resolves manifest numbers using the reader's worker.
#[derive(Debug)]
pub(super) struct LinkStateService<I> {
    /// The provider's selected worker.
    instruments: I,
}

impl<I: Instruments> LinkStateService<I> {
    /// Bind the worker that requested the relation.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> LinkStateServicePort for LinkStateService<I> {
    fn located_of(
        &self,
        files: &[FilePath],
        names: BTreeSet<RepoPath>,
        packages: Packages,
    ) -> Located {
        self.instruments.measure(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LinkStateService.located_of)
            )),
            || {
                // Sorted names give unlisted manifests their stable suffix after the supplied files.
                let mut next = files.len();
                let listed = names
                    .into_iter()
                    .map(|name| {
                        let index = files
                            .binary_search_by(|file| file.as_ref().cmp(&*name.0))
                            .unwrap_or_else(|_| {
                                let assigned = next;
                                next += 1;
                                assigned
                            });
                        (name, FileId::from(u32::try_from(index).unwrap_or(u32::MAX)))
                    })
                    .collect();
                Located {
                    packages,
                    listed: Some(listed),
                }
            },
        )
    }
}
