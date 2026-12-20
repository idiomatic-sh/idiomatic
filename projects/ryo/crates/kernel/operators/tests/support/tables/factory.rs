//! Worker allocation reuse, packing, population and table management for the test port.
use super::{DistinctKeys, PortCall, Store, TestReader, TestTable, TestWriter};
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as StoredRead;
use ryo_table::table::errors::TableError;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::CellColumn;
use ryo_table::table::types::{
    CellKind, CellWord, Count, FileRenumbering, Half, KeyReach, PackedColumn, PopulationEquality,
    RowCount, WordBinding, WordMap, WordRenumbering,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as TableColumns;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use std::cell::OnceCell;
use std::collections::HashSet;
use std::fmt::{Debug, Formatter, Result as FmtResult};
use std::iter::Once;
use std::rc::Rc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

impl<const COUNTED: bool, const DIRECT: bool> WorkerTablesServicePort for Store<COUNTED, DIRECT> {
    type Reader<'t> = TestReader<'t, COUNTED, DIRECT>;
    type Prepared = Shape;
    type Writer = TestWriter;
    type Filler = TestWriter;
    type Answers = TestTable;
    type AnswerWriter = TestWriter;
    type Validated = (TestTable, Rc<OnceCell<TestTable>>);
    type Pieces<'t> = Once<TestReader<'t, COUNTED, DIRECT>>;
    type DistinctKeys = DistinctKeys;
    fn read<'t>(&self, table: &'t TestTable) -> TestReader<'t, COUNTED, DIRECT>
    where
        Self: 't,
    {
        super::observe::<COUNTED>(PortCall::Read(Arc::as_ptr(&table.0).addr()));
        TestReader(&table.0)
    }
    fn prepare(&mut self, shape: &Shape) -> Shape {
        super::observe::<COUNTED>(PortCall::Prepare);
        shape.clone()
    }
    fn write(&mut self, shape: &Shape, room: RowCount) -> TestWriter {
        let mut writer = if let Some(index) = self
            .free
            .iter()
            .position(|contents| contents.shape.as_ref().len() == shape.as_ref().len())
        {
            let mut handle = self.free.swap_remove(index);
            let old = super::required(Arc::get_mut(&mut handle), "release stores unique handles");
            let mut columns = std::mem::take(&mut old.columns);
            for column in &mut columns {
                column.clear();
            }
            TestWriter {
                recycled: Some(handle),
                shape: shape.clone(),
                columns,
                rows: 0,
                next: 0,
            }
        } else {
            TestWriter::new(shape)
        };
        for values in &mut writer.columns {
            values.reserve(usize::from(room));
        }
        writer
    }
    fn write_prefix(&mut self, shape: &Shape, width: Count, rows: RowCount) -> TestWriter {
        let mut out = self.write(shape, 0.into());
        for column in out.columns.iter_mut().take(usize::from(width)) {
            column.reserve(usize::from(rows));
        }
        out
    }
    fn write_retained(&mut self, shape: &Shape, room: RowCount) -> TestWriter {
        self.write(shape, room)
    }
    fn write_filled(&mut self, shape: &Shape) -> TestWriter {
        TestWriter::new(shape)
    }
    fn raw<'t>(
        &self,
        slot: &'t Self::Validated,
    ) -> impl TableColumns + Copy + 't + use<'t, COUNTED, DIRECT>
    where
        Self: 't,
    {
        slot.0.reader()
    }
    fn words_bound(&self, slot: &Self::Validated) -> WordBinding {
        if slot.1.get().is_some() {
            WordBinding::Bound
        } else {
            WordBinding::Unbound
        }
    }
    fn bind_words(&mut self, slot: &Self::Validated, map: WordMap) {
        let _bound = slot.1.get_or_init(|| {
            let mut writer = TestWriter::new(&slot.0.0.shape);
            for (col, values) in slot.0.0.shape.as_ref().iter().zip(&slot.0.0.columns) {
                TableFill::column(
                    &mut writer,
                    CellColumn(
                        values
                            .iter()
                            .map(|column| {
                                if col.kind == CellKind::Symbol {
                                    CellWord::from(u64::from(u32::from(map[*column])))
                                } else {
                                    *column
                                }
                            })
                            .collect(),
                    ),
                );
            }
            TableWrite::finish(writer)
        });
    }
    fn bound(&self, slot: &Self::Validated) -> TestTable {
        slot.1.get().unwrap_or(&slot.0).clone()
    }
    fn distinct(&mut self, table: TestTable) -> TestTable {
        let mut seen = HashSet::new();
        let mut writer = TestWriter::new(&table.0.shape);
        let mut row = Vec::new();
        for row_index in 0..table.0.rows {
            row.clear();
            row.extend(
                table
                    .0
                    .columns
                    .iter()
                    .map(|column| *super::required(column.get(row_index), "complete fixture row")),
            );
            if !seen.contains(row.as_slice()) {
                let _inserted = seen.insert(row.clone());
                writer.row(&row);
            }
        }
        if writer.rows == table.0.rows {
            table
        } else {
            TableWrite::finish(writer)
        }
    }
    fn each_key(&self, table: &TestTable, column: ColumnNumber) -> Self::DistinctKeys {
        let ordinal = super::address(u32::from(column));
        let slots = table.0.keys.get_or_init(|| {
            std::iter::repeat_with(OnceLock::new)
                .take(table.0.columns.len())
                .collect()
        });
        let values = super::required(slots.get(ordinal), "key column").get_or_init(|| {
            let read = table.reader();
            let postings =
                super::required(read.postings().get(ordinal), "key column").get_or_init(|| {
                    super::index(super::required(
                        table.0.columns.get(ordinal).map(Vec::as_slice),
                        "key column",
                    ))
                });
            let mut keys = postings.keys().copied().collect::<Vec<_>>();
            keys.sort_unstable();
            Arc::from(keys)
        });
        let _previous = self.key_reads().fetch_add(1, Ordering::Relaxed);
        DistinctKeys {
            values: Arc::clone(values),
            offset: 0,
        }
    }
    fn same_rows(&self, left: &TestTable, right: &TestTable) -> PopulationEquality {
        if left.0.shape == right.0.shape
            && left.0.rows == right.0.rows
            && left.0.columns == right.0.columns
        {
            PopulationEquality::Same
        } else {
            PopulationEquality::Different
        }
    }
    fn release(&mut self, table: TestTable) {
        super::observe::<COUNTED>(PortCall::Release(Arc::as_ptr(&table.0).addr()));
        if Arc::strong_count(&table.0) == 1 {
            self.free.push(table.0);
        }
    }
    fn renumber(
        &mut self,
        packed: TestTable,
        files: FileRenumbering<'_>,
        words: WordRenumbering<'_>,
    ) -> TestTable {
        let mut out = TestWriter::new(&packed.0.shape);
        for (col, values) in packed.0.shape.as_ref().iter().zip(&packed.0.columns) {
            TableFill::column(
                &mut out,
                CellColumn(
                    values
                        .iter()
                        .map(|cell| {
                            let number = u64::from(*cell);
                            if number == u64::MAX {
                                return *cell;
                            }
                            let translated = |mapping: &[Half], index: u64| {
                                let ordinal = super::required(
                                    usize::try_from(index).ok(),
                                    "supported recorded identity",
                                );
                                u64::from(u32::from(*super::required(
                                    mapping.get(ordinal),
                                    "mapped recorded identity",
                                )))
                            };
                            match col.kind {
                                CellKind::File => translated(files.0, number).into(),
                                CellKind::Node => ((translated(files.0, number >> u32::BITS)
                                    << u32::BITS)
                                    | (number & u64::from(u32::MAX)))
                                .into(),
                                CellKind::Symbol => translated(words.0, number).into(),
                                CellKind::Span | CellKind::Number | CellKind::Flag => *cell,
                            }
                        })
                        .collect(),
                ),
            );
        }
        TableWrite::finish(out)
    }
    fn population(
        &mut self,
        shape: &Shape,
        pieces: &[&TestTable],
    ) -> Result<TestTable, TableError> {
        let mut writer = TestWriter::new(shape);
        for table in pieces {
            if let Some(first) = pieces.first()
                && first.0.shape != table.0.shape
            {
                return Err(TableError::ProviderShapesDiffer {
                    existing: first.0.shape.clone(),
                    incoming: table.0.shape.clone(),
                });
            }
        }
        for table in pieces {
            if table.0.shape != *shape {
                return Err(TableError::ShapesDiffer);
            }
            let reader = table.reader();
            let rows = reader.rows();
            let values = table.0.columns.iter().map(|column| column.iter().copied());
            writer.append(values, rows);
        }
        Ok(TableWrite::finish(writer))
    }
    fn write_answers(&mut self, shape: &Shape, room: RowCount) -> TestWriter {
        self.write(shape, room)
    }
    fn pieces<'t>(&self, table: &'t TestTable, _: ColumnNumber, _: CellWord) -> Self::Pieces<'t>
    where
        Self: 't,
    {
        std::iter::once(TestReader(&table.0))
    }
    fn reach(&self, _: &TestTable, _: ColumnNumber) -> KeyReach {
        KeyReach::EveryPiece
    }
}

