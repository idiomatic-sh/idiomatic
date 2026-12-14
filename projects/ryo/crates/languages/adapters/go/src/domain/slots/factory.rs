//! Bind the worker's slots reader once.

use super::interface::Slots;
use crate::domain::go_names::interface::GoNames;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl GoNames + Send + Sync + 'static,
) -> impl Slots + Send + Sync + 'static {
    super::service::SlotsService::new(instruments, names)
}
