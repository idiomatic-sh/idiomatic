//! Data types owned by the `pattern_matching` outbound port.

use crate::domain::paths::types::Matching;

/// Ordered match outcomes returned by compiling one pattern against a batch of names.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct PatternMatches(pub(crate) Vec<Matching>);
