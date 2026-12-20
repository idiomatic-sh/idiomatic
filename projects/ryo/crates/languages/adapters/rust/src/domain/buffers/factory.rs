//! Select the bounded Rust storage policy.
use super::interface::BuffersServicePort;
use super::service::BuffersService;
use crate::domain::file_view::interface::FileViewServicePort;
use crate::domain::file_view::types::RustScratch;
use crate::domain::model::interface::ModelServicePort;
use ryo_language::Instruments;
/// Bind a reset policy and its recorder to a worker's own storage.
pub(crate) fn new(
    instruments: impl Instruments,
    state: RustScratch,
    files: impl FileViewServicePort + Send + 'static,
    model: impl ModelServicePort + Send + 'static,
) -> impl BuffersServicePort {
    BuffersService::new(instruments, state, files, model)
}
