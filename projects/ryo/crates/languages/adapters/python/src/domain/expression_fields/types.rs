//! State for expression field projection.

/// Expression projection bound to the worker walking this file.
#[derive(Debug)]
pub(crate) struct ExpressionFieldWriter<'i, I> {
    /// Shared by ordinary expressions and embedded annotations.
    pub(crate) instruments: &'i I,
}
