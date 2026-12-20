//! Outcome collections returned by lazy file fact fills.

use crate::connection::errors::WalkError;
use crate::connection::types::FileRows;

/// Ordered per-relation outcomes produced by a named-fill batch.
#[repr(transparent)]
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NamedFillOutcomes(pub Vec<Result<FileRows, WalkError>>);
