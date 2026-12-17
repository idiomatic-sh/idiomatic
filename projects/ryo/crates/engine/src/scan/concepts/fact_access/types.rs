//! No language model exists on the unclaimed-file path.

/// A file evaluated without a provider can never lend facts or a writable output.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoFactReader {}
