//! Bind the worker's roles reader.
use super::interface::RolesServicePort;
use super::service::RolesService;
use crate::domain::siblings::interface::SiblingsServicePort;
use ryo_language::Instruments;

/// Use the selected sibling reader for field and declaration classification.
pub(crate) fn new(
    instruments: impl Instruments,
    siblings: impl SiblingsServicePort + Clone + Send + Sync + 'static,
) -> impl RolesServicePort + Clone + Send + Sync + 'static {
    RolesService::new(instruments, siblings)
}
