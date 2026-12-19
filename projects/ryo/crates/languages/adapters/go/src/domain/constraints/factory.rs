//! Bind the build directive reader to the chosen worker.

use super::interface::ConstraintsServicePort;
use super::service::ConstraintsService;
use crate::domain::go_names::interface::GoNamesServicePort;
use ryo_language::Instruments;
/// Classify and project header comments with the worker recorder.
pub(crate) fn new(
    instruments: impl Instruments,
    names: impl GoNamesServicePort + Send + Sync + 'static,
) -> impl ConstraintsServicePort + Send + Sync + 'static {
    ConstraintsService::new(instruments, names)
}
