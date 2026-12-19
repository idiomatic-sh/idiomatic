//! Bind one manifest plan to the provider and its recorder.
use super::interface::LinkedServicePort;
use super::interface::ManifestPlan;
use super::service::LinkedService;
use crate::connection::concepts::manifest::interface::ManifestServicePort;
use crate::project::concepts::project_entry::interface::ProjectEntryServicePort;
use crate::project::concepts::provider::interface::ProviderServicePort;
use core::fmt::Debug;

/// Bind one language's project engine.
pub fn new<P, D, M>(
    project: P,
    plan: D,
    manifests: M,
    entries: impl ProjectEntryServicePort,
) -> impl LinkedServicePort + Debug
where
    P: ProviderServicePort,
    M: ManifestServicePort,
    D: ManifestPlan<P, M> + Debug,
{
    LinkedService::new(
        project,
        plan,
        manifests.instruments().clone(),
        manifests,
        entries,
    )
}