impl<const COUNTED: bool, const DIRECT: bool> Debug for Store<COUNTED, DIRECT> {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("Store")
            .field("pooled_tables", &self.pooled_tables())
            .field("key_reads", &self.key_reads())
            .finish()
    }
}
impl<const COUNTED: bool, const DIRECT: bool> Store<COUNTED, DIRECT> {
    /// Released, uniquely owned outputs available for reuse by the next writer.
    pub(crate) fn pooled_tables(&self) -> usize {
        self.pooled_addresses().len()
    }
    /// Allocation addresses in the worker's reusable pool after a traced operation.
    pub(crate) fn pooled_addresses(&self) -> impl ExactSizeIterator<Item = usize> + '_ {
        self.free.iter().map(|table| Arc::as_ptr(table).addr())
    }
    /// Counter shared by the real store observation and its caller.
    pub(crate) fn key_reads(&self) -> &AtomicUsize {
        &self.key_reads
    }
}
impl<const COUNTED: bool, const DIRECT: bool> PackTables for Store<COUNTED, DIRECT> {
    type Table = TestTable;
    type Packed = TestTable;
    fn packed<'a>(&self, packed: &'a TestTable) -> impl StoredRead + 'a + use<'a, COUNTED, DIRECT>
    where
        Self: 'a,
    {
        packed.reader()
    }
    fn columns<'t>(
        &self,
        table: &'t TestTable,
    ) -> impl TableColumns + Copy + 't + use<'t, COUNTED, DIRECT>
    where
        Self: 't,
    {
        table.reader()
    }
    fn pack(
        &mut self,
        table: &TestTable,
        _home: CellWord,
        columns: impl IntoIterator<Item = PackedColumn, IntoIter: ExactSizeIterator>,
    ) -> Result<TestTable, TableError> {
        let mut out = TestWriter::new(&table.0.shape);
        let items = columns.into_iter();
        if items.len() != table.0.columns.len() {
            return Err(TableError::ShapesDiffer);
        }
        if table.0.rows == 0 {
            return Ok(TableWrite::finish(out));
        }
        for (source, item) in table.0.columns.iter().zip(items) {
            let cells = match item {
                PackedColumn::Original => source.clone(),
                PackedColumn::Constant(value) => vec![value; table.0.rows],
                PackedColumn::Translated(values) => values,
            };
            if cells.len() != table.0.rows {
                return Err(TableError::UnequalColumnLengths);
            }
            TableFill::column(&mut out, cells.into());
        }
        Ok(TableWrite::finish(out))
    }
}

