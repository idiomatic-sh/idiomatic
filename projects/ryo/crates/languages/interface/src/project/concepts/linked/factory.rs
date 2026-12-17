//! Bind one manifest plan to the provider and its recorder.
use super::interface::LinkedServicePort;
use super::interface::ManifestPlan;
use super::service::LinkedService;
use crate::connection::concepts::manifest::interface::ManifestServicePort;
use crate::project::concepts::project_entry::interface::ProjectEntryServicePort;
use crate::project::concepts::provider::interface::ProviderServicePort;
use core::fmt::Debug;
use instrumentation::Instruments;

/// Bind one language's project engine.
pub fn new<P, I, D, M>(
    project: P,
    plan: D,
    instruments: I,
    manifests: M,
    entries: impl ProjectEntryServicePort,
) -> impl LinkedServicePort + Debug
where
    P: ProviderServicePort,
    I: Instruments,
    M: ManifestServicePort<Kit = I>,
    D: ManifestPlan<P, M> + Debug,
{
    LinkedService::new(project, plan, instruments, manifests, entries)
}
