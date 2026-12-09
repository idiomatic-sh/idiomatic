//! `Rows<R::Row>` implementation and column-buffered fill runner for `FillerWriter`.

use super::types::{
    FillResult, FillRunner, FillerWriter, PartialState, create_writer, partial_state, push_words,
    record_partial,
};
use crate::connection::types::{FactAnswer, Fill, FillerSentence, PartialRows};
use instrumentation::CountAmount;
use ryo_relations::{CatalogMembership, FileId, Missing, RelationsItem, ReportText, Rows};
use ryo_table::{CellWord, TableFill};

/// Runs a relation fill with a monomorphized `FillerWriter` (zero indirect calls per row),
/// taking spares lazily on first row write and submitting every column to `out` on `Fill::Written`.
pub(crate) fn run_fill<R, F, const WIDTH: usize>(out: &mut F, run: impl FillRunner<R>) -> FillResult
where
    R: RelationsItem,
    CatalogMembership: From<[R; 0]>,
    F: TableFill + ?Sized,
{
    const {
        assert!(
            WIDTH == size_of::<R::Words>() / size_of::<CellWord>(),
            "run_fill WIDTH must equal the catalog relation's column count",
        );
    }
    let mut taken = None;
    let mut partial = None;
    let outcome = {
        let mut push = |words: &[CellWord]| {
            let columns = taken.get_or_insert_with(|| {
                let mut spares = core::array::from_fn::<_, WIDTH, _>(|_| out.take());
                for column in &mut spares {
                    column.clear();
                }
                spares
            });
            for (column, &word) in columns.iter_mut().zip(words) {
                column.push(word);
            }
        };
        let mut writer = create_writer::<R, _>(&mut push, &mut partial);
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
            let answer = match partial {
                Some(evidence) => FactAnswer::Partial(evidence),
                None => FactAnswer::Answered(extent),
            };
            FillResult {
                answer,
                rows: CountAmount::from(row_count),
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
        push_words(self, words.as_ref());
    }

    fn partial(&mut self, report: ReportText<'_>, missing: Missing) {
        if partial_state(self) == PartialState::Empty {
            record_partial(
                self,
                PartialRows {
                    cause: FillerSentence::from(<&str>::from(report).to_owned()),
                    missing,
                },
            );
        }
    }

    fn partial_at(&mut self, _file: FileId, report: ReportText<'_>, missing: Missing) {
        if partial_state(self) == PartialState::Empty {
            record_partial(
                self,
                PartialRows {
                    cause: FillerSentence::from(<&str>::from(report).to_owned()),
                    missing,
                },
            );
        }
    }
}
