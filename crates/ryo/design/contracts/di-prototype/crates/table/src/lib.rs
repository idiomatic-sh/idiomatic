//! The contract every store implements, cut down from `ryo_table::Tables` to four calls.
//! Static form (`Tables`, `StoreFactory`) for shapes A and B; the object-safe form (`DynTables`,
//! `DynStoreFactory`) for shape C, given to every static store by a blanket impl.

use std::any::Any;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct CellWord(pub u64);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnCount(pub usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowCount(pub usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RowNumber(pub usize);
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColumnNumber(pub usize);

/// A worker's tables. Not `Send`: a store lives and dies on the worker thread that opened it.
pub trait Tables {
    type Table;
    type Reader<'t>: TableRead + Copy
    where
        Self: 't;
    type Writer: TableWrite<Table = Self::Table>;
    fn write(&mut self, columns: ColumnCount) -> Self::Writer;
    fn read<'t>(&self, table: &'t Self::Table) -> Self::Reader<'t>;
    fn release(&mut self, table: Self::Table);
}

/// Object safe on purpose (no `Copy` supertrait), so shape C can hold `dyn TableRead`.
pub trait TableRead {
    fn rows(&self) -> RowCount;
    fn cell(&self, row: RowNumber, column: ColumnNumber) -> CellWord;
}

pub trait TableWrite {
    type Table;
    fn row(&mut self, cells: &[CellWord]);
    fn finish(self) -> Self::Table;
}

/// Shared by every worker (`Sync`); makes one store per worker, on that worker's thread.
pub trait StoreFactory: Sync {
    type Store: Tables;
    fn worker(&self) -> Self::Store;
}

// ---- shape C: the object-safe twin, derived, never implemented by hand ----

/// A table with its type erased; only the store that made it can read it back.
pub struct DynTable(Box<dyn Any>);

pub trait DynWriter {
    fn row(&mut self, cells: &[CellWord]);
    fn finish(self: Box<Self>) -> DynTable;
}

pub trait DynTables {
    fn write(&mut self, columns: ColumnCount) -> Box<dyn DynWriter>;
    /// `None`: the table came from another store (the compiler can no longer rule that out).
    fn read<'t>(&self, table: &'t DynTable) -> Option<Box<dyn TableRead + 't>>;
    fn release(&mut self, table: DynTable);
    /// Gets a concrete store back out of the box (what Ruff's `System::as_any` is for in tests).
    fn into_any(self: Box<Self>) -> Box<dyn Any>;
}

pub trait DynStoreFactory: Sync {
    fn worker(&self) -> Box<dyn DynTables>;
}

struct ErasedWriter<W>(W);

impl<W: TableWrite> DynWriter for ErasedWriter<W>
where
    W::Table: 'static,
{
    fn row(&mut self, cells: &[CellWord]) {
        self.0.row(cells);
    }
    fn finish(self: Box<Self>) -> DynTable {
        DynTable(Box::new(self.0.finish()))
    }
}

impl<T> DynTables for T
where
    T: Tables + 'static,
    T::Table: 'static,
    T::Writer: 'static,
{
    fn write(&mut self, columns: ColumnCount) -> Box<dyn DynWriter> {
        Box::new(ErasedWriter(Tables::write(self, columns)))
    }
    fn read<'t>(&self, table: &'t DynTable) -> Option<Box<dyn TableRead + 't>> {
        let table = table.0.downcast_ref::<T::Table>()?;
        Some(Box::new(Tables::read(self, table)))
    }
    fn release(&mut self, table: DynTable) {
        if let Ok(table) = table.0.downcast::<T::Table>() {
            Tables::release(self, *table);
        }
    }
    fn into_any(self: Box<Self>) -> Box<dyn Any> {
        self
    }
}

impl<F> DynStoreFactory for F
where
    F: StoreFactory,
    F::Store: 'static,
    <F::Store as Tables>::Table: 'static,
    <F::Store as Tables>::Writer: 'static,
{
    fn worker(&self) -> Box<dyn DynTables> {
        Box::new(StoreFactory::worker(self))
    }
}
