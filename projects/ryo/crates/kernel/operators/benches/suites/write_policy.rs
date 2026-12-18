//! Bind provider words through a scoped, measured writer.
use super::frame_owner::PackedAnswer;
use crate::fixtures::{Invocation, Oracle};
use crate::run_factory::Work;
use crate::tables::{Store, TestTable};
use crate::{fixtures, run_factory};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NodeTable;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::worker_write::types::WordBindingSlot;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn, WordMap, WordRenumbering};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;

/// Exercise first binding and reuse against the independently captured union IDs.
pub(crate) struct WorkerWordsReplay;

/// Keep the unbound slot and worker together until the timed call.
pub(crate) struct WordTransfer<D> {
    /// Original worker after materializing the source.
    worker: D,
    /// File ordinals in reverse encounter order.
    slot: <Store as WorkerTablesServicePort>::Validated,
    /// Constructed entirely from the actual union, never from its oracle.
    map: Option<WordMap>,
}

impl<
    Words: InternServicePort,
    Tree: TreeReadServicePort,
    D: RunServicePort<Store> + 'static,
    Bind: FnOnce(
        RecordingKit,
        Words,
        Invocation,
    ) -> Result<(Work<Tree, Words, D>, Oracle), OperatorFault>,
    Tables: TableServicePort,
> ReplayCase<RecordingKit, ((RecordingKit, Words, Bind), Tables)> for WorkerWordsReplay
{
    const OPERATION: OperationId = OperationId::new("worker.words");
    type Prepared = WordTransfer<D>;
    type Expected = PackedAnswer;
    type Output<'a>
        = Result<TestTable, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        ((kit, dictionaries, bind), tables): ((RecordingKit, Words, Bind), Tables),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, false, OperationId::new("union"))?;
        let (mut work, mut expected) = bind(kit, dictionaries, data).map_err(fixtures::err)?;
        let NodeTable::Materialized(output) =
            run_factory::execute(&mut work).map_err(fixtures::err)?
        else {
            return Err(fixtures::err("word binding needs a materialized union"));
        };
        let rows = u32::try_from(usize::from(output.rows())).map_err(fixtures::err)?;
        if rows == 0 || usize::from(output.width()) == 0 {
            return Err(fixtures::err("word binding needs a nonempty source column"));
        }
        let reader = output.reader();
        let column = reader.column(0.into());
        let mut map = tables.word_map(
            WordRenumbering(&[]),
            tables.reserved_words(u64::from(u32::MAX).into()),
        );
        for row in 0..rows {
            let symbol = column.at(row.into());
            let run_id = u32::try_from(u64::from(symbol)).map_err(fixtures::err)?;
            tables.own(&mut map, u64::from(row).into(), u64::from(run_id).into());
        }
        let mut worker = work.worker;
        worker.ended();
        let shape = Shape::from(vec![ShapeColumn {
            name: "word".to_owned().into(),
            kind: CellKind::Symbol,
        }]);
        let layout = worker.writes().prepare(&shape);
        let mut fill = worker.writes().write_filled(&layout);
        TableFill::column(
            &mut fill,
            (0..rows).rev().map(|row| u64::from(row).into()).collect(),
        );
        let slot = fill.filled().map_err(fixtures::err)?;
        if usize::from(worker.writes().raw(&slot).rows())
            != usize::try_from(rows).map_err(fixtures::err)?
        {
            return Err(fixtures::err("validated source changed the input length"));
        }
        expected.names = vec!["word".to_owned()];
        expected.columns.truncate(1);
        expected
            .columns
            .first_mut()
            .ok_or_else(|| fixtures::err("union reference lacks IDs"))?
            .reverse();
        Ok(Preparation {
            prepared: WordTransfer {
                worker,
                slot,
                map: Some(map),
            },
            expected: PackedAnswer(expected),
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let map = state
            .map
            .take()
            .ok_or_else(|| fixtures::err("word map already consumed"))?;
        let worker = &mut state.worker;
        let slot = &state.slot;
        let mut writes = worker.writes();
        let WordBindingSlot::Vacant(write) = writes.reborrow().word_slot(slot) else {
            return Err(fixtures::err("fresh slot was already bound"));
        };
        write(map);
        if !matches!(writes.reborrow().word_slot(slot), WordBindingSlot::Bound) {
            return Err(fixtures::err(
                "bound slot accepted another map through its write loan",
            ));
        }
        drop(writes);
        if !matches!(worker.word_slot(slot), WordBindingSlot::Bound) {
            return Err(fixtures::err("bound slot accepted another word map"));
        }
        Ok(worker.writes().bound(slot))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(output) => {
                fixtures::verify(&expected.0, Ok(NodeTable::Materialized(output)), checks);
            }
            Err(fault) => checks.check("word-binding", Err(fault)),
        }
    }
}
