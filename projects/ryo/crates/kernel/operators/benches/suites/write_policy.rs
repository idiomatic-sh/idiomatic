//! Bind provider words through a scoped, measured writer.
use super::frame_owner::PackedAnswer;
use crate::fixtures::{CapturedTable, Invocation, Oracle};
use crate::run_factory::Work;
use crate::tables::{Store, TestTable, TestWriter};
use crate::{fixtures, run_factory};
use instrumentation::Off;
use ryo_operators::kernels::concepts::composite_probe::interface::CompositeProbeServicePort as _;
use ryo_operators::kernels::concepts::composite_probe_binding;
use ryo_operators::kernels::concepts::composite_probe_binding::interface::CompositeProbeBindingServicePort;
use ryo_operators::kernels::concepts::group_worker::interface::GroupWorkerServicePort;
use ryo_operators::kernels::concepts::project_kernel::interface::ProjectKernelServicePort as _;
use ryo_operators::kernels::concepts::project_output;
use ryo_operators::kernels::concepts::unary_binding::interface::{
    ProjectionBinding, ProjectionOutput,
};
use ryo_operators::observation::interface::ObservationServicePort;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::run::concepts::row_groups;
use ryo_operators::run::concepts::row_groups::interface::RowGroupsServicePort;
use ryo_operators::run::concepts::row_groups::schema::DistinctRows;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NodeTable;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_operators::worker_write::types::WordBindingSlot;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError, Suite,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::CellColumn;
use ryo_table::table::types::{
    CellKind, RowBuffer, RowNumber, ShapeColumn, WordMap, WordRenumbering,
};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::path::Path;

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
            CellColumn((0..rows).rev().map(|row| u64::from(row).into()).collect()),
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

/// Replay the built-in composite probe and projection output policies directly.
pub(super) fn policy_replays(suite: &mut Suite, kernels_dir: &Path) -> Result<(), ReplayError> {
    suite.run_with::<DirectCompositeProbeReplay, _>(
        &Capture::manifest(&kernels_dir.join("antijoin")),
        |kit| {
            composite_probe_binding::factory::new(kit.at_point(
                "ryo_operators::kernels::concepts::composite_probe_binding::service::unmatched_against_right",
            ))
        },
    )?;
    let run_dir = kernels_dir
        .parent()
        .ok_or_else(|| fixtures::err("missing fixtures root"))?
        .join("run");
    suite.run_corpus_matrix_with::<DirectProjectOutputReplay, _>(&run_dir, |kit| {
        let policy = project_output::factory::new(
            kit.at_point("ryo_operators::kernels::concepts::project_output::service::project"),
        );
        row_groups::factory::new(Off, policy)
    })
}

/// Captured inputs for direct composite-key antijoin probing.
#[derive(serde::Deserialize)]
struct ProbeInput {
    /// Left input table.
    left: CapturedTable,
    /// Right input table.
    right: CapturedTable,
    /// Left key column names.
    left_on: Vec<String>,
    /// Right key column names.
    right_on: Vec<String>,
}

/// Prepared state for direct composite-key probing.
struct CompositeProbeState<B> {
    /// Selected probe binding under test.
    binding: B,
    /// Output shape matching the left table.
    shape: Shape,
    /// Left input table.
    left: TestTable,
    /// Right input table.
    right: TestTable,
    /// Left key column ordinals.
    left_keys: Vec<ColumnNumber>,
    /// Right key column ordinals.
    right_keys: Vec<ColumnNumber>,
    /// Output column ordinals for gathering surviving left rows.
    all_left: Vec<ColumnNumber>,
}

/// Resolve a list of column names against a physical shape.
fn column_ordinals(shape: &Shape, names: &[String]) -> Result<Vec<ColumnNumber>, ReplayError> {
    names
        .iter()
        .map(|name| {
            shape
                .as_ref()
                .iter()
                .position(|col| col.name.as_ref() == name)
                .and_then(|idx| u32::try_from(idx).ok())
                .map(ColumnNumber::from)
                .ok_or_else(|| fixtures::err(format!("missing captured column {name}")))
        })
        .collect()
}

