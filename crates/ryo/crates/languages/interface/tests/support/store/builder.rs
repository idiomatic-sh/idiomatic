//! Pooled `ryo_store` helpers for `ryo_language` integration and allocation suites.

use ryo_language::{Catalog as _, CatalogService, Instruments, Relation};
use ryo_store::{ColumnPoolService, Stores};
use ryo_table::{Count, Shape, ShapeColumn, StoreFactory as _, Tables, WorkerShare};

/// Builds a `Shape` matching every declared column of catalog `relation`.
pub(crate) fn catalog_shape(relation: Relation) -> Shape {
    let columns: Vec<ShapeColumn> = CatalogService
        .columns(relation)
        .iter()
        .map(|&column| ShapeColumn {
            name: <&str>::from(CatalogService.column_name(column))
                .to_owned()
                .into(),
            kind: CatalogService.kind(column),
        })
        .collect();
    Shape::from(columns)
}

/// Opens a single-worker pooled `Tables` store wired with `instruments`.
pub(crate) fn open_worker<I>(instruments: I) -> impl Tables
where
    I: Instruments,
{
    let stores = Stores::new(ColumnPoolService::new(instruments.clone()), instruments);
    stores.worker(WorkerShare(Count::from(1_usize)))
}
