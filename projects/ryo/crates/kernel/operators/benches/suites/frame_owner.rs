//! Replay frame seeding, word maps, packing and output publication.
use crate::builder::Work;
use crate::fixtures::{Invocation, Oracle};
use crate::tables::{Store, TestTable};
use crate::{builder, fixtures};
use divan::Bencher;
use instrumentation::{Instruments as _, MeasurementCount, Off};
use ryo_operators::kernels::concepts::projection_writer::interface::ProjectionWriterServicePort as _;
use ryo_operators::operator_catalog::concepts::row_write::interface::RowWriteServicePort as _;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::run::concepts::worker_output::interface::WorkerOutputServicePort as _;
use ryo_operators::run::concepts::worker_output::types::WrittenTable;
use ryo_operators::run::concepts::writers::interface::WritersServicePort;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{
    FrameColoring, FrameSlot, NodeTable, SlotColoring, WordBindingSlot,
};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_replay::Counterexample;
use ryo_replay::{
    Capture, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::answer_write::interface::AnswerWriteServicePort as AnswerWrite;
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::fill_writer::interface::FillWriterServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::errors::TableError;
use ryo_table::table::interface::TableServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{AnswerLocation, PackedColumn};
use ryo_table::table::types::{CellKind, ShapeColumn, WordMap, WordRenumbering};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;
use ryo_table::table_fill::interface::TableFillServicePort as TableFill;
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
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

/// This workflow point times only the pack call. The benchmark owns the clock.
const PACK: &str = "operators.worker.loan.pack";

/// One restored union output, ready for transport.
pub(crate) struct Transfer<D> {
    /// Worker from the original union.
    worker: D,
    /// Physical layout prepared before the clock.
    layout: Shape,
    /// Validated input to the measured call.
    source: TestTable,
    /// Selected by the benchmark root.
    kit: RecordingKit,
    /// Actual work in the source, independent of the archived answer.
    input: MeasurementCount,
}

/// Preserve the captured dimensions and challenge one physical cell in audit mode.
#[derive(PartialEq, Eq)]
pub(crate) struct PackedAnswer(pub(super) Oracle);

impl<Owner: ?Sized> Counterexample<Owner> for PackedAnswer {
    fn change(&mut self) -> Result<(), ReplayError> {
        let word = self
            .0
            .columns
            .iter_mut()
            .flatten()
            .next()
            .ok_or_else(|| fixtures::err("missing union cells"))?;
        <u64 as Counterexample<Owner>>::change(word)
    }
}

/// Derived identity transport of each corpus's recorded union. This measures
/// the loan with the local collaborator. Adapter costs are measured separately
/// in the store crate's production packing benchmarks.
pub(crate) struct WorkerWriteReplay;

impl<
    Words: InternServicePort,
    Tree: TreeReadServicePort,
    D: RunServicePort<Store> + 'static,
    Bind: FnOnce(
        RecordingKit,
        Words,
        Invocation,
    ) -> Result<(Work<Tree, Words, D>, Oracle), OperatorFault>,
> ReplayCase<RecordingKit, (RecordingKit, Words, Bind)> for WorkerWriteReplay
{
    const OPERATION: OperationId = OperationId::new("worker.pack");
    type Prepared = Transfer<D>;
    type Expected = PackedAnswer;
    type Output<'a> = (&'a mut Transfer<D>, Result<TestTable, TableError>);

    fn prepare(
        capture: &Capture,
        (kit, dictionaries, bind): (RecordingKit, Words, Bind),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, false, OperationId::new("union"))?;
        let (mut prepared, expected) =
            bind(kit.clone(), dictionaries, data).map_err(fixtures::err)?;
        let NodeTable::Materialized(output) =
            builder::execute(&mut prepared).map_err(fixtures::err)?
        else {
            return Err(fixtures::err("recorded union produced no table"));
        };
        let mut worker = prepared.worker;
        worker.ended();
        let shape = Shape::from(
            output
                .names()
                .zip(0_u32..)
                .map(|(name, ordinal)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind: output.kind(ordinal.into()),
                })
                .collect::<Vec<_>>(),
        );
        let layout = worker.writes().prepare(&shape);
        let mut fill = worker.writes().write_filled(&layout);
        let columns =
            Vec::try_from(output).map_err(|_shared| fixtures::err("union still shared"))?;
        for column in columns {
            TableFill::column(&mut fill, column);
        }
        let validated = fill.filled().map_err(fixtures::err)?;
        let source = worker.as_ref().bound(&validated);
        if worker.writes().columns(&source).width() != shape.as_ref().len().into() {
            return Err(fixtures::err(
                "restored worker width differs from the union schema",
            ));
        }
        let input = MeasurementCount {
            name: "rows_in".into(),
            value: u64::try_from(usize::from(source.rows()))
                .map_err(fixtures::err)?
                .into(),
        };
        Ok(Preparation {
            prepared: Transfer {
                worker,
                layout,
                source,
                kit,
                input,
            },
            expected: PackedAnswer(expected),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let packed =
            state
                .kit
                .measure_with_counts(PACK.into(), std::slice::from_ref(&state.input), || {
                    state.worker.writes().pack(
                        &state.source,
                        0.into(),
                        state.layout.as_ref().iter().map(|_| PackedColumn::Original),
                    )
                });
        (state, packed)
    }
    fn verify<'a>(
        expected: &Self::Expected,
        (state, packed): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        let expected = &expected.0;
        let joined = packed.and_then(|piece| {
            let matches = usize::from(piece.width()) == expected.columns.len()
                && usize::from(piece.rows()) == expected.rows
                && (0_u32..).zip(&expected.columns).all(|(column, words)| {
                    words.len() == expected.rows
                        && (0_u32..).zip(words).all(|(row, word)| {
                            u64::from(piece.cell(row.into(), column.into())) == *word
                        })
                });
            checks.check(
                "packed-column-words",
                matches
                    .then_some(())
                    .ok_or_else(|| fixtures::err("packed columns differ from the recorded union")),
            );
            let result = state.worker.writes().population(&state.layout, &[&piece]);
            state.worker.writes().release(piece);
            result
        });
        match joined {
            Ok(table) => {
                fixtures::verify(expected, Ok(NodeTable::Materialized(table.clone())), checks);
                state.worker.writes().release(table);
            }
            Err(fault) => checks.check("ordered-cell-words", Err(fixtures::err(fault))),
        }
    }
}

