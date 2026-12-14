//! Bind the worker's signatures reader once.

use super::interface::WriteSignatures;
use crate::domain::go_names::interface::GoNames;

/// Build the reader with the caller's instruments and syntax services.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    names: impl GoNames + Send + Sync + 'static,
) -> impl WriteSignatures + Send + Sync + 'static {
    super::service::SignatureWriter::new(instruments, names)
}
