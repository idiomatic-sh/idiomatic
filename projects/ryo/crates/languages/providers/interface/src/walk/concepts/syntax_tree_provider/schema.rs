//! Conversions and pure data records backing `syntax_tree_provider`.

use super::types::ProviderIdentity;
use crate::NameText;
use core::fmt::{Display, Formatter, Result as FmtResult};

impl Display for ProviderIdentity {
    fn fmt(&self, formatter: &mut Formatter<'_>) -> FmtResult {
        formatter.write_str(&self.0)
    }
}

impl From<&str> for ProviderIdentity {
    #[inline]
    fn from(value: &str) -> Self {
        Self(value.to_owned().into_boxed_str())
    }
}

impl From<String> for ProviderIdentity {
    #[inline]
    fn from(value: String) -> Self {
        Self(value.into_boxed_str())
    }
}

impl From<NameText<'_>> for ProviderIdentity {
    #[inline]
    fn from(value: NameText<'_>) -> Self {
        Self(value.0.to_owned().into_boxed_str())
    }
}

/// Target minimum byte size for synthesized source documents.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct MinByteTarget(pub(super) usize);

/// Number of repeated `unit` entries in a synthesized document.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct DocRepeatCount(pub(super) usize);

/// Synthesized UTF-8 source document owned by the harness.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SourceDocument(pub(super) String);

/// Borrowed UTF-8 source snippet passed to walk helpers.
#[cfg(any(test, feature = "testing"))]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct SourceSnippet<'a>(pub(super) &'a str);
