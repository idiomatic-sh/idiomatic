//! Replay source selection and direct row and graph operations on captured tables.
use super::snapshot::{WorkerAnswer, WorkerInput};
use crate::fixtures::{self, CapturedTable};
use crate::run_factory;
use crate::run_factory::Work;
use crate::tables::TestWriter;
use crate::tables::{Store, TestTable};
use crate::test_operations;
use instrumentation::Off;
use ryo_operators::fact_reader::interface::FactReaderServicePort as _;
use ryo_operators::fact_reader::types::FactSource;
use ryo_operators::fact_selection;
use ryo_operators::fact_selection::interface::FactSelectionServicePort;
use ryo_operators::frame_owner;
use ryo_operators::frame_owner::interface::FrameOwnerServicePort;
use ryo_operators::kernels::concepts::graph_index_binding::factory as indexes;
use ryo_operators::kernels::concepts::graph_index_binding::interface::{
    ComponentEdgesServicePort as _, GraphIndexBindingServicePort, GraphIndexServicePort as _,
    GraphPublishServicePort as _,
};
use ryo_operators::kernels::concepts::graph_read_binding::factory as readers;
use ryo_operators::kernels::concepts::paired_binding::interface::PairedBindingServicePort;
use ryo_operators::kernels::concepts::rows_kernel::interface::RowsKernelServicePort as _;
use ryo_operators::kernels::concepts::storage::schema::{DirectedEdge, GraphFault};
use ryo_operators::kernels::concepts::traversal_binding::types::OrderedLoan;
use ryo_operators::kernels::schema::{Destinations, Endpoints, GraphScratch};
use ryo_operators::operator_catalog::collections::operators::base::types::BaseWriter;
use ryo_operators::operator_catalog::collections::operators::ordered_dfs::types::Walk;
use ryo_operators::operator_catalog::collections::operators::rows::types::RowsWriter;
use ryo_operators::operator_catalog::collections::operators::union::types::UnionWriter;
use ryo_operators::operator_catalog::concepts::ordered_dfs_kernel::{
    factory as ordered_dfs,
    interface::{OrderedDfsKernelServicePort, OrderedDfsKernelSessionServicePort as _},
};
use ryo_operators::operator_catalog::concepts::output_binding::{
    factory as output_binding,
    interface::{OutputBindingServicePort, RowsOutputServicePort},
};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort as _;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::operator_catalog::types::OrderedDfsArguments;
use ryo_operators::run::interface::RunServicePort;
use ryo_replay::Counterexample;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::CellWord;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as TableWrite;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;
use std::path::Path;
/// The saved source-matches worker preserves its entire input before appending a span.
/// Use that independent output prefix to check the provider's first relation loan.
pub(crate) fn fact_replay(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    suite.run_with::<FactSelectionReplay, _>(
        &Capture::manifest(&directory.join("source-matches")),
        |kit| {
            let frame = frame_owner::factory::new(
                Store::<false>::default(),
                Off,
                ryo_operators::write_policy::factory::new,
            );
            (
                frame,
                fact_selection::factory::new(
                    kit.at_point("operators.fill"),
                    ryo_operators::write_policy::factory::new,
                ),
                test_operations::workload(OperatorName::SourceMatches, 6, Off),
            )
        },
    )
}
/// Source words restored from the original physical input.
#[derive(serde::Deserialize)]
struct SourceTable {
    /// The operator has one file relation.
    tables: [CapturedTable; 1],
}
/// Every original output row ends with the operator's generated span.
#[derive(serde::Deserialize)]
struct MatchedRows {
    /// Original source names followed by the generated output column.
    names: Vec<String>,
    /// Captured storage kinds in the same order.
    kinds: Vec<String>,
    /// Prefixes in the original provider order.
    rows: Vec<Vec<u64>>,
}
/// Open the worker-selected relation reader with a fresh frame and empty loan slot.
struct FactSelectionReplay;
impl<
    Q: FactSelectionServicePort<Kit = ComponentKit> + 'static,
    F: FrameOwnerServicePort<Store = Store, Kit = Off> + 'static,
    T: TreeReadServicePort,
    W: InternServicePort,
    D: RunServicePort<Store> + 'static,
