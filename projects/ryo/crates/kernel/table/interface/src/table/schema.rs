//! The shared column declaration for a step.

use super::types::{Count, NameText, ShapeColumn};
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicUsize, Ordering};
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
pub struct Shape(pub(super) Arc<ShapeStorage>);

impl Debug for ShapeStorage {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        self.as_ref().fmt(f)
    }
}

impl PartialEq for ShapeStorage {
    fn eq(&self, other: &Self) -> bool {
        self.as_ref() == other.as_ref()
    }
}

impl Eq for ShapeStorage {}

impl Hash for ShapeStorage {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
    {
        self.as_ref().hash(state);
    }
}

impl Hash for Shape {
    fn hash<H>(&self, state: &mut H)
    where
        H: Hasher,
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
        let IndexCost::Budget(cost) = IndexBudget::from(Count::from(columns.len())).cost else {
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

/// Whether a schema is wide enough to justify a shared sorted column index.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum IndexCost {
    /// Small schema or overflowing estimate; linear scans remain cheaper.
    Unindexed,
    /// Full indexing cost when representable and worthwhile.
    Budget(Count),
}

/// Work of a single indexed lookup and the initial scan budget for a shared index.
pub(super) struct IndexBudget {
    /// Number of comparisons for an indexed lookup.
    pub comparisons: Count,
    /// Full indexing cost when representable and worthwhile.
    pub cost: IndexCost,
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
            IndexCost::Unindexed
        } else {
            size.checked_mul(comparisons)
                .map_or(IndexCost::Unindexed, |budget| {
                    IndexCost::Budget(Count::from(budget))
                })
        };
        Self {
            comparisons: comparisons.into(),
            cost,
        }
    }
}

/// The ordinal of a table column.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ColumnNumber(u32);

impl From<u32> for ColumnNumber {
    fn from(value: u32) -> Self {
        Self(value)
    }
}

impl From<ColumnNumber> for u32 {
    fn from(value: ColumnNumber) -> Self {
        value.0
    }
}

/// Convert a declared name to its first ordinal. A missing name stays borrowed.
impl<'a> TryFrom<(&Shape, NameText<'a>)> for ColumnNumber {
    type Error = NameText<'a>;
    fn try_from((shape, name): (&Shape, NameText<'a>)) -> Result<Self, Self::Error> {
        let columns = shape.as_ref();
        let scan = || {
            (0..=u32::MAX)
                .zip(columns)
                .find(|(_, column)| column.name.as_ref() == <&str>::from(name))
                .map(|(ordinal, _)| Self::from(ordinal))
        };
        let ShapeStorage::Indexed(backing) = shape.0.as_ref() else {
            return scan().ok_or(name);
        };
        // The shared index stores only ordinals. Ties retain first-declaration semantics.
        let spelling = |ordinal: ColumnNumber| {
            columns
                .get(usize::try_from(u32::from(ordinal)).unwrap_or(usize::MAX))
                .map(|column| NameText::from(column.name.as_ref()))
        };
        if let Some(order) = backing.ordered.get() {
            let position = order.partition_point(|ordinal| spelling(*ordinal) < Some(name));
            let ordinal = *order.get(position).ok_or(name)?;
            return (spelling(ordinal) == Some(name))
                .then_some(ordinal)
                .ok_or(name);
        }
        let ordinal = scan();
        let scanned = ordinal.map_or(columns.len(), |i| {
            usize::try_from(u32::from(i))
                .unwrap_or(usize::MAX)
                .saturating_add(1)
        });
        let comparisons = usize::from(IndexBudget::from(Count::from(columns.len())).comparisons);
        let savings = scanned.saturating_sub(comparisons);
        if savings != 0
            && backing
                .remaining_scan_cost
                .try_update(Ordering::Relaxed, Ordering::Relaxed, |remaining| {
                    remaining.checked_sub(savings)
                })
                .is_err()
        {
            let order = backing.ordered.get_or_init(|| {
                let mut ordinals: Vec<_> = (0..=u32::MAX)
                    .zip(columns.iter())
                    .map(|(position, _)| Self::from(position))
                    .collect();
                ordinals.sort_unstable_by(|left, right| {
                    spelling(*left)
                        .cmp(&spelling(*right))
                        .then_with(|| left.cmp(right))
                });
                ordinals.into_boxed_slice()
            });
            debug_assert_eq!(order.len(), columns.len(), "ordered index matches columns");
        }
        ordinal.ok_or(name)
    }
}
