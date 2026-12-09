//! Sendable packed table block (`PackedTable`) and content-hashed schema interning.

use super::super::packed_words::types::Words;
use rustc_hash::FxHashMap;
use ryo_table::{RowCount, Shape};
use std::sync::Arc;

/// Content hash of a `Shape`'s ordered column names and kinds.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct SchemaHash(pub u64);

/// File ordinal identifying the home file of a packed table block (`0` for empty blocks).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub(crate) struct HomeFile(pub u32);

/// A table's sendable form (`Send + Sync`): holds the canonical `Shape`, row count,
/// home file ordinal, and shared compact columns (`Arc<[Arc<Words>]>`).
#[derive(Debug)]
pub struct PackedTable {
    /// Interned canonical shape shared across packed blocks.
    shape: Shape,
    /// Number of rows stored in this block.
    rows: RowCount,
    /// Home file ordinal (`0` for empty blocks).
    home: HomeFile,
    /// Shared compact per-column word storage.
    columns: Arc<[Arc<Words>]>,
}

impl PackedTable {
    /// Builds a `PackedTable` from canonical shape, row count, home file, and shared packed columns.
    pub(crate) const fn from_parts(
        shape: Shape,
        rows: RowCount,
        home: HomeFile,
        columns: Arc<[Arc<Words>]>,
    ) -> Self {
        Self {
            shape,
            rows,
            home,
            columns,
        }
    }

    /// Borrows the canonical `Shape`.
    pub(crate) const fn shape(&self) -> &Shape {
        &self.shape
    }

    /// Returns the row count of this packed block.
    pub(crate) const fn row_count(&self) -> RowCount {
        self.rows
    }

    /// Returns the home file ordinal of this packed block.
    pub(crate) const fn home(&self) -> HomeFile {
        self.home
    }

    /// Borrows the shared packed column slice.
    pub(crate) const fn columns(&self) -> &Arc<[Arc<Words>]> {
        &self.columns
    }
}

/// Content-hashed interner so equal `Shape` declarations share one canonical `Shape` allocation.
#[derive(Debug, Default)]
pub(crate) struct SchemaInterner {
    /// Hash buckets mapping content hashes to canonical shapes.
    pub buckets: FxHashMap<SchemaHash, Vec<Shape>>,
}
