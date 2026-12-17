//! `Rows<R::Row>` implementation and column-buffered fill runner for `FillerWriter`.

use super::types::{FillResult, FillerWriter};
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::types::{FactAnswer, Fill, FillerSentence, PartialRows};
use core::marker::PhantomData;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::{
    cells::interface::RelationsItem,
    catalog::types::CatalogMembership,
    cells::types::FileId,
    rows::interface::RowsServicePort as Rows,
    row_writer::types::{Missing, ReportText},
};
use ryo_table::{table::types::CellWord, table_fill::interface::TableFillServicePort as TableFill};

/// Statically monomorphized fill callback avoiding `dyn Rows` indirect calls per row.
pub(crate) trait FillRunner<R: RelationsItem>
where
    CatalogMembership: From<[R; 0]>,
{
    /// Drives the fill directly against a concrete `Rows<R::Row>` sink.
    fn call(self, rows: &mut impl Rows<R::Row>) -> Fill;
}

/// Service owning a borrowed `TableFill` sink to drive monomorphized column-buffered relation fills.
pub(crate) struct ColumnFill<'o, F: TableFill + ?Sized, I: Instruments> {
    /// Worker kit shared with the enclosing file source.
    instruments: &'o I,
    /// Target column-oriented table sink receiving spares and submitted columns.
    out: &'o mut F,
}

impl<'o, F: TableFill + ?Sized, I: Instruments> ColumnFill<'o, F, I> {
    /// Constructs a column-buffered fill driver bound to `out`.
    pub(crate) fn new(out: &'o mut F, instruments: &'o I) -> Self {
        Self { instruments, out }
    }

    /// Runs a relation fill with a monomorphized `FillerWriter` (zero indirect calls per row),
    /// taking spares lazily on first row write and submitting every column on `Fill::Written`.
    pub(crate) fn run<R, const WIDTH: usize>(&mut self, run: impl FillRunner<R>) -> FillResult
    where
        R: RelationsItem,
        CatalogMembership: From<[R; 0]>,
    {
        const {
            assert!(
                WIDTH == size_of::<R::Words>() / size_of::<CellWord>(),
                "ColumnFill::run WIDTH must equal the catalog relation's column count",
            );
        }
        let out = &mut *self.out;
        let mut taken = None;
        let mut partial = None;
        let outcome = {
            let mut push = |words: &[CellWord]| {
                if taken.is_none() {
                    let mut spares = [const { Vec::new() }; WIDTH];
                    for column in &mut spares {
                        *column = out.take();
                        column.clear();
                    }
                    taken = Some(spares);
                }
                if let Some(columns) = taken.as_mut() {
                    for (column, &word) in columns.iter_mut().zip(words) {
                        column.push(word);
                    }
                }
            };
            let mut writer = FillerWriter::<R, _> {
                push: &mut push,
                partial: &mut partial,
                relation: PhantomData,
            };
            run.call(&mut writer)
        };
        match outcome {
            Fill::Absent(cause) => {
                debug_assert!(
                    taken.is_none(),
                    "a filler returning Fill::Absent must not write rows before refusing",
                );
                if let Some(columns) = taken {
                    for mut cells in columns {
                        cells.clear();
                        out.column(cells);
                    }
                }
                FillResult {
                    answer: FactAnswer::Refused(cause),
                    rows: CountAmount::from(0_u64),
                }
            }
            Fill::Written(extent) => {
                let start = self
                    .instruments
                    .enter(PointName::from(LanguagePoint::SubmitColumns));
                let row_count = if let Some(columns) = taken {
                    let written = columns
                        .first()
                        .map_or(0_u64, |col| u64::try_from(col.len()).unwrap_or(u64::MAX));
                    for cells in columns {
                        out.column(cells);
                    }
                    written
                } else {
                    for _ in 0..WIDTH {
                        let mut spare = out.take();
                        spare.clear();
                        out.column(spare);
                    }
                    0_u64
                };
                let rows = CountAmount::from(row_count);
                self.instruments.leave(
                    start,
                    &[MeasurementCount {
                        name: CountName::from(LanguageCount::Rows),
                        value: rows,
                    }],
                );
                let answer = match partial {
                    Some(evidence) => FactAnswer::Partial(evidence),
                    None => FactAnswer::Answered(extent),
                };
                FillResult { answer, rows }
            }
        }
    }
}

impl<R, P> Rows<R::Row> for FillerWriter<'_, R, P>
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    P: FnMut(&[CellWord]),
{
    #[inline]
    fn write(&mut self, row: R::Row) {
        let words = R::words(row);
        (self.push)(words.as_ref());
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        if self.partial.is_none() {
            *self.partial = Some(PartialRows {
                cause: FillerSentence::from(<&str>::from(report).to_owned()),
                missing,
            });
        }
    }

    fn partial_at(&mut self, _file: FileId, report: ReportText<'_>, missing: Missing) {
        if self.partial.is_none() {
            *self.partial = Some(PartialRows {
                cause: FillerSentence::from(<&str>::from(report).to_owned()),
                missing,
            });
        }
    }
}
