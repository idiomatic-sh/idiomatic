//! `Rows<R::Row>` implementation and column-buffered fill runner for `FillerWriter`.

use super::interface::{
    BatchServicePort, EmitServicePort as _, FillerWriterServicePort, ProducerServicePort,
};
use super::types::FillResult;
use crate::connection::concepts::points::types::{LanguageCount, LanguagePoint};
use crate::connection::types::PartialOrigin;
use crate::connection::types::{FactAnswer, Fill, FillerSentence, PartialRows};
use core::marker::PhantomData;
use instrumentation::{CountAmount, CountName, Instruments, MeasurementCount, PointName};
use ryo_relations::cells::interface::CellsServicePort;
use ryo_relations::terms::types::AbsenceCause;
use ryo_relations::{
    catalog::types::CatalogMembership,
    cells::interface::RelationsItem,
    cells::types::FileId,
    row_writer::types::{Missing, ReportText},
    rows::interface::RowsServicePort as Rows,
};
use ryo_table::table::types::CellColumn;
use ryo_table::{table::types::CellWord, table_fill::interface::TableFillServicePort as TableFill};

/// Column encoding and submission policy.
pub(super) struct FillerWriterService<E, I> {
    /// Encoder for the catalog row.
    cells: E,
    /// Recorder shared by this worker.
    instruments: I,
}
impl<E, I: Instruments> FillerWriterService<E, I> {
    /// Retain the selected encoder and recorder.
    pub(super) fn new(cells: E, instruments: I) -> Self {
        Self { cells, instruments }
    }
}
impl<E: CellsServicePort, I: Instruments> FillerWriterServicePort for FillerWriterService<E, I> {
    type Batch<'a, R, F, P>
        = ColumnWriter<'a, Self, R, F, P>
    where
        Self: 'a,
        R: RelationsItem + 'a,
        F: TableFill + ?Sized + 'a,
        P: ProducerServicePort<R> + 'a,
        CatalogMembership: From<[R; 0]>;
    fn refused(&self, cause: AbsenceCause) -> FillResult {
        FillResult {
            answer: FactAnswer::Refused(cause),
            rows: CountAmount::from(0_u64),
        }
    }
}
/// A typed batch with an output slot and producer.
pub(super) struct ColumnWriter<'o, S, R, F: ?Sized, P> {
    /// Policy that owns the current session.
    owner: &'o S,
    /// Destination borrowed for this batch.
    out: &'o mut F,
    /// Typed row source or scoped row callback.
    producer: P,
    /// Catalog item determining the row type.
    relation: PhantomData<fn() -> R>,
}
impl<'o, S, R: RelationsItem, F: TableFill + ?Sized, P: ProducerServicePort<R>>
    From<(&'o S, &'o mut F, P)> for ColumnWriter<'o, S, R, F, P>
where
    CatalogMembership: From<[R; 0]>,
{
    fn from((owner, out, producer): (&'o S, &'o mut F, P)) -> Self {
        Self::with(owner, out, producer)
    }
}
impl<'o, S, R, F: ?Sized, P> ColumnWriter<'o, S, R, F, P> {
    /// Borrow storage for the lifetime of a batch.
    pub(super) fn with(owner: &'o S, out: &'o mut F, producer: P) -> Self {
        Self {
            owner,
            out,
            producer,
            relation: PhantomData,
        }
    }
}

/// Claimed column buffers held while filling one typed batch.
enum TakenColumns<const WIDTH: usize> {
    /// No rows have been pushed yet; spare columns have not been claimed.
    Unclaimed,
    /// Spare columns claimed from the sink and populated row-by-row.
    Claimed([CellColumn; WIDTH]),
}

/// Slot retaining the first partial-row report observed while filling one batch.
enum PartialRowSlot {
    /// No partial report has been recorded for this batch.
    Empty,
    /// First partial report captured during batch emission.
    Filled(PartialRows),
}

impl<
    R: RelationsItem,
    F: TableFill + ?Sized,
    E: CellsServicePort,
    I: Instruments,
    P: ProducerServicePort<R>,
> BatchServicePort for ColumnWriter<'_, FillerWriterService<E, I>, R, F, P>
where
    CatalogMembership: From<[R; 0]>,
{
    type Relation = R;
    type Producer = P;
    fn run<const WIDTH: usize>(self) -> FillResult {
        const {
            assert!(
                WIDTH == size_of::<R::Words>() / size_of::<CellWord>(),
                "relation width must match the column count"
            );
        }
        let Self {
            out,
            producer,
            owner,
            ..
        } = self;
        let instruments = &owner.instruments;
        let mut taken = TakenColumns::<WIDTH>::Unclaimed;
        let mut partial = PartialRowSlot::Empty;
        let outcome = {
            let push = |row: R::Row| {
                let words = owner.cells.encode_row::<R>(row);
                if matches!(taken, TakenColumns::Unclaimed) {
                    let mut spares = [const { CellColumn(Vec::new()) }; WIDTH];
                    for column in &mut spares {
                        *column = out.take();
                        column.0.clear();
                    }
                    taken = TakenColumns::Claimed(spares);
                }
                if let TakenColumns::Claimed(columns) = &mut taken {
                    for (column, &word) in columns.iter_mut().zip(words.as_ref()) {
                        column.0.push(word);
                    }
                }
            };
            let mut writer = ColumnWriter::<_, R, _, _> {
                owner,
                out: &mut partial,
                producer: push,
                relation: PhantomData,
            };
            P::Session::from((producer, &mut writer)).emit()
        };
        match outcome {
            // Spares are owned by this batch. A late refusal discards them:
            // column() publishes data, even when passed an empty vector.
            Fill::Absent(cause) => owner.refused(cause),
            Fill::Written(extent) => {
                let start = instruments.enter(PointName::from(LanguagePoint::SubmitColumns));
                let row_count = match taken {
                    TakenColumns::Claimed(columns) => {
                        let written = columns
                            .first()
                            .map_or(0_u64, |col| u64::try_from(col.0.len()).unwrap_or(u64::MAX));
                        for cells in columns {
                            out.column(cells);
                        }
                        written
                    }
                    TakenColumns::Unclaimed => {
                        for _ in 0..WIDTH {
                            let mut spare = out.take();
                            spare.0.clear();
                            out.column(spare);
                        }
                        0_u64
                    }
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
                    PartialRowSlot::Filled(evidence) => FactAnswer::Partial(evidence),
                    PartialRowSlot::Empty => FactAnswer::Answered(extent),
                };
                FillResult { answer, rows }
            }
        }
    }
}

/// While emitting, the service writes through the scoped column callback.
/// Its output slot retains only the first partial report.
impl<Row, R: RelationsItem<Row = Row>, S, Push: FnMut(Row)> Rows<Row>
    for ColumnWriter<'_, S, R, PartialRowSlot, Push>
where
    CatalogMembership: From<[R; 0]>,
{
    fn write(&mut self, row: Row) {
        (self.producer)(row);
    }
    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        if matches!(*self.out, PartialRowSlot::Empty) {
            *self.out = PartialRowSlot::Filled(PartialRows {
                origin: PartialOrigin::Unspecified,
                cause: FillerSentence::from(<&str>::from(report).to_owned()),
                missing,
            });
        }
    }

    fn partial_at(&mut self, file: FileId, report: ReportText<'_>, missing: Missing) {
        if matches!(*self.out, PartialRowSlot::Empty) {
            *self.out = PartialRowSlot::Filled(PartialRows {
                origin: PartialOrigin::File(file),
                cause: FillerSentence::from(<&str>::from(report).to_owned()),
                missing,
            });
        }
    }
}
