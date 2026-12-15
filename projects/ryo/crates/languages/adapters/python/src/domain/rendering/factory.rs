//! Construct the rendering component for one worker.

/// Bind the renderer to this parser's spelling.
pub(crate) const fn new<I, V>(spelling: V, kit: I) -> super::service::RenderingService<I, V>
where
    V: crate::domain::model_names::interface::NameBatchServicePort,
{
    super::service::RenderingService::new(spelling, kit)
}