/// Synthetic answer writing has no captured source positions. Cross-check the
/// answer writer with a separately populated plain row writer before timing.
pub(crate) fn worker_write_answers(bencher: Bencher<'_, '_>, size: u32) {
    let mut worker = fixtures::services(
        Off,
        &builder::empty_tree(),
        crate::kernel_fixture::symbols(Off),
    )
    .worker;
    let shape = Shape::from(
        ["rule", "line", "column"]
            .map(|name| ShapeColumn {
                name: String::from(name).into(),
                kind: CellKind::Number,
            })
            .to_vec(),
    );
    let layout = worker.writes().prepare(&shape);
    let room = fixtures::checked(usize::try_from(size), "synthetic answer count").into();
    let mut plain = worker.writes().write(&layout, room);
    for ordinal in 0..size {
        TableWrite::row(
            &mut plain,
            &[
                u64::from(ordinal).into(),
                (u64::from(ordinal) + 1).into(),
                u64::from(size - ordinal).into(),
            ],
        );
    }
    let expected = TableWrite::finish(plain);
    let mut write = || {
        let mut answers = worker.writes().write_answers(&layout, room);
        for ordinal in 0..size {
            answers.answer(
                vec![u64::from(ordinal).into()].into_boxed_slice(),
                AnswerLocation {
                    line: (ordinal + 1).into(),
                    column: (size - ordinal).into(),
                },
            );
        }
        AnswerWrite::finish(answers)
    };
    assert_eq!(
        write().rows_as_words(),
        expected.rows_as_words(),
        "answer words and positions must agree with independent rows"
    );
    bencher.bench_local(write);
}

/// Publish the archived union through the two supported output protocols.
pub(crate) struct OutputReplay;

/// A fresh store per sample. The first table yields its owned columns, and verification
/// consumes the second table. No reusable table handles survive the sample.
pub(crate) struct Publication<W> {
    /// Policy selected by the benchmark root.
    policy: W,
    /// Store used by both writers.
    store: Store,
    /// Original input to publication.
    source: TestTable,
    /// Prepared physical schema.
    layout: Shape,
    /// Workload measurement.
    kit: RecordingKit,
    /// Size of the restored input.
    input: MeasurementCount,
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
    W: WritersServicePort + 'static,
> ReplayCase<RecordingKit, ((RecordingKit, Words, Bind), W)> for OutputReplay
{
    const OPERATION: OperationId = OperationId::new("run.output");
    type Prepared = Publication<W>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        ((kit, dictionaries, bind), policy): ((RecordingKit, Words, Bind), W),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, false, OperationId::new("run.output"))?;
        let (mut work, expected) = bind(kit.clone(), dictionaries, data).map_err(fixtures::err)?;
        let NodeTable::Materialized(source) = builder::execute(&mut work).map_err(fixtures::err)?
        else {
            return Err(fixtures::err("union produced no input for publication"));
        };
        let shape = Shape::from(
            source
                .names()
                .zip(0_u32..)
                .map(|(name, ordinal)| ShapeColumn {
                    name: name.to_owned().into(),
                    kind: source.kind(ordinal.into()),
                })
                .collect::<Vec<_>>(),
        );
        let mut store = Store::default();
        let layout = store.prepare(&shape);
        let input = MeasurementCount {
            name: "rows_in".into(),
            value: u64::try_from(usize::from(source.rows()))
                .map_err(fixtures::err)?
                .into(),
        };
        Ok(Preparation {
            prepared: Publication {
                policy,
                store,
                source,
                layout,
                kit,
                input,
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        state.kit.measure_with_counts(
            "operators.run.output".into(),
            std::slice::from_ref(&state.input),
            || {
                let room = state.source.rows();
                let mut rows =
                    W::Writer::from((&state.policy, &mut state.store, &state.layout, room));
                {
                    let source = &state.source.reader();
                    let count = source.rows();
                    let batches = (0..usize::from(source.width())).map(|index| {
                        let cursor = source.column(u32::try_from(index).unwrap_or(u32::MAX).into());
                        (0..=u32::MAX)
                            .take(usize::from(count))
                            .map(move |row| cursor.at(row.into()))
                    });
                    rows.append(batches, count);
                }
                let written = rows.finish_lazy(Ok(()))?;
                let mut batch =
                    W::Writer::from((&state.policy, &mut state.store, &state.layout, room));
                match written {
                    WrittenTable::Empty if usize::from(room) == 0 => {}
                    WrittenTable::Empty => return Err(OperatorFault::NotRun),
                    WrittenTable::Materialized(table) => {
                        let columns =
                            Vec::try_from(table).map_err(|_shared| OperatorFault::WrongBinding)?;
                        let projection = batch.projection();
                        for column in columns {
                            projection.column(column);
                        }
                    }
                }
                batch.finish_lazy_table(Ok(())).map(NodeTable::Materialized)
            },
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}
