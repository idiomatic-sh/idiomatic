//! Bind Rust's project services to the selected link state.
use super::use_case::ProjectUseCaseImpl;
use crate::domain::conditions::interface::ConditionsServicePort as Batch;
use crate::domain::link_state::interface::LinkStateServicePort as LinkState;
use crate::domain::links::interface::LinksServicePort as LinksPort;
use crate::domain::links::types::Linked;
use crate::domain::manifests::interface::ManifestsServicePort;
use crate::domain::package_index::interface::PackageIndexServicePort as PackageIndex;
use crate::domain::packages::interface::PackagesServicePort as ReadPackages;
use crate::domain::paths::interface::PathsServicePort as PathsPort;
use crate::outbound::conditions::interface::ConditionsOutboundPort;
use crate::outbound::job_scheduling::interface::JobSchedulingOutboundPort;
use crate::outbound::manifest::interface::ManifestOutboundPort;
use crate::outbound::notes::interface::NotesOutboundPort;
use crate::outbound::pattern_matching::interface::PatternMatchingOutboundPort;
use crate::outbound::repository::interface::RepositoryOutboundPort;
use crate::types::{RustProjectAdapters, RustProjectInputs};
use ryo_language::Instruments;
use ryo_language::author::concepts::project_context::interface::ProjectContextServicePort;
use ryo_language::author::types::RootPath;
use ryo_language::project::concepts::provider::interface::ProviderServicePort;
use ryo_language::project::concepts::provider::types::NoPerFileReader as NoPerFileProject;

/// Construct the project use case with the caller's environment and numbering policy.
pub(crate) fn new<
    Indexer,
    Reader,
    Paths,
    Links,
    Platforms,
    Context,
    Roles,
    Manifest,
    Matching,
    Scheduler,
    Conditions,
    Notes,
    Kit,
    Open,
    Repo,
    L,
>(
    env: RustProjectInputs<Indexer, Reader, Paths, Links, Platforms, Context, Roles>,
    adapters: RustProjectAdapters<Manifest, Matching, Scheduler, Conditions, Notes, Kit, Open>,
    listing: L,
) -> impl ProviderServicePort<Derived = Linked, PerFile = NoPerFileProject>
where
    L: LinkState,
    Indexer: PackageIndex + Send + Sync,
    Reader: ReadPackages + Send + Sync,
    Paths: PathsPort + Send + Sync,
    Links: LinksPort + Send + Sync,
    Platforms: Batch + Send + Sync,
    Context: ProjectContextServicePort + Send + Sync,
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
    ProjectUseCaseImpl::new(env, adapters, listing)
}
