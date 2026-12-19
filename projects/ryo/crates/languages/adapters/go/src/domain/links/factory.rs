//! Select the Go package resolver.
use super::interface::LinksServicePort;
use super::service::LinksService;
use crate::domain::modules::interface::ModulesServicePort;
use ryo_language::Instruments;
/// Retain the module policy used for ownership and imports.
pub(crate) fn new(
    instruments: impl Instruments,
    modules: impl ModulesServicePort,
) -> impl LinksServicePort {
    LinksService::new(instruments, modules)
}
