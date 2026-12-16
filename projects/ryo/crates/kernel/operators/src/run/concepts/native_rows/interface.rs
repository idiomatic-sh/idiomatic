//! Project all visible rows, matching buckets or a set of indexed positions.
use crate::operator_catalog::errors::OperatorFault;
use crate::run::concepts::native_tables::schema::{
    BucketMaterialize, BucketScan, NativeProjection,
};
use crate::run::types::NativeExtent;
use ryo_table::table::types::{CellWord, Position};

/// The physical output of one native read belongs to its bound worker.
pub trait NativeRowsServicePort {
    /// Table handle retained by the worker.
    type Table;
    /// Project every row visible in the requested extent.
    ///
    /// # Errors
    /// Returns a projection fault for missing native data or invalid columns.
    fn materialize(
        self,
        projection: NativeProjection<'_>,
        extent: NativeExtent,
        file: CellWord,
    ) -> Result<Self::Table, OperatorFault>;
    /// Apply kind or field constraints before opening a table.
    ///
    /// # Errors
    /// Returns faults from the selected tree index or projection.
    fn materialize_bucket(
        self,
        scan: BucketScan<'_>,
    ) -> Result<BucketMaterialize<Self::Table>, OperatorFault>;
    /// Project selected tree positions in the supplied order.
    ///
    /// # Errors
    /// Returns a projection fault for invalid positions, columns or missing data.
    fn project(
        self,
        projection: NativeProjection<'_>,
        file: CellWord,
        positions: &[Position],
    ) -> Result<Self::Table, OperatorFault>;
}