> ReplayCase<RecordingKit, (F, Q, Result<Work<T, W, D>, OperatorFault>)> for FactSelectionReplay
{
    const OPERATION: OperationId = OperationId::new("provider.read-fact");
    type Prepared = (F, Q, Work<T, W, D>, Shape, OnceCell<TestTable>);
    type Expected = Vec<Vec<u64>>;
    type Output<'a>
        = Result<<Store as WorkerTablesServicePort>::Reader<'a>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (frame, selection, work): (F, Q, Result<Work<T, W, D>, OperatorFault>),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let SourceTable { tables: [input] } =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let MatchedRows {
            mut names,
            mut kinds,
            mut rows,
        } = serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        let operation = <Self as ReplayCase<
            RecordingKit,
            (F, Q, Result<Work<T, W, D>, OperatorFault>),
        >>::OPERATION;
        let mut work = work.map_err(fixtures::err)?;
        let [source] = work.input.tables.as_slice() else {
            return Err(fixtures::err("source matches requires exactly one source"));
        };
        if input.rows != usize::from(source.rows()) || rows.len() != input.rows {
            return Err(fixtures::err(
                "workload, source and expected row counts differ",
            ));
        }
        if capture.operation_count(operation)? != 1
            || names.pop().as_deref() != Some("output")
            || kinds.pop().as_deref() != Some("Span")
            || names != input.names
            || kinds != input.kinds
            || input.names.is_empty()
            || rows.iter().any(|row| row.len() != input.names.len() + 1)
        {
            return Err(fixtures::err("expected one appended span per provider row"));
        }
        for row in &mut rows {
            let _span = row.pop();
        }
        let (shape, table) = input.to_table()?;
        work.input.tables = vec![table];
        Ok(Preparation {
            prepared: (frame, selection, work, shape, OnceCell::new()),
            expected: rows,
        })
    }
    fn run((frame, selection, work, shape, slot): &mut Self::Prepared) -> Self::Output<'_> {
        // Repeating the prepared case must issue a fresh first demand.
        drop(slot.take());
        frame.ended();
        Q::Session::from((
            &*selection,
            frame.lend(),
            &mut work.input,
            &mut work.context,
        ))
        .read_fact(
            FactSource {
                program: &work.plan,
                relation: 0.into(),
                shape,
            },
            slot,
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-source-words",
            actual.map_err(fixtures::err).and_then(|reader| {
                if usize::from(reader.rows()) != expected.len() {
                    return Err(fixtures::err("fact row count differs"));
                }
                for (row, values) in expected.iter().enumerate() {
                    let row = u32::try_from(row).map_err(fixtures::err)?;
                    if usize::from(reader.width()) != values.len() {
                        return Err(fixtures::err("fact width differs"));
                    }
                    for (column, word) in values.iter().enumerate() {
                        let column = u32::try_from(column).map_err(fixtures::err)?;
                        if u64::from(reader.cell(row.into(), column.into())) != *word {
                            return Err(fixtures::err("provider returned different source words"));
                        }
                    }
                }
                Ok(())
            }),
        );
    }
}

/// Both operations use the archived single edge table.
#[derive(serde::Deserialize)]
struct EdgeInput {
    /// Exactly one table from the registered operator.
    tables: [CapturedTable; 1],
}

/// The complete ordered closure recorded by the historical worker.
#[derive(serde::Deserialize)]
struct ClosureAnswer {
    /// Original parent and child values in discovery order.
    rows: Vec<[u64; 2]>,
}

