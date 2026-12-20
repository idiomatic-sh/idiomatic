//! Pooled `TableFill` and `Rows` test doubles owned by integration tests.

use ryo_language::CellColumn;
use ryo_language::CellWord;
use ryo_language::connection::concepts::facts::interface::NamedFillServicePort as _;
use ryo_language::connection::types::{FileRows, NamedRequest};

use ryo_language::Demand;
use ryo_language::Dictionary;
use ryo_language::Relation;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::{
    facts::interface::{CatalogFillServicePort as _, FileFactsServicePort},
    typed_reader::{
        interface::{ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _},
        types::NumberedFile,
    },
    walk_engine::interface::NumberedReaderServicePort,
};
use ryo_language::connection::{
    errors::WalkError,
    types::{FactAnswer, VisitRequest},
};

/// Columnar sink implementing `TableFill` with buffer reuse across files.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Columns pushed by the most recent fill in column order.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Reusable column buffers handed back through `take`.
    pub(crate) pool: Vec<Vec<CellWord>>,
    /// Number of `column()` calls recorded.
    pub(crate) column_calls: usize,
}

impl ColumnSink {
    /// Clears emitted columns while retaining their heap buffers in the pool for reuse.
    pub(crate) fn recycle(&mut self) {
        self.column_calls = 0;
        for mut col in self.columns.drain(..).rev() {
            col.clear();
            self.pool.push(col);
        }
    }
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> CellColumn {
        CellColumn(self.pool.pop().unwrap_or_default())
    }

    fn column(&mut self, cells: CellColumn) {
        let cells = cells.0;
        self.column_calls += 1;
        self.columns.push(cells);
    }
}

/// A fixture that requires the borrowed provider's deferred rows.
pub(super) trait CheckFile {
    /// Check one completed visit using its bound relation readers.
    fn inspect(
        self,
        file: NumberedFile<'_>,
        symbols: &mut Symbols,
        facts: &mut impl FileFactsServicePort,
    );
}
/// Delivery slot consumed by the first and only accepted file.
struct Check<C>(Option<C>);
/// Bind the delivery slot to the active file facts.
struct Checked<'a, C, F>(&'a mut Check<C>, &'a mut F);
impl<C: CheckFile> NumberedConsumerServicePort for Check<C> {
    type Session<'a, F: FileFactsServicePort + 'a>
        = Checked<'a, C, F>
    where
        Self: 'a;
}
impl<'a, C, F> From<(&'a mut Check<C>, &'a mut F)> for Checked<'a, C, F> {
    fn from((check, facts): (&'a mut Check<C>, &'a mut F)) -> Self {
        Self(check, facts)
    }
}
impl<C: CheckFile, F: FileFactsServicePort> ConsumeServicePort for Checked<'_, C, F> {
    fn consume(self, file: NumberedFile<'_>, symbols: &mut Symbols) {
        assert!(self.0.0.is_some(), "duplicate file delivery");
        if let Some(check) = self.0.0.take() {
            check.inspect(file, symbols, self.1);
        }
    }
}
/// Bind a typed observer for exactly one file.
pub(super) fn check_file<R>(
    reader: &mut R,
    request: VisitRequest<'_>,
    symbols: &mut Symbols,
    check: impl CheckFile,
) -> Result<(), WalkError>
where
    R: NumberedReaderServicePort,
{
    let mut consumer = Check(Some(check));
    R::Session::from((reader, &mut consumer)).visit(request, symbols)?;
    assert!(consumer.0.is_none(), "visit must deliver one file");
    Ok(())
}
/// Exercise the selected catalog writer against the fixture sink.
pub(super) fn fill<F>(
    facts: &mut F,
    relation: Relation,
    demand: &Demand,
    words: &mut Dictionary,
    sink: &mut impl TableFill,
) -> FactAnswer
where
    F: FileFactsServicePort,
{
    F::Fill::from((facts, sink)).fill(relation, demand, words)
}

/// Select one named relation and retain the original completeness or error.
pub(super) fn named<F, S>(
    facts: &mut F,
    request: NamedRequest<'_, '_>,
    sinks: &mut [&mut S],
) -> Vec<Result<FileRows, WalkError>>
where
    F: FileFactsServicePort,
    S: TableFill,
{
    F::Named::from((facts, sinks)).named(request).0
}
