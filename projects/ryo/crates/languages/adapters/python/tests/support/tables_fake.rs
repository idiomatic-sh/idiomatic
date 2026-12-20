//! Test `TableFill` double capturing written column vectors with optional spare-buffer recycling.

use ryo_language::CellColumn;
use ryo_language::Demand;
use ryo_language::TableFillServicePort as TableFill;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::connection::concepts::facts::interface::NamedFillServicePort as _;
use ryo_language::connection::concepts::{
    facts::interface::{CatalogFillServicePort as _, FileFactsServicePort},
    typed_reader::{
        interface::{ConsumeServicePort, NumberedConsumerServicePort, VisitServicePort as _},
        types::NumberedFile,
    },
    walk_engine::interface::NumberedReaderServicePort,
};
use ryo_language::connection::errors::WalkError;
use ryo_language::connection::types::{FactAnswer, VisitRequest};
use ryo_language::connection::types::{FileRows, NamedRequest};

/// Column-buffered `TableFill` sink with spare-vector reuse and crossing counts.
#[derive(Debug, Default)]
pub(crate) struct ColumnSink {
    /// Completed column buffers in declaration order.
    pub(crate) columns: Vec<Vec<CellWord>>,
    /// Recycled spare buffers handed back to `take` on subsequent fills.
    pub(crate) spare: Vec<Vec<CellWord>>,
    /// Number of `take` calls since creation or the last recycle.
    pub(crate) takes: usize,
    /// Number of `column` calls since creation or the last recycle.
    pub(crate) puts: usize,
}

impl ColumnSink {
    /// Reclaims filled column vectors into `spare` with capacity preserved for the next fill.
    pub(crate) fn recycle(&mut self) {
        self.takes = 0_usize;
        self.puts = 0_usize;
        while let Some(mut column) = self.columns.pop() {
            column.clear();
            self.spare.push(column);
        }
    }
}

impl TableFill for ColumnSink {
    fn take(&mut self) -> CellColumn {
        CellColumn({
            self.takes = self.takes.saturating_add(1_usize);
            self.spare.pop().unwrap_or_default()
        })
    }

    fn column(&mut self, cells: CellColumn) {
        let cells = cells.0;
        self.puts = self.puts.saturating_add(1_usize);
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
) -> Result<(), String>
where
    R: NumberedReaderServicePort,
{
    let mut consumer = Check(Some(check));
    R::Session::from((reader, &mut consumer))
        .visit(request, symbols)
        .map_err(|err| format!("{err:?}"))?;
    if consumer.0.is_some() {
        return Err("visit did not deliver a file".to_owned());
    }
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

/// Bind the named sinks before requesting a fill.
pub(super) fn named<F>(
    facts: &mut F,
    request: NamedRequest<'_, '_>,
    sinks: &mut [&mut ColumnSink],
) -> Vec<Result<FileRows, WalkError>>
where
    F: FileFactsServicePort,
{
    F::Named::from((facts, sinks)).named(request).0
}

include!("../../src/fixtures/reading.rs");
