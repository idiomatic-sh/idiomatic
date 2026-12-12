//! Bound binding relation writer.

/// Whole-file binding relations selected at link time.
#[derive(Debug)]
pub(crate) struct BindingWriter<I> {
    /// Measuring kit supplied by the provider.
    pub(crate) instruments: I,
}
