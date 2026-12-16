//! Replay word-map publication and request seeding on the worker's selected frame.
use super::run::PackedAnswer;
use crate::builder::Work;
use crate::fixtures::{Invocation, Oracle};
use crate::tables::{Store, TestTable};
use crate::{builder, fixtures};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{
    FrameColoring, FrameSlot, NodeTable, SlotColoring, WordBindingSlot,
};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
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
use std::sync::Arc;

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
        let NodeTable::Materialized(output) = builder::execute(&mut work).map_err(fixtures::err)?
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
        let WordBindingSlot::Vacant(write) = worker.word_slot(slot) else {
            return Err(fixtures::err("fresh slot was already bound"));
        };
        write(map);
        if !matches!(worker.word_slot(slot), WordBindingSlot::Bound) {
            return Err(fixtures::err("bound slot accepted another word map"));
        }
        Ok(worker.as_ref().bound(slot))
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

/// Transfer a completed union between a colored file frame and a request seed.
/// Each sample prepares a fresh union because ending the request consumes the seed.
pub(crate) struct WorkerFrameReplay;

impl<
    Words: InternServicePort,
    Tree: TreeReadServicePort,
    D: RunServicePort<Store> + 'static,
    Bind: FnOnce(
        RecordingKit,
        Words,
        Invocation,
    ) -> Result<(Work<Tree, Words, D>, Oracle), OperatorFault>,
> ReplayCase<RecordingKit, (RecordingKit, Words, Bind)> for WorkerFrameReplay
{
    const OPERATION: OperationId = OperationId::new("worker.frame");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = Result<TestTable, ReplayError>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (kit, dictionaries, bind): (RecordingKit, Words, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, false, OperationId::new("union"))?;
        let (mut work, expected) = bind(kit, dictionaries, data).map_err(fixtures::err)?;
        // The recorded union operates on catalog inputs and is the only plan node.
        if u32::from(work.node) != 0 {
            return Err(fixtures::err("union must occupy the single colored node"));
        }
        work.worker
            .set_coloring(FrameColoring::Colored(Arc::new(SlotColoring {
                node_to_slot: Box::new([FrameSlot(0)]),
                slot_count: 1_usize.into(),
                ..SlotColoring::default()
            })));
        if !matches!(
            builder::execute(&mut work).map_err(fixtures::err)?,
            NodeTable::Materialized(_)
        ) {
            return Err(fixtures::err("recorded union produced no file table"));
        }
        Ok(Preparation {
            prepared: work,
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let node = state.node;
        let worker = &mut state.worker;
        let before = worker.counts();
        worker.protect(&[node]);
        worker.release_frame_nodes(&[node]);
        let isolated = worker.restricted_frame().table(node);
        if !matches!(isolated, NodeTable::Absent) {
            return Err(fixtures::err("restricted frame exposed file output"));
        }
        let NodeTable::Materialized(carried) = worker.table(node) else {
            return Err(fixtures::err("protected output was lost"));
        };
        worker.clear_file_memo();
        let after = worker.counts();
        if after.step_runs != before.step_runs
            || after.nodes_made != before.nodes_made
            || !matches!(worker.table(node), NodeTable::Absent)
        {
            return Err(fixtures::err(
                "file cleanup retained output or reset counters",
            ));
        }
        worker.set_coloring(FrameColoring::Identity);
        worker.seed(node, carried);
        let seeded = worker.counts();
        if seeded.step_runs != before.step_runs || seeded.nodes_made != before.nodes_made {
            return Err(fixtures::err("seeding changed execution counts"));
        }
        worker.ended();
        let ended = worker.counts();
        if ended.step_runs != 0.into() || ended.nodes_made != 0.into() {
            return Err(fixtures::err("file end retained execution counts"));
        }
        let NodeTable::Materialized(output) = worker.table(node) else {
            return Err(fixtures::err("request seed did not survive file end"));
        };
        worker.request_ended();
        let cleared = worker.counts();
        if cleared.step_runs != ended.step_runs || cleared.nodes_made != ended.nodes_made {
            return Err(fixtures::err("request cleanup changed execution counts"));
        }
        if !matches!(worker.table(node), NodeTable::Absent) {
            return Err(fixtures::err("request seed outlived request"));
        }
        Ok(output)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(table) => {
                checks.check("frame-lifetime", Ok(()));
                fixtures::verify(expected, Ok(NodeTable::Materialized(table)), checks);
            }
            Err(fault) => checks.check("frame-lifetime", Err(fault)),
        }
    }
}
