//! Pure value wrappers and session context types owned by `syntax_tree_provider`.

/// Behavioral identity digest string (parser dialect/version/settings) hashed into
/// warm-cache fingerprints so differently configured providers never collide.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(transparent)]
pub struct ProviderIdentity(pub Box<str>);

impl AsRef<str> for ProviderIdentity {
    #[inline]
    fn as_ref(&self) -> &str {
        &self.0
    }
}

impl From<Box<str>> for ProviderIdentity {
    #[inline]
    fn from(value: Box<str>) -> Self {
        Self(value)
    }
}

/// Bundled zero-allocation mutable session state passed when opening a provider session.
#[derive(Debug)]
pub struct TreeSessionContext<'a, C, S> {
    /// Downstream engine consumer receiving the live native syntax tree.
    pub consumer: &'a mut C,
    /// Worker-local reusable parser storage retained across files.
    pub storage: &'a mut S,
}

/// Source document length in bytes as a validated `u32`.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct SourceLength(pub(super) u32);

/// Source byte offset extracted from a `ByteSpan`.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct ContractByteOffset(pub(super) u32);

/// Validated half-open byte span bounds `(start, end)`.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SpanBounds {
    /// Inclusive start byte offset.
    pub(super) start: ContractByteOffset,
    /// Exclusive end byte offset.
    pub(super) end: ContractByteOffset,
}
