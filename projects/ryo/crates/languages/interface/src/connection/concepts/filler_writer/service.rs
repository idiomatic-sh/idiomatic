//! `Rows<R::Row>` implementation and column-buffered fill runner for `FillerWriter`.

use super::interface::{EmitServicePort, FillerWriterServicePort, ProducerServicePort};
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

/// Buffer one relation directly into the column spares.
pub(super) struct FillerWriterService<'o, R, F: ?Sized, E, I, P, const WIDTH: usize> {
    cells: &'o E,
    instruments: &'o I,
    out: &'o mut F,
    producer: P,
    relation: PhantomData<fn() -> R>,
}

impl<
    'o,
    R: RelationsItem,
    F: TableFill + ?Sized,
    E: CellsServicePort,
    I: Instruments,
    P: ProducerServicePort<R>,
    const WIDTH: usize,
> FillerWriterService<'o, R, F, E, I, P, WIDTH>
where
    CatalogMembership: From<[R; 0]>,
{
    pub(super) fn new(out: &'o mut F, cells: &'o E, producer: P, instruments: &'o I) -> Self {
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
            producer,
            relation: PhantomData,
        }
    }
}

impl<
    R: RelationsItem,
    F: TableFill + ?Sized,
    E: CellsServicePort,
    I: Instruments,
    P: ProducerServicePort<R>,
    const WIDTH: usize,
> FillerWriterServicePort for FillerWriterService<'_, R, F, E, I, P, WIDTH>
where
    CatalogMembership: From<[R; 0]>,
{
    type Relation = R;
    type Producer = P;
    type Writer<'a, Push>
        = BufferedColumnWriter<'a, Self, Push>
    where
        Push: FnMut(R::Row);
    fn run(self) -> FillResult {
        let Self {
            out,
            producer,
            instruments,
            cells,
            ..
        } = self;
        let mut taken = None;
        let mut partial = None;
        let outcome = {
            let push = |row: R::Row| {
                let words = cells.encode_row::<R>(row);
                if taken.is_none() {
                    let mut spares = [const { Vec::new() }; WIDTH];
                    for column in &mut spares {
                        *column = out.take();
                        column.clear();
                    }
                    taken = Some(spares);
                }
                if let Some(columns) = taken.as_mut() {
                    for (column, &word) in columns.iter_mut().zip(words.as_ref()) {
                        column.push(word);
                    }
                }
            };
            let mut writer = Self::Writer::from((push, &mut partial));
            P::Session::from((producer, &mut writer)).emit()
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

/// Only the anonymous closure borrows the spares during a batch.
pub(super) struct BufferedColumnWriter<'a, R, P> {
    push: P,
    partial: &'a mut Option<PartialRows>,
    relation: PhantomData<fn() -> R>,
}
impl<
    R: RelationsItem,
    F: TableFill + ?Sized,
    E: CellsServicePort,
    I: Instruments,
    Source: ProducerServicePort<R>,
    const WIDTH: usize,
    P: FnMut(R::Row),
> Rows<R::Row> for BufferedColumnWriter<'_, FillerWriterService<'_, R, F, E, I, Source, WIDTH>, P>
where
    CatalogMembership: From<[R; 0]>,
{
    fn write(&mut self, row: R::Row) {
        (self.push)(row);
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

impl<'a, R, P> BufferedColumnWriter<'a, R, P> {
    pub(super) fn with(push: P, partial: &'a mut Option<PartialRows>) -> Self {
        Self {
            push,
            partial,
            relation: PhantomData,
        }
    }
}
impl<'a, R, P> From<(P, &'a mut Option<PartialRows>)> for BufferedColumnWriter<'a, R, P> {
    fn from((push, partial): (P, &'a mut Option<PartialRows>)) -> Self {
        Self::with(push, partial)
    }
}