/// The selected service and immutable physical source restored per sample.
struct Graph<G> {
    /// Worker with the selected component recorder.
    worker: G,
    /// Original physical input columns.
    source: TestTable,
    /// Layout used to resolve both endpoint names.
    shape: Shape,
    /// Physical output layout prepared outside the timed graph traversal.
    output: Shape,
}

/// One verified stream of ordered edge pairs.
enum GraphStream {
    /// Cycle detection consumes each input edge in source order.
    Input(Vec<DirectedEdge>),
    /// The writer receives distinct reachable pairs in discovery order.
    Closure(TestTable),
}

/// Replay the physical read for cycles or full publication for closure.
/// Closure wall time includes indexing and writer setup. The component clock
/// measures only the selected publication span.
struct GraphReplay<const CYCLES: bool>;
impl<G: GraphIndexBindingServicePort + 'static, const CYCLES: bool> ReplayCase<RecordingKit, G>
    for GraphReplay<CYCLES>
{
    const OPERATION: OperationId = if CYCLES {
        OperationId::new("kernel.cycle-read")
    } else {
        OperationId::new("kernel.graph-publish")
    };
    type Prepared = Graph<G>;
    type Expected = Vec<[u64; 2]>;
    type Output<'a>
        = Result<GraphStream, GraphFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: G,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let EdgeInput { tables: [input] } =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let (shape, source) = input.to_table()?;
        let expected = if CYCLES {
            // Read the independently captured columns without opening a production cursor.
            let column = |name: &str| {
                input
                    .names
                    .iter()
                    .position(|field| field == name)
                    .and_then(|position| input.columns.get(position))
                    .ok_or_else(|| fixtures::err("captured endpoint is missing"))
            };
            column("parent")?
                .iter()
                .zip(column("child")?)
                .map(|(&parent, &child)| [parent, child])
                .collect()
        } else {
            let answer: ClosureAnswer =
                serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
            answer.rows
        };
        if expected.is_empty() {
            return Err(fixtures::err("graph capture must contain edges"));
        }
        let output = Shape::from(
            ["parent", "child"]
                .map(|name| ShapeColumn {
                    name: name.to_owned().into(),
                    kind: CellKind::Node,
                })
                .to_vec(),
        );
        Ok(Preparation {
            prepared: Graph {
                output,
                worker: kit,
                source,
                shape,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reader = state.source.reader();
        let endpoints = Endpoints {
            start: &"parent".to_owned().into(),
            end: &"child".to_owned().into(),
        };
        if CYCLES {
            let edges = G::Edges::from((&state.worker, &reader))
                .component_edges(endpoints, &state.shape)?;
            return Ok(GraphStream::Input(edges.collect()));
        }
        let mut scratch = GraphScratch::default();
        let columns = G::Index::from((&state.worker, &reader, &mut scratch)).index_graph(
            endpoints,
            &[],
            &state.shape,
            Destinations::Reachable,
        )?;
        let mut writer = TestWriter::new(&state.output);
        G::Publish::from((&state.worker, &columns, &mut scratch, &mut writer))
            .write_graph(Destinations::Reachable)?;
        Ok(GraphStream::Closure(TableWrite::finish(writer)))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        let correct = match actual {
            Ok(GraphStream::Input(edges)) => {
                edges
                    .into_iter()
                    .eq(expected.iter().map(|&[parent, child]| {
                        DirectedEdge::from((CellWord::from(parent), CellWord::from(child)))
                    }))
            }
            Ok(GraphStream::Closure(table)) => table.rows_as_words() == *expected,
            Err(fault) => {
                checks.check(
                    "ordered-graph-pairs",
                    Err(fixtures::err(format!("{fault:?}"))),
                );
                return;
            }
        };
        checks.check(
            "ordered-graph-pairs",
            if correct {
                Ok(())
            } else {
                Err(fixtures::err(
                    "graph output differs from the captured pairs",
                ))
            },
        );
    }
}

/// Observe only the selected write under each symbol order.
pub(super) fn direct_rows(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    let literals = Capture::manifest(&directory.join("rows"));
    let literal_outputs = |kit: RecordingKit| {
        output_binding::new(
            kit.at_point(
                "ryo_operators::operator_catalog::collections::operators::rows::item::run",
            ),
            BaseWriter::default(),
            RowsWriter::default(),
            UnionWriter::default(),
        )
    };
    suite.run_with::<DirectRowsReplay<false, false>, _>(&literals, literal_outputs)?;
    suite.run_with::<DirectRowsReplay<true, false>, _>(&literals, literal_outputs)?;
    suite.run_with::<DirectRowsReplay<false, true>, _>(&literals, |kit| {
        ryo_operators::operator_catalog::concepts::output_policies::factory::new(kit.at_point(
            "ryo_operators::operator_catalog::concepts::output_policies::service::write_rows",
        ))
    })?;
    super::write_policy::policy_replays(suite, directory)
}

/// The selected output worker and one table of bound literal words.
struct LiteralBatch<P> {
    /// Worker retained across the complete write.
    worker: P,
    /// Physical symbol columns from the typed call.
    shape: Shape,
    /// Bound independently of the historical output.
    rows: Vec<Box<[TextId]>>,
}

/// Reordering the dictionary preserves the text but changes the required output words.
struct DirectRowsReplay<const REVERSE: bool, const POLICIES: bool>;
impl<P: OutputBindingServicePort + 'static, const REVERSE: bool, const POLICIES: bool>
    ReplayCase<RecordingKit, P> for DirectRowsReplay<REVERSE, POLICIES>
{
    const OPERATION: OperationId = if POLICIES {
        OperationId::new("kernel.output-policies")
    } else if REVERSE {
        OperationId::new("kernel.write-rows-reversed")
    } else {
        OperationId::new("kernel.write-rows")
    };
    type Prepared = LiteralBatch<P>;
    type Expected = Vec<Vec<u64>>;
    type Output<'a>
        = TestTable
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        kit: P,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<RecordingKit, P>>::OPERATION)? != 1 {
            return Err(fixtures::err("expected one literal table write"));
        }
        let mut input: WorkerInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let answer: WorkerAnswer =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        let call = test_operations::calls()
            .into_iter()
            .find(|call| matches!(call, OperatorCall::Rows(_)))
            .ok_or_else(|| fixtures::err("missing literal call"))?;
        if format!("{call:?}") != input.call || !input.tables.is_empty() {
            return Err(fixtures::err("literal input differs from capture"));
        }
        let shape = run_factory::operator_catalog(Off)
            .shape(&call, &[])
            .map_err(fixtures::err)?;
        let OperatorCall::Rows(literals) = call else {
            return Err(fixtures::err("expected a literal table"));
        };
        let literals = literals.as_ref();
        if answer.rows.is_empty()
            || answer.rows.len() != literals.rows.len()
            || answer.names.is_empty()
            || answer.names.len() != answer.kinds.len()
            || !literals
                .columns
                .iter()
                .map(AsRef::as_ref)
                .eq(answer.names.iter().map(String::as_str))
            || answer.kinds.iter().any(|kind| kind != "Symbol")
            || answer
                .rows
                .iter()
                .any(|row| row.len() != answer.names.len())
            || answer.symbols.len() != input.symbols.len()
            || !input.symbols.iter().enumerate().all(|(index, symbol)| {
                u32::try_from(index)
                    .ok()
                    .and_then(|id| answer.symbols.get(&id))
                    == Some(symbol)
            })
        {
            return Err(fixtures::err("invalid literal table or dictionary"));
        }
        let mut expected = answer.rows;
        if REVERSE {
            input.symbols.reverse();
            // The frozen answer uses ordinal IDs. Derive the new expected IDs by
            // reflection, independently of the live interner and writer.
            let count = u64::try_from(input.symbols.len()).map_err(fixtures::err)?;
            let mut changed = false;
            for id in expected.iter_mut().flatten() {
                if *id >= count {
                    return Err(fixtures::err("unknown literal ID"));
                }
                let reversed = count - 1 - *id;
                changed |= *id != reversed;
                *id = reversed;
            }
            if !changed {
                return Err(fixtures::err("reversal must distinguish the literal IDs"));
            }
        }
        let words = crate::kernel_fixture::symbols(Off);
        let mut dictionary = words.layer(&FrozenDictionary::default());
        for (ordinal, symbol) in input.symbols.iter().enumerate() {
            let id = words.intern(&mut dictionary, symbol.as_bytes().into());
            if usize::try_from(u32::from(id)) != Ok(ordinal) {
                return Err(fixtures::err(
                    "literal dictionary IDs must follow insertion order",
                ));
            }
        }
        let rows = literals
            .rows
            .iter()
            .map(|row| {
                row.cells
                    .iter()
                    .map(|text| words.intern(&mut dictionary, text.as_ref().as_bytes().into()))
                    .collect()
            })
            .collect();
        Ok(Preparation {
            prepared: LiteralBatch {
                worker: kit,
                shape,
                rows,
            },
            expected,
        })
    }

    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let mut out = TestWriter::new(&state.shape);
        <P::Rows as RowsOutputServicePort<_>>::Writer::from((
            state.worker.output_policy(),
            &mut out,
        ))
        .write_rows(&state.rows);
        TableWrite::finish(out)
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "literal-words",
            if actual.rows_as_words() == *expected {
                Ok(())
            } else {
                Err(fixtures::err("literal words differ from captured ordinals"))
            },
        );
    }
}

