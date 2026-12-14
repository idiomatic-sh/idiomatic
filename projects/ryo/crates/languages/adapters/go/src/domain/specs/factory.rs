//! Bind the worker's specs reader once.

use super::interface::WriteResolutions;
use crate::domain::go_names::interface::GoNames;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl GoNames + Send + Sync + 'static,
) -> impl WriteResolutions + Send + Sync + 'static {
    super::service::ResolutionWriter::new(instruments, names)
}
