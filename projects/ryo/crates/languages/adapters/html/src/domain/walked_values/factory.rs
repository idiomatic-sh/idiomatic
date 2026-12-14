//! Construct the HTML relation writers behind their contract.

use super::interface::WalkedValuesServicePort;
use crate::domain::file_view::interface::FileViewServicePort;

/// Share one choice of file view and recorder across the worker's relation writers.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
    view: impl FileViewServicePort + Clone + Send + Sync + 'static,
) -> impl WalkedValuesServicePort + Clone + Send + Sync + 'static {
    super::service::WalkedValuesService::new(instruments, view)
}
