//! Worker-bound expression shape projection.

/// Writes one batch with the worker's instruments.
#[derive(Debug)]
pub(crate) struct ExpressionShapeWriter<'i, I> {
    /// Kit selected when linking the provider.
    pub(crate) instruments: &'i I,
}