/// Restore the two inputs and keep one traversal workspace for the measured call.
struct DfsInputs<P, D> {
    /// Traversal selected independently of column access.
    traversal: D,
    /// Worker selected at registration.
    pair: P,
    /// Root and edge tables in argument order.
    inputs: [(Shape, TestTable); 2],
    /// Captured column choices.
    arguments: OrderedDfsArguments,
    /// Output layout derived from the typed call.
    output: Shape,
    /// Storage borrowed by the kernel.
    walk: Walk,
}

/// Change one visit number without changing the schema or the number of rows.
#[derive(PartialEq)]
struct Visits(WorkerAnswer);
impl Counterexample<DirectDfsReplay> for Visits {
    fn change(&mut self) -> Result<(), ReplayError> {
        let first = self
            .0
            .rows
            .first_mut()
            .and_then(|row| row.last_mut())
            .ok_or_else(|| fixtures::err("missing captured visit number"))?;
        *first ^= 1;
        Ok(())
    }
}

/// Measure only the traversal entered through the open pair.
struct DirectDfsReplay;
impl<P: PairedBindingServicePort + 'static, D: OrderedDfsKernelServicePort + 'static>
    ReplayCase<RecordingKit, (P, D)> for DirectDfsReplay
{
    const OPERATION: OperationId = OperationId::new("kernel.direct-ordered-dfs");
    type Prepared = DfsInputs<P, D>;
    type Expected = Visits;
    type Output<'a>
        = Result<TestTable, OperatorFault>
    where
        Self::Prepared: 'a;

    fn prepare(
        capture: &Capture,
        (pair, traversal): (P, D),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<RecordingKit, (P, D)>>::OPERATION)? != 1 {
            return Err(fixtures::err("expected a single direct DFS invocation"));
        }
        let input: WorkerInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let answer: WorkerAnswer =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        if answer.rows.is_empty()
            || answer.names.is_empty()
            || answer.kinds.len() != answer.names.len()
            || answer
                .rows
                .iter()
                .any(|row| row.len() != answer.names.len())
        {
            return Err(fixtures::err("expected complete nonempty DFS visits"));
        }
        let [roots, edges] = input.tables.as_slice() else {
            return Err(fixtures::err("expected DFS roots and edges"));
        };
        let inputs = [roots.to_table()?, edges.to_table()?];
        let call = test_operations::calls()
            .into_iter()
            .find(|call| matches!(call, OperatorCall::OrderedDfs(_)))
            .ok_or_else(|| fixtures::err("captured DFS call changed"))?;
        if format!("{call:?}") != input.call {
            return Err(fixtures::err("DFS arguments differ from capture"));
        }
        let output = run_factory::operator_catalog(Off)
            .shape(&call, &[&inputs[0].0, &inputs[1].0])
            .map_err(fixtures::err)?;
        let OperatorCall::OrderedDfs(arguments) = call else {
            return Err(fixtures::err("expected ordered DFS"));
        };
        // This kernel emits the numeric visit ordinal last and does not intern words.
        // Reject captures that would need a different oracle before touching the worker.
        if answer.names.last().map(String::as_str) != Some(arguments.output.as_ref())
            || answer.kinds.last().map(String::as_str) != Some("Number")
            || !answer
                .symbols
                .iter()
                .enumerate()
                .all(|(index, (key, text))| {
                    usize::try_from(*key) == Ok(index) && input.symbols.get(index) == Some(text)
                })
            || answer.symbols.len() != input.symbols.len()
        {
            return Err(fixtures::err(
                "invalid DFS visit column or changed dictionary",
            ));
        }
        Ok(Preparation {
            prepared: DfsInputs {
                pair,
                traversal,
                inputs,
                arguments,
                output,
                walk: Walk::default(),
            },
            expected: Visits(answer),
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let [(root_shape, roots), (edge_shape, edges)] = &state.inputs;
        let mut writer = TestWriter::new(&state.output);
        {
            let left = roots.reader();
            let right = edges.reader();
            let pair = P::Pair::from((state.pair.pair_policy(), &left, &right, [], &mut writer));
            D::Session::from((&state.traversal, OrderedLoan::from((pair, &mut state.walk))))
                .write_ordered_dfs(&state.arguments, root_shape, edge_shape)?;
        }
        Ok(TableWrite::finish(writer))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-visits",
            actual.map_err(fixtures::err).and_then(|table| {
                let answer = &expected.0;
                if !table.names().eq(answer.names.iter().map(String::as_str))
                    || !table
                        .shape()
                        .as_ref()
                        .iter()
                        .map(|column| format!("{:?}", column.kind))
                        .eq(answer.kinds.iter().cloned())
                    || table.rows_as_words() != answer.rows
                {
                    return Err(fixtures::err(
                        "ordered DFS schema or visit rows differ from capture",
                    ));
                }
                Ok(())
            }),
        );
    }
}

