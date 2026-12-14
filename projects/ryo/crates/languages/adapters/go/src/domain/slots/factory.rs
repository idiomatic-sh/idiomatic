//! Bind the worker's slots reader once.

use super::interface::Slots;
use crate::domain::definitions::types::DeclarationReaders;
use crate::domain::go_names::interface::GoNames;
use crate::domain::roles::interface::RolesServicePort;
use crate::domain::scopes::interface::ScopesServicePort;
use crate::domain::signatures::interface::SignaturesServicePort;
use crate::domain::specs::interface::SpecsServicePort;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl GoNames + Send + Sync + 'static,
    readers: DeclarationReaders<
        impl RolesServicePort + Send + Sync + 'static,
        impl ScopesServicePort + Send + Sync + 'static,
        impl SignaturesServicePort + Send + Sync + 'static,
        impl SpecsServicePort + Send + Sync + 'static,
    >,
) -> impl Slots + Send + Sync + 'static {
    super::service::SlotsService::new(instruments, names, readers)
}
