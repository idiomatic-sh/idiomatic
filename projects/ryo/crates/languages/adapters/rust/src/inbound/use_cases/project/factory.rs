//! Bind Rust's project services to the selected link state.

use super::use_case::{ProjectPorts, ProjectUseCaseImpl};
use crate::domain::link_state::interface::LinkState;

use crate::domain::links::interface::MergeLinks;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::package_index::interface::PackageIndex;
use crate::domain::packages::interface::ReadPackages;
use crate::domain::paths::interface::SelectProject;
use crate::outbound::conditions::interface::ConditionsPort;
use crate::outbound::job_scheduling::interface::JobSchedulingPort;
use crate::outbound::manifest::interface::ManifestPort;
use crate::outbound::notes::interface::NotesPort;
use crate::outbound::pattern_matching::interface::PatternMatchingPort;
use crate::outbound::repository::interface::RepositoryPort;
use crate::types::RustProjectInputs;
use ryo_language::{Instruments, RootPath};

/// Construct the project use case with the caller's environment and numbering policy.
pub(crate) fn new(
    env: impl ProjectPorts,
    listing: impl LinkState,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::links::types::Linked,
    PerFile = ryo_language::NoPerFileProject,
> {
    ProjectUseCaseImpl::new(env, listing)
}

impl<
    Indexer,
    Selector,
    Reader,
    Paths,
    Links,
    Platforms,
    Context,
    Merger,
    Roles,
    Manifest,
    Matching,
    Scheduler,
    Conditions,
    Notes,
    Kit,
    Open,
    Repo,
> ProjectPorts
    for RustProjectInputs<
        Indexer,
        Selector,
        Reader,
        Paths,
        Links,
        Platforms,
        Context,
        Merger,
        Roles,
        Manifest,
        Matching,
        Scheduler,
        Conditions,
        Notes,
        Kit,
        Open,
    >
where
    Indexer: PackageIndex + Send + Sync,
    Selector: SelectProject + Send + Sync,
    Reader: ReadPackages + Send + Sync,
    Paths: crate::domain::paths::interface::Paths + Send + Sync,
    Links: crate::domain::links::interface::Links + Send + Sync,
    Platforms: crate::domain::conditions::interface::Batch + Send + Sync,
    Context: ryo_language::ProjectContext + Send + Sync,
    Merger: MergeLinks + Send + Sync,
    Roles: ManifestsServicePort + Send + Sync,
    Manifest: ManifestPort,
    Matching: PatternMatchingPort,
    Scheduler: JobSchedulingPort,
    Conditions: ConditionsPort,
    Notes: NotesPort,
    Kit: Instruments,
    Open: Fn(&RootPath) -> Repo + Send + Sync,
    Repo: RepositoryPort,
{
    type ManifestRoles = Roles;
    type Manifest = Manifest;
    type Matching = Matching;
    type Scheduler = Scheduler;
    type Conditions = Conditions;
    type Notes = Notes;
    type Indexer = Indexer;
    type Selector = Selector;
    type PackageReader = Reader;
    type Merger = Merger;
    type Kit = Kit;

    fn manifest(&self) -> &Self::Manifest {
        &self.manifest
    }

    fn open_repository(&self, root: &RootPath) -> impl RepositoryPort {
        (self.open_repository)(root)
    }

    fn matching(&self) -> &Self::Matching {
        &self.matching
    }

    fn scheduler(&self) -> &Self::Scheduler {
        &self.scheduler
    }

    fn conditions(&self) -> &Self::Conditions {
        &self.conditions
    }

    fn notes(&self) -> &Self::Notes {
        &self.notes
    }

    fn selector(&self) -> &Self::Selector {
        &self.selector
    }

    fn manifest_roles(&self) -> &Self::ManifestRoles {
        &self.manifest_roles
    }

    type Paths = Paths;
    fn paths(&self) -> &Self::Paths {
        &self.paths
    }
    type Links = Links;
    fn links(&self) -> &Self::Links {
        &self.links
    }
    type Platforms = Platforms;
    fn platforms(&self) -> &Self::Platforms {
        &self.platforms
    }
    type ProjectContext = Context;
    fn context(&self) -> &Self::ProjectContext {
        &self.context
    }
    fn package_reader(&self) -> &Self::PackageReader {
        &self.package_reader
    }

    fn indexer(&self) -> &Self::Indexer {
        &self.indexer
    }

    fn merger(&self) -> &Self::Merger {
        &self.merger
    }

    fn instruments(&self) -> &Self::Kit {
        &self.instruments
    }
}
