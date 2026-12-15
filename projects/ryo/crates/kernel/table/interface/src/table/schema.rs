//! The shared column declaration for a step.

use super::types::{ColumnNumber, Count, ShapeColumn};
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
        let Some(cost) = IndexBudget::from(Count::from(columns.len())).cost else {
            return Self(Arc::new(ShapeStorage::Linear(columns)));
        };
        let remaining_scan_cost = AtomicUsize::new(usize::from(cost));
        Self(Arc::new(ShapeStorage::Indexed(Box::new(ColumnBacking {
            columns,
            remaining_scan_cost,
            ordered: OnceLock::new(),
        }))))
    }
}

impl AsRef<[ShapeColumn]> for Shape {
    fn as_ref(&self) -> &[ShapeColumn] {
        self.0.as_ref().as_ref()
    }
}

impl std::borrow::Borrow<ShapeStorage> for Shape {
    fn borrow(&self) -> &ShapeStorage {
        &self.0
    }
}

/// Work of a single indexed lookup and the initial scan budget for a shared index.
pub(super) struct IndexBudget {
    /// Number of comparisons for an indexed lookup.
    pub comparisons: Count,
    /// Full indexing cost when representable and worthwhile.
    pub cost: Option<Count>,
}

impl From<Count> for IndexBudget {
    fn from(width: Count) -> Self {
        const {
            assert!(
                usize::BITS <= 255,
                "the bit width of a native index must fit one byte"
            );
        }
        let size = usize::from(width);
        let [bits, ..] = size.bit_width().to_le_bytes();
        let comparisons = usize::from(bits);
        let cost = if size < super::constants::INDEXABLE_WIDTH {
            None
        } else {
            size.checked_mul(comparisons).map(Count::from)
        };
        Self {
            comparisons: comparisons.into(),
            cost,
        }
    }
}
