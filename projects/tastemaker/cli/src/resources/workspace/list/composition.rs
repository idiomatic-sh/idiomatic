//! The wiring of `list`: the edge chooses each port's adapter and builds the service it calls. It only constructs.
//! Nothing here implements a port.

use std::sync::Arc;

use tastemaker_core::inbound::use_cases::list::interface::ListUseCase;

/// The dependencies the caller supplies: the service the command calls.
pub(crate) struct WorkspaceListParts<S> {
    /// The service.
    pub service: S,
}

/// Wires the service from the supplied dependencies; it only constructs.
pub(crate) fn compose<S>(parts: WorkspaceListParts<S>) -> S
where
    S: ListUseCase,
{
    parts.service
}

/// Selects the production service.
pub(crate) fn build(
    store: &tastemaker_values::domain::files::types::DirectoryName,
) -> Result<impl ListUseCase, ryo::query::RegistrationError> {
    use tastemaker_core::inbound::use_cases::list::use_case::ListUseCaseImpl;
    use tastemaker_core::outbound::{analysis, manifest, packages, repository};

    let (linked, skipped) = crate::languages::for_command()?;
    Ok(compose(WorkspaceListParts {
        service: ListUseCaseImpl::new(
            Arc::new(repository::factory::disk(skipped, store.clone())),
            Arc::new(manifest::factory::toml()),
            Arc::new(packages::factory::path()),
            Arc::new(analysis::factory::ryo_inline(
                linked,
                analysis::types::Memory::Machine,
            )),
        ),
    }))
}
