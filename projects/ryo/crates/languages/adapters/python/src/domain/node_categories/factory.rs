//! Construct a worker's expression child reader.

/// Bind the classifier to the worker recorder.
pub(crate) fn new(
    instruments: impl ryo_language::Instruments,
) -> impl super::interface::NodeCategoriesServicePort + Send + Sync + 'static {
    super::service::NodeCategoriesService::new(instruments)
}