impl Debug for TestTable {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult {
        f.debug_struct("TestTable")
            .field("shape", &self.0.shape)
            .field("rows", &self.0.rows)
            .field("first_column_capacity", &self.first_column_capacity())
            .finish_non_exhaustive()
    }
}
#[cfg(test)]
impl Iterator for DistinctKeys {
    type Item = CellWord;
    fn next(&mut self) -> Option<Self::Item> {
        let item = self.values.get(self.offset).copied()?;
        self.offset += 1;
        Some(item)
    }
    fn size_hint(&self) -> (usize, Option<usize>) {
        let remaining = self.values.len() - self.offset;
        (remaining, Some(remaining))
    }
}
impl ExactSizeIterator for DistinctKeys {}

impl FillWriterServicePort for TestWriter {
    type Validated = (TestTable, Rc<OnceCell<TestTable>>);
    fn filled(self) -> Result<Self::Validated, TableError> {
        if self.next != self.columns.len() {
            return Err(TableError::WrongColumnCount {
                filled: self.next.into(),
                shape: self.columns.len().into(),
            });
        }
        if self.columns.iter().any(|column| column.len() != self.rows) {
            return Err(TableError::UnequalColumnLengths);
        }
        Ok((TableWrite::finish(self), Rc::default()))
    }
}
