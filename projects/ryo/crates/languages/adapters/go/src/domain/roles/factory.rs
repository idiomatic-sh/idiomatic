//! Bind the worker's roles reader.

use super::interface::RolesServicePort;

/// Use the selected sibling reader for field and declaration classification.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    siblings: impl crate::domain::siblings::interface::SiblingsServicePort
    + Clone
    + Send
    + Sync
    + 'static,
) -> impl RolesServicePort + super::interface::ClassifyRoles + Clone + Send + Sync + 'static {
    super::service::RolesService::new(instruments, siblings)
}
