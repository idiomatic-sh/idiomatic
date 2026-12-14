//! Bind the worker's specs reader once.

use super::interface::SpecsServicePort;
use crate::domain::go_names::interface::GoNames;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl GoNames + Clone + Send + Sync + 'static,
) -> impl SpecsServicePort + super::interface::WriteResolutions + Clone + Send + Sync + 'static {
    super::service::SpecsService::new(instruments, names)
}