/// Restore a fresh pair and observe one kernel call per sample.
pub(super) fn direct_ordered_dfs(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    const POINT: &str =
        "ryo_operators::operator_catalog::concepts::ordered_dfs_kernel::service::write_ordered_dfs";
    suite.run_with::<DirectDfsReplay, _>(
        &Capture::manifest(&directory.join("ordered-dfs")),
        |kit| {
            (
                run_factory::paired_columns(Off),
                ordered_dfs::new(kit.at_point(POINT)),
            )
        },
    )
}

/// Measure the physical edge stream and publication separately from worker dispatch.
pub(super) fn graph_loan_replays(suite: &mut Suite, directory: &Path) -> Result<(), ReplayError> {
    suite.run_with::<GraphReplay<true>, _>(
        &Capture::manifest(&directory.join("cycles")),
        |kit| {
            let scope =
                kit.at_point("ryo_operators::kernels::concepts::graph_read_binding::service::read");
            indexes::new(scope.clone(), readers::new(scope))
        },
    )?;
    suite.run_with::<GraphReplay<false>, _>(&Capture::manifest(&directory.join("closure")), |kit| {
        let scope = kit.at_point(
            "ryo_operators::kernels::concepts::graph_index_binding::service::write_graph",
        );
        indexes::new(scope.clone(), readers::new(scope))
    })
}
