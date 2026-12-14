//! Bind the worker's signatures reader once.

use super::interface::SignaturesServicePort;
use crate::domain::go_names::interface::GoNames;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl GoNames + Clone + Send + Sync + 'static,
) -> impl SignaturesServicePort + super::interface::WriteSignatures + Clone + Send + Sync + 'static
{
    super::service::SignaturesService::new(instruments, names)
}