/// Replay `CompositeProbeBindingService` directly against the captured multi-key antijoin.
struct DirectCompositeProbeReplay;
impl<B> ReplayCase<RecordingKit, B> for DirectCompositeProbeReplay
where
    B: CompositeProbeBindingServicePort + 'static,
{
    const OPERATION: OperationId = OperationId::new("kernel.composite-probe");
    type Prepared = CompositeProbeState<B>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: B,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<RecordingKit, B>>::OPERATION)? != 1 {
            return Err(fixtures::err("expected one composite-probe invocation"));
        }
        let input: ProbeInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let (left_shape, left) = input.left.to_table()?;
        let (right_shape, right) = input.right.to_table()?;
        let left_keys = column_ordinals(&left_shape, &input.left_on)?;
        let right_keys = column_ordinals(&right_shape, &input.right_on)?;
        let all_left = (0..u32::try_from(left_shape.as_ref().len()).map_err(fixtures::err)?)
            .map(ColumnNumber::from)
            .collect();
        Ok(Preparation {
            prepared: CompositeProbeState {
                binding: kit,
                shape: left_shape,
                left,
                right,
                left_keys,
                right_keys,
                all_left,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let left_reader = state.left.reader();
        let right_reader = state.right.reader();
        let mut left_cols = Vec::with_capacity(state.left_keys.len());
        for &col in &state.left_keys {
            left_cols.push(left_reader.column(col));
        }
        let mut right_cols = Vec::with_capacity(state.right_keys.len());
        for &col in &state.right_keys {
            right_cols.push(right_reader.column(col));
        }
        let reader = B::Reader::from((&state.binding, left_cols.as_slice(), right_cols.as_slice()));
        let kept: Vec<RowNumber> = reader
            .unmatched_against_right(state.left.rows(), state.right.rows(), 0_u32.into())?
            .collect();
        let mut writer = TestWriter::new(&state.shape);
        let mut out_cols = Vec::with_capacity(state.all_left.len());
        for &col in &state.all_left {
            out_cols.push(left_reader.column(col));
        }
        TableWrite::gather(
            &mut writer,
            out_cols
                .iter()
                .map(|column| kept.iter().map(move |&row| column.at(row))),
            kept.len().into(),
        );
        Ok(NodeTable::Materialized(TableWrite::finish(writer)))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Minimal worker wrapper carrying row groups for direct projection output replay.
struct DirectProjectionWorker<G> {
    /// Quiet worker observer; the measured clock lives on `ProjectOutputService`.
    observer: Off,
    /// Selected grouping policy holding the `ProjectOutputService`.
    groups: G,
}

impl<G> ObservationServicePort for DirectProjectionWorker<G> {
    type Kit = Off;

    fn operation_observer(&self) -> &Self::Kit {
        &self.observer
    }
}

impl<G> GroupWorkerServicePort for DirectProjectionWorker<G>
where
    G: RowGroupsServicePort,
{
    type Groups = G;

    fn row_groups(&self) -> &Self::Groups {
        &self.groups
    }
}

/// Captured projection selection ordinals.
#[derive(serde::Deserialize)]
struct ProjectSelectionOnly {
    /// Projected column ordinals.
    selection: Vec<u32>,
}

/// Relevant fragment of a captured run workload.
#[derive(serde::Deserialize)]
struct ProjectCaptureOnly {
    /// Recorded projection.
    project: ProjectSelectionOnly,
}

/// Prepared state for direct `ProjectOutputService` replay.
struct ProjectOutputState<G> {
    /// Worker holding the measured projection policy.
    worker: DirectProjectionWorker<G>,
    /// Source table restored from capture.
    table: TestTable,
    /// Output layout matching the projected columns.
    output_shape: Shape,
    /// Projected column ordinals.
    columns: Vec<ColumnNumber>,
    /// Retained distinct-row scratch.
    seen: DistinctRows,
    /// Retained surviving-row buffer.
    kept: RowBuffer,
}

/// Replay `ProjectOutputService` directly against each captured corpus projection.
struct DirectProjectOutputReplay;
impl<G> ReplayCase<RecordingKit, G> for DirectProjectOutputReplay
where
    G: RowGroupsServicePort + ProjectionBinding + 'static,
{
    const OPERATION: OperationId = OperationId::new("kernel.project-output");
    type Prepared = ProjectOutputState<G>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: G,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, true, OperationId::new("kernel.project-output"))?;
        let [input_shape]: [Shape; 1] = data
            .shapes
            .try_into()
            .map_err(|_shapes| fixtures::err("expected one projection shape"))?;
        let [table]: [TestTable; 1] = data
            .tables
            .try_into()
            .map_err(|_tables| fixtures::err("expected one projection table"))?;
        let raw: ProjectCaptureOnly =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let columns: Vec<ColumnNumber> = raw
            .project
            .selection
            .iter()
            .copied()
            .map(ColumnNumber::from)
            .collect();
        let output_columns = raw
            .project
            .selection
            .iter()
            .map(|&idx| {
                input_shape
                    .as_ref()
                    .get(usize::try_from(idx).unwrap_or(usize::MAX))
                    .cloned()
                    .ok_or_else(|| fixtures::err("projection ordinal out of bounds"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Preparation {
            prepared: ProjectOutputState {
                worker: DirectProjectionWorker {
                    observer: Off,
                    groups: kit,
                },
                table,
                output_shape: Shape::from(output_columns),
                columns,
                seen: DistinctRows::default(),
                kept: RowBuffer::default(),
            },
            expected: data.oracle,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let source = state.table.reader();
        let mut writer = TestWriter::new(&state.output_shape);
        <G::Output as ProjectionOutput>::Writer::from((
            &state.worker,
            &source,
            &mut writer,
            &mut state.seen,
            &mut state.kept,
        ))
        .project_distinct(&state.columns)?;
        Ok(NodeTable::Materialized(TableWrite::finish(writer)))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}
