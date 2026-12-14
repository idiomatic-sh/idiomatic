//! Bind the worker's definitions reader once.

use super::interface::Definitions;
use crate::domain::assignments::interface::WriteStatements;
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::go_names::interface::{GoNames, StringTokenServicePort};
use crate::domain::roles::interface::RolesServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::signatures::interface::SignaturesServicePort;
use crate::domain::specs::interface::SpecsServicePort;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl GoNames + Send + Sync + 'static,
    tokens: impl StringTokenServicePort + Send + Sync + 'static,
    statements: impl WriteStatements + Send + Sync + 'static,
    readers: DeclarationReaders<
        impl RolesServicePort + Send + Sync + 'static,
        impl ScopesServicePort + Send + Sync + 'static,
        impl SignaturesServicePort + Send + Sync + 'static,
        impl SpecsServicePort + Send + Sync + 'static,
    >,
) -> impl Definitions + Send + Sync + 'static {
    super::service::DefinitionsService::new(instruments, names, tokens, statements, readers)
}
