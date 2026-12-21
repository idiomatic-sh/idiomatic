//! The wiring of `scaffold`: the edge chooses each port's adapter and builds the service it calls. It only constructs.
//! Nothing here implements a port.

use std::sync::Arc;

use tastemaker_core::inbound::use_cases::scaffold::interface::ScaffoldUseCase;

/// The dependencies the caller supplies: the service the command calls.
pub(crate) struct WorkspaceScaffoldParts<S> {
    /// The service.
    pub service: S,
}

/// Wires the service from the supplied dependencies; it only constructs.
pub(crate) fn compose<S>(parts: WorkspaceScaffoldParts<S>) -> S
where
    S: ScaffoldUseCase,
{
    parts.service
}

/// Selects the production service.
pub(crate) fn build(
    store: &tastemaker_values::domain::files::types::DirectoryName,
) -> Result<impl ScaffoldUseCase, ryo::query::RegistrationError> {
    use tastemaker_core::inbound::use_cases::scaffold::use_case::ScaffoldUseCaseImpl;
    use tastemaker_core::outbound::{
        analysis, manifest, matching, packages, repository, templates,
    };

    let (linked, skipped) = crate::languages::for_command()?;
    Ok(compose(WorkspaceScaffoldParts {
        service: ScaffoldUseCaseImpl::new(
            Arc::new(repository::factory::disk(skipped, store.clone())),
            Arc::new(manifest::factory::toml()),
            Arc::new(packages::factory::path()),
            Arc::new(matching::factory::globset()),
            Arc::new(templates::factory::minijinja()),
            Arc::new(analysis::factory::ryo_inline(
                linked,
                analysis::types::Memory::Machine,
            )),
        ),
    }))
}
