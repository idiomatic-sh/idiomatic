//! The wiring of `check`: the edge chooses each port's adapter and builds the service it calls. It only constructs.
//! Nothing here implements a port.

use std::sync::Arc;

use tastemaker_core::inbound::use_cases::check::interface::CheckUseCase;
use tastemaker_core::inbound::use_cases::validate::interface::ValidateUseCase;

/// The dependencies the caller supplies: the service the command calls, and the `validate` it proves with first.
pub(crate) struct WorkspaceCheckParts<S, V> {
    /// The service.
    pub service: S,
    /// What proves every definition before the check.
    pub validate: V,
}

/// Wires the services from the supplied dependencies; it only constructs.
pub(crate) fn compose<S, V>(parts: WorkspaceCheckParts<S, V>) -> (S, V)
where
    S: CheckUseCase,
    V: ValidateUseCase,
{
    (parts.service, parts.validate)
}

/// Selects the production service over the stores `connections` opened: the disk, TOML, path packages, ryo over the
/// languages this build links, the first keeping its cache in the workspace's unless under `-n/--dry-run`, the postcard store of
/// `build`, blake3, globset and minijinja; and `validate` over the same adapters, wired as `validate` wires it.
pub(crate) fn build(
    store: &tastemaker_values::domain::files::types::DirectoryName,
    connections: &super::connections::WorkspaceCheckConnections,
) -> Result<(impl CheckUseCase + use<>, impl ValidateUseCase + use<>), ryo::query::RegistrationError>
{
    use tastemaker_core::inbound::use_cases::check::use_case::{CheckPorts, CheckUseCaseImpl};
    use tastemaker_core::inbound::use_cases::validate::use_case::{
        ValidatePorts, ValidateUseCaseImpl,
    };
    use tastemaker_core::outbound::{
        analysis, check_store, digest, manifest, matching, packages, repository, templates,
        validate_store,
    };

    // Build the linked language bundle once and share it across repository skip discovery and analysis adapters.
    let (linked, skipped) = crate::languages::for_command()?;
    let repository: Arc<dyn repository::interface::RepositoryPort> =
        Arc::new(repository::factory::disk(skipped.clone(), store.clone()));
    // Ryo uses the scheduler's worker count to size its own linter pool. One worker runs inline.
    let pool = tastemaker_core::outbound::scheduler::factory::pool(connections.workers);
    let scheduler: Arc<dyn tastemaker_core::outbound::scheduler::interface::SchedulerPort> =
        Arc::new(tastemaker_core::outbound::scheduler::factory::rayon(
            pool.clone(),
        ));
    let digest: Arc<dyn digest::interface::DigestPort> = Arc::new(digest::factory::blake3());
    let matching: Arc<dyn matching::interface::MatchingPort> =
        Arc::new(matching::factory::globset());
    // The check's lint call keeps its work in the store's directory, unless under `-n/--dry-run`; the lint call that judges
    // the counts and pairs, and each scenario's, keep nothing and run inline so none rewrites what the check kept or spawns extra pools.
    let analysis: Arc<dyn analysis::interface::AnalysisPort> =
        Arc::new(analysis::factory::ryo_kept(
            linked.clone(),
            analysis::types::AnalysisSettings {
                pool,
                memory: analysis::types::Memory::Machine,
            },
            &connections.store,
        ));
    let inline: Arc<dyn analysis::interface::AnalysisPort> = Arc::new(
        analysis::factory::ryo_inline(linked, analysis::types::Memory::Machine),
    );
    let reporting = Arc::new(
        tastemaker_core::application::reporting::service::ReportingService::new(
            Arc::clone(&scheduler),
            Arc::clone(&matching),
            Arc::clone(&digest),
        ),
    );
    // Each scenario's project is written in memory, and the report of its check reads it there.
    let fixtures: Arc<dyn repository::interface::RepositoryPort> =
        Arc::new(repository::factory::memory(skipped, store.clone()));
    let fixture_reporting = Arc::new(
        tastemaker_core::application::reporting::service::ReportingService::new(
            Arc::clone(&scheduler),
            Arc::clone(&matching),
            Arc::clone(&digest),
        ),
    );
    // One proofs store for the validation and the check that consults it: under `-n/--dry-run` it keeps the proofs in
    // memory only, and the check reads there what the validation just proved.
    let proofs: Arc<dyn validate_store::interface::ValidateStorePort> =
        Arc::new(validate_store::factory::postcard(&connections.store));
    Ok(compose(WorkspaceCheckParts {
        validate: ValidateUseCaseImpl::new(ValidatePorts {
            scheduler: Arc::clone(&scheduler),
            reporting: fixture_reporting,
            repository: Arc::clone(&repository),
            fixtures,
            settings: connections.store.clone(),
            manifest: Arc::new(manifest::factory::toml()),
            packages: Arc::new(packages::factory::path()),
            analysis: Arc::clone(&inline),
            store: Arc::clone(&proofs),
            digest: Arc::clone(&digest),
            matching: Arc::clone(&matching),
            templates: Arc::new(templates::factory::minijinja()),
        }),
        service: CheckUseCaseImpl::new(CheckPorts {
            reporting,
            repository,
            manifest: Arc::new(manifest::factory::toml()),
            packages: Arc::new(packages::factory::path()),
            analysis,
            counting: inline,
            store: Arc::new(check_store::factory::postcard(&connections.store)),
            proofs,
            digest,
            matching,
            templates: Arc::new(templates::factory::minijinja()),
        }),
    }))
}
