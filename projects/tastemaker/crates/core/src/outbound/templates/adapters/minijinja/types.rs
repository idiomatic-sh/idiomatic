//! The types of the minijinja templates adapter: plain data, public fields and derives, with no constructor and no inherent impl.

/// Bytes accumulated while rendering a single template.
#[derive(Debug, Default)]
pub(super) struct RenderedBuffer(pub Vec<u8>);

/// Maximum byte length permitted for a single rendered template.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ByteLimit(pub usize);

/// Whether a bounded template render stayed within its byte cap.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum OutputStatus {
    /// Rendered bytes stayed at or below the cap.
    Within,
    /// A write attempted to exceed the cap and was refused.
    Exceeded,
}
