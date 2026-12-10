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

/// Stateless service implementing `LinkState`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct LinkStateService;

impl super::interface::LinkState for LinkStateService {
    fn located_of(&self, files: &[FilePath], packages: &Packages) -> Located {
        located_of(files, packages)
    }
}
