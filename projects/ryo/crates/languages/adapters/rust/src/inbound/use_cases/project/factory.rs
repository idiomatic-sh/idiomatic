//! Bind Rust's project services to the selected link state.
use super::use_case::{ProjectPorts, ProjectUseCaseImpl};
use crate::domain::conditions::interface::Batch;
use crate::domain::link_state::interface::LinkState;
use crate::domain::links::interface::{Links as LinksPort, MergeLinks};
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::package_index::interface::PackageIndex;
use crate::domain::packages::interface::ReadPackages;
use crate::domain::paths::interface::{Paths as PathsPort, SelectProject};
use crate::outbound::conditions::interface::ConditionsOutboundPort;
use crate::outbound::job_scheduling::interface::JobSchedulingOutboundPort;
use crate::outbound::manifest::interface::ManifestOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort;
use crate::outbound::repository::interface::RepositoryOutboundPort;
use crate::types::RustProjectInputs;
use ryo_language::project::interface::ProjectUseCase;
use ryo_language::{Instruments, NoPerFileProject, ProjectContextServicePort, RootPath};

/// Construct the project use case with the caller's environment and numbering policy.
pub(crate) fn new(
    env: impl ProjectPorts,
    listing: impl LinkState,
) -> impl ProjectUseCase<Derived = Linked, PerFile = NoPerFileProject> {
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
    Paths: PathsPort + Send + Sync,
    Links: LinksPort + Send + Sync,
    Platforms: Batch + Send + Sync,
    Context: ProjectContextServicePort + Send + Sync,
    Merger: MergeLinks + Send + Sync,
    Roles: ManifestsServicePort + Send + Sync,
    Manifest: ManifestOutboundPort,
    Matching: PatternMatchingOutboundPort,
    Scheduler: JobSchedulingOutboundPort,
    Conditions: ConditionsOutboundPort,
    Notes: NotesOutboundPort,
    Kit: Instruments,
    Open: Fn(&RootPath) -> Repo + Send + Sync,
    Repo: RepositoryOutboundPort,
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

    fn open_repository(&self, root: &RootPath) -> impl RepositoryOutboundPort {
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
    type Context = Context;
    fn context(&self) -> &Self::Context {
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
