//! The shared column declaration for a step.

use super::types::{ColumnNumber, ShapeColumn};
use std::sync::atomic::AtomicUsize;
use std::sync::{Arc, OnceLock};

/// Ordered columns; the optional index is derived entirely from the canonical slice.
pub(super) struct ColumnBacking {
    /// Canonical declarations, in original order.
    pub columns: Box<[ShapeColumn]>,
    /// Estimated sorting cost still to pay through recorded linear comparisons.
    pub remaining_scan_cost: AtomicUsize,
    /// Ordinals sorted by spelling and then by source position.
    pub ordered: OnceLock<Box<[ColumnNumber]>>,
}

/// Compact shapes retain just the canonical declaration. Wide ones can share a derived index.
pub(super) enum ShapeStorage {
    /// Small or empty schemas search the original declarations directly.
    Linear(Box<[ShapeColumn]>),
    /// A wide schema can share lookup work across its consumers.
    Indexed(Box<ColumnBacking>),
}

/// A shared schema, whose clones all use the same immutable column array.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Shape(Arc<ShapeStorage>);

impl std::fmt::Debug for ShapeStorage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        self.as_ref().fmt(f)
    }
}

impl PartialEq for ShapeStorage {
    fn eq(&self, other: &Self) -> bool {
        self.as_ref() == other.as_ref()
    }
}

impl Eq for ShapeStorage {}

impl std::hash::Hash for ShapeStorage {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        self.as_ref().hash(state);
    }
}

impl std::hash::Hash for Shape {
    fn hash<H>(&self, state: &mut H)
    where
        H: std::hash::Hasher,
    {
        self.0.as_ref().hash(state);
    }
}

impl AsRef<[ShapeColumn]> for ShapeStorage {
    fn as_ref(&self) -> &[ShapeColumn] {
        match self {
            Self::Linear(columns) => columns,
            Self::Indexed(backing) => &backing.columns,
        }
    }
}

impl From<Vec<ShapeColumn>> for Shape {
    fn from(columns: Vec<ShapeColumn>) -> Self {
        let columns = columns.into_boxed_slice();
        if columns.len() < super::constants::INDEXABLE_WIDTH {
            return Self(Arc::new(ShapeStorage::Linear(columns)));
        }
        let comparisons = usize::try_from(columns.len().ilog2()).unwrap_or_default() + 1;
        let remaining_scan_cost = AtomicUsize::new(columns.len().saturating_mul(comparisons));
        Self(Arc::new(ShapeStorage::Indexed(Box::new(ColumnBacking {
            columns,
            remaining_scan_cost,
            ordered: OnceLock::new(),
        }))))
    }
}

impl AsRef<ShapeStorage> for Shape {
    fn as_ref(&self) -> &ShapeStorage {
        &self.0
    }
}
