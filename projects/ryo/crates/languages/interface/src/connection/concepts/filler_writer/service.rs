//! `Rows<R::Row>` implementation and column-buffered fill runner for `FillerWriter`.

use super::interface::FillerWriterServicePort;
use super::types::FillResult;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::types::{FactAnswer, Fill, FillerSentence, PartialRows};
use core::marker::PhantomData;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::{
    catalog::types::CatalogMembership,
    cells::interface::RelationsItem,
    cells::types::FileId,
    row_writer::types::{Missing, ReportText},
    rows::interface::RowsServicePort as Rows,
};
use ryo_table::{table::types::CellWord, table_fill::interface::TableFillServicePort as TableFill};

/// Buffer the relation at its catalog width, taking spares only when needed.
pub(super) struct FillerWriterService<'o, R, F: ?Sized, E, I, const WIDTH: usize> {
    cells: &'o E,
    instruments: &'o I,
    out: &'o mut F,
    taken: Option<[Vec<CellWord>; WIDTH]>,
    partial: Option<PartialRows>,
    relation: PhantomData<fn() -> R>,
}

impl<
    'o,
    R: RelationsItem,
    F: TableFill + ?Sized,
    E: CellsServicePort,
    I: Instruments,
    const WIDTH: usize,
> FillerWriterService<'o, R, F, E, I, WIDTH>
where
    CatalogMembership: From<[R; 0]>,
{
    pub(super) fn new(out: &'o mut F, cells: &'o E, instruments: &'o I) -> Self {
        const {
            assert!(
                WIDTH == size_of::<R::Words>() / size_of::<CellWord>(),
                "relation width must match the column count"
            );
        }
        Self {
            cells,
            instruments,
            out,
            taken: None,
            partial: None,
            relation: PhantomData,
        }
    }
}

impl<
    R: RelationsItem,
    F: TableFill + ?Sized,
    E: CellsServicePort,
    I: Instruments,
    const WIDTH: usize,
> FillerWriterServicePort<R> for FillerWriterService<'_, R, F, E, I, WIDTH>
where
    CatalogMembership: From<[R; 0]>,
{
    fn finish(self, outcome: Fill) -> FillResult {
        let Self {
            out,
            taken,
            partial,
            instruments,
            ..
        } = self;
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
                let start = instruments.enter(PointName::from(LanguagePoint::SubmitColumns));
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
                instruments.leave(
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

impl<
    R: RelationsItem,
    F: TableFill + ?Sized,
    E: CellsServicePort,
    I: Instruments,
    const WIDTH: usize,
> Rows<R::Row> for FillerWriterService<'_, R, F, E, I, WIDTH>
where
    CatalogMembership: From<[R; 0]>,
{
    #[inline]
    fn write(&mut self, row: R::Row) {
        let columns = self.taken.get_or_insert_with(|| {
            core::array::from_fn(|_| {
                let mut column = self.out.take();
                column.clear();
                column
            })
        });
        for (column, &word) in columns
            .iter_mut()
            .zip(self.cells.encode_row::<R>(row).as_ref())
        {
            column.push(word);
        }
    }
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        if self.partial.is_none() {
            self.partial = Some(PartialRows {
                cause: FillerSentence::from(<&str>::from(report).to_owned()),
                missing,
            });
        }
    }

    fn partial_at(&mut self, _file: FileId, report: ReportText<'_>, missing: Missing) {
        if self.partial.is_none() {
            self.partial = Some(PartialRows {
                cause: FillerSentence::from(<&str>::from(report).to_owned()),
                missing,
            });
        }
    }
}
