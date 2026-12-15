//! Construct a worker's expression child reader.
use super::interface::NodeCategoriesServicePort;
use super::service::NodeCategoriesService;
use ryo_language::Instruments;

/// Bind the classifier to the worker recorder.
pub(crate) fn new(
    instruments: impl Instruments,
) -> impl NodeCategoriesServicePort + Send + Sync + 'static {
    NodeCategoriesService::new(instruments)
}
