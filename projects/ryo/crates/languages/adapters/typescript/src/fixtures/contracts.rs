//! The contracts of the language over its own ports, for this provider's own unit tests.

use super::contract::QuietKit;
use crate::domain::manifests::interface::ProjectRows;

/// Root-selected readers in the quiet project fixture.
pub(crate) type QuietReaders = crate::ProjectReaders<QuietKit, ryo_language::SymbolTableService>;
use ryo_language::project::interface::ProjectUseCase;

/// Builds the concrete `WalkUseCase` over TypeScript's real ports and quiet instruments.
#[must_use = "caller walks TypeScript files through this use case"]
pub(crate) fn walk() -> impl ryo_language::walk::interface::WalkUseCase<Instruments = QuietKit> {
    crate::build_walk(QuietKit, ryo_language::KeysService)
}

/// Builds the concrete `ProjectUseCase` with all four TypeScript manifest adapters.
#[must_use = "caller resolves TypeScript project manifests through this use case"]
pub(crate) fn project() -> impl ProjectUseCase<Derived = ProjectRows<QuietReaders>> {
    crate::build_project(QuietKit, ryo_language::SymbolTableService)
}
