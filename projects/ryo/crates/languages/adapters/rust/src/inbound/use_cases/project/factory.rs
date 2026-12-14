//! Bind Rust's project services to the selected link state.

use super::use_case::ProjectUseCaseImpl;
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
use crate::types::ProjectPorts;
use ryo_language::{Instruments, RootPath};

/// Construct the project use case with the caller's environment and numbering policy.
pub(crate) fn new<A, B, C, D, E, F, G, H, J, M, P, S, K, N, I, O, Repo, L>(
    env: ProjectPorts<A, B, C, D, E, F, G, H, J, M, P, S, K, N, I, O>,
    listing: L,
) -> impl ryo_language::project::interface::ProjectUseCase<
    Derived = crate::domain::links::types::Linked,
    PerFile = ryo_language::NoPerFileProject,
>
where
    A: PackageIndex + Send + Sync,
    B: SelectProject + Send + Sync,
    C: ReadPackages + Send + Sync,
    D: crate::domain::paths::interface::Paths + Send + Sync,
    E: crate::domain::links::interface::Links + Send + Sync,
    F: crate::domain::conditions::interface::Batch + Send + Sync,
    G: ryo_language::ProjectContext + Send + Sync,
    H: MergeLinks + Send + Sync,
    J: ManifestsServicePort + Send + Sync,
    M: ManifestPort,
    P: PatternMatchingPort,
    S: JobSchedulingPort,
    K: ConditionsPort,
    N: NotesPort,
    I: Instruments,
    O: Fn(&RootPath) -> Repo + Send + Sync,
    Repo: RepositoryPort,
    L: LinkState,
{
    ProjectUseCaseImpl::new(env, listing)
}
