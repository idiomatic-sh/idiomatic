//! The `link_state` service: what the language hands from its resolving of the project to the readers of the manifests' relations: what
//! the manifests declared, read in process on every run. Nothing of it is kept for another run.

use crate::domain::packages::interface::Packages as _;
use crate::domain::packages::service::PackagesService;
use crate::domain::packages::types::{Located, Packages};
use ryo_language::FilePath;

/// What the manifests declared, with the number of the file of each manifest they name.
#[must_use = "discarding the returned value drops computed data"]
fn located_of(files: &[FilePath], packages: &Packages) -> Located {
    let listed = PackagesService.numbered(files, packages);
    Located {
        packages: packages.clone(),
        listed,
    }
}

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
    fn located_of(&self, files: &[FilePath], packages: &Packages) -> Located {
        self.instruments.measure(
            ryo_language::PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(LinkStateService.located_of)
            )),
            || located_of(files, packages),
        )
    }
}
