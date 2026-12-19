//! Full-file projection replays and isolated native input and grouping stages.
use super::operator_catalog;
use crate::fixtures::Oracle;
use crate::fixtures::Services;
use crate::run_factory::{Context, Inputs, Work};
use crate::tables::{Store, TestTable};
use crate::{fixtures, run_factory};
use instrumentation::Instruments;
use instrumentation::MeasurementCount;
use instrumentation::Off;
use op::operands::types::{Direction, ExistsMark};
use op::operator_catalog::types::AxisArguments;
use ryo_operators::run::concepts::group_keys::interface::GroupKeysServicePort as _;
use ryo_operators::run::concepts::row_groups::interface::RowGroupsServicePort;
use ryo_operators::run::concepts::row_groups::schema::{DistinctRows, Groups, Occurrence};
use ryo_table::column_read::interface::ColumnReadServicePort as _;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::ColumnNumber;
use ryo_table::table::types::{RowHit, RowNumber};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

use ryo_operators as op;
use ryo_operators::compare::types::{Membership, Scalar};
use ryo_operators::frame_owner::interface::FrameOwnerServicePort;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::run::concepts::native_rows::interface::NativeRowsServicePort as _;
use ryo_operators::run::concepts::native_tables::interface::NativeTablesServicePort;
use ryo_operators::run::concepts::native_tables::schema::{
    BucketBudget, BucketMaterialize, BucketScan, NativeProjection,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::WriterSlot;
use ryo_operators::{
    compare::types::ExpressionPair, compare::types::PlanConstant, compare::types::PlanExpression,
    compare::types::SourceAlias, operands::types::CountMark, operands::types::ProbeMark,
    operands::types::RowCondition, operands::types::SelectedColumns,
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorCall,
    operator_catalog::types::SelectArguments, prepare::types::PlanInput, prepare::types::TreeForm,
    prepare::types::TreeInput, run::types::NativeExtent, run::types::NodeTable,
};
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, ComponentKit, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit,
    ReplayCase, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;

/// Run one complete captured invocation and verify its independent row answer.
pub(crate) struct ProjectReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for ProjectReplay
{
    const OPERATION: OperationId = OperationId::new("project");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: (I, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (tree, bind)) = kit;
        let services = bind(kit.clone(), &tree, dictionaries.clone());
        let file_tree = (tree, services);
        fixtures::prepare(
            file_tree,
            dictionaries.clone(),
            capture,
            kit,
            true,
            <Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION,
        )
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_factory::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Only the projection order is needed in addition to the restored source.
#[derive(serde::Deserialize)]
struct Selection {
    /// Projected column ordinals.
    selection: Vec<u32>,
}
/// Relevant fragment of the archived invocation.
#[derive(serde::Deserialize)]
struct CaptureInput {
    /// Recorded projection.
    project: Selection,
}

/// Inputs and worker policy restored before timing starts.
pub(crate) struct Projection<G> {
    /// Selected grouping policy.
    service: G,
    /// Restored source.
    table: TestTable,
    /// Projection order.
    columns: Vec<ColumnNumber>,
    /// Source positions.
    rows: Vec<RowNumber>,
    /// Replay instrumentation.
    kit: RecordingKit,
    /// Source cardinality.
    count: MeasurementCount,
}

/// Independent answer in the order of the original recorded output.
#[derive(PartialEq, Eq)]
pub(crate) struct GroupAnswers {
    /// Original positions of new tuples.
    first: Vec<RowNumber>,
    /// Frequencies in encounter order.
    counts: Vec<u64>,
    /// Membership decisions.
    probes: Vec<RowHit>,
    /// Probe the first source row again after discarding all keys.
    after_reset: Option<RowHit>,
}
impl<Owner: ?Sized> Counterexample<Owner> for GroupAnswers {
    fn change(&mut self) -> Result<(), ReplayError> {
        let count = self
            .counts
            .first_mut()
            .ok_or_else(|| fixtures::err("expected a nonempty grouped projection"))?;
        <u64 as Counterexample<Owner>>::change(count)
    }
}
/// Observations from the bulk, incremental and output-field paths.
pub(crate) struct GroupObservations {
    /// Membership of the first input key immediately after worker reset.
    after_reset: Option<RowHit>,
    /// Bulk distinct positions.
    bulk: Vec<RowNumber>,
    /// Incremental distinct positions.
    incremental: Vec<RowNumber>,
    /// Distinct positions from output fields.
    emitted: Vec<RowNumber>,
    /// Frequencies in encounter order.
    counts: Vec<u64>,
    /// Membership decisions.
    probes: Vec<RowHit>,
}
/// Match raw input words against the archived answers without using worker hashes.
fn group_reference(
    table: &TestTable,
    columns: &[ColumnNumber],
    rows: &[RowNumber],
    oracle: &Oracle,
) -> Result<GroupAnswers, ReplayError> {
    let mut first = Vec::new();
    let mut counts = vec![0_u64; oracle.rows];
    let mut probes = Vec::new();
    if columns.len() != oracle.columns.len() {
        return Err(fixtures::err(
            "recorded projection width does not match selection",
        ));
    }
    for &row in rows {
        let ordinal = (0..oracle.rows)
            .find(|&index| {
                columns
                    .iter()
                    .zip(&oracle.columns)
                    .all(|(&column, recorded)| {
                        recorded.get(index).copied() == Some(u64::from(table.cell(row, column)))
                    })
            })
            .ok_or_else(|| fixtures::err("input row missing from archived projection"))?;
        let count = counts
            .get_mut(ordinal)
            .ok_or_else(|| fixtures::err("missing aggregate"))?;
        if *count == 0 {
            if first.len() != ordinal {
                return Err(fixtures::err(
                    "archived projection order differs from first occurrence",
                ));
            }
            first.push(row);
            probes.push(RowHit::Miss);
        } else {
            probes.push(RowHit::Hit);
        }
        *count += 1;
    }
    if first.len() != oracle.rows {
        return Err(fixtures::err("archived projection contains an unused key"));
    }
    Ok(GroupAnswers {
        after_reset: rows.first().map(|_| RowHit::Miss),
        first,
        counts,
        probes,
    })
}

/// Replay grouping directly against the physical source of each captured project.
pub(crate) struct RowGroupsReplay;
impl<G: RowGroupsServicePort + 'static> ReplayCase<RecordingKit, (RecordingKit, G)>
    for RowGroupsReplay
{
    const OPERATION: OperationId = OperationId::new("run.group-keys");
    type Prepared = Projection<G>;
    type Expected = GroupAnswers;
    type Output<'a> = Result<GroupObservations, OperatorFault>;
    fn prepare(
        capture: &Capture,
        (kit, service): (RecordingKit, G),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data = fixtures::invocation(capture, true, OperationId::new("run.group-keys"))?;
        let [table]: [TestTable; 1] =
            data.tables.try_into().map_err(|tables: Vec<TestTable>| {
                fixtures::err(format!(
                    "expected one projection source, got {}",
                    tables.len()
                ))
            })?;
        let capture: CaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let columns = capture
            .project
            .selection
            .into_iter()
            .map(ColumnNumber::from)
            .collect::<Vec<_>>();
        let size = u32::try_from(usize::from(table.rows())).map_err(fixtures::err)?;
        let rows = (0..size).map(RowNumber::from).collect::<Vec<_>>();
        let count = MeasurementCount {
            name: "rows_in".into(),
            value: u64::from(size).into(),
        };
        let expected = group_reference(&table, &columns, &rows, &data.oracle)?;
        Ok(Preparation {
            prepared: Projection {
                service,
                table,
                columns,
                rows,
                kit,
                count,
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let reader = state.table.reader();
        let mut columns = Vec::with_capacity(state.columns.len());
        for &column in &state.columns {
            columns.push(reader.column(column));
        }
        let projected = G::Keys::from((&state.service, &columns));
        let width = u32::try_from(usize::from(state.table.width()))
            .map_err(|_overflow| OperatorFault::NotRun)?;
        let mut fields = Vec::new();
        for column in 0..width {
            fields.push(reader.column(column.into()));
        }
        state.kit.measure_with_counts(
            "operators.run.group-keys".into(),
            std::slice::from_ref(&state.count),
            || {
                let mut aggregate = Groups::<u64>::default();
                let mut keys = DistinctRows::default();
                let mut field_keys = DistinctRows::default();
                let mut bulk = Vec::new();
                let mut incremental = Vec::new();
                let mut emitted = Vec::new();
                let mut probes = Vec::new();
                for &row in &state.rows {
                    let ordinal = if probes.len().is_multiple_of(2) {
                        projected.position(&mut aggregate, row)
                    } else {
                        projected.position_hashed(&mut aggregate, row, projected.row_hash(row))
                    };
                    *state.service.data(&mut aggregate, ordinal)? += 1;
                    let membership =
                        projected.membership(&keys, columns.iter().map(|column| column.at(row)));
                    probes.push(membership);
                    if projected.first(&mut keys, row) == Occurrence::First {
                        incremental.push(row);
                    }
                    if state.service.first_output_fields(
                        &mut field_keys,
                        &fields,
                        &state.columns,
                        row,
                    ) == Occurrence::First
                    {
                        emitted.push(row);
                    }
                }
                state.service.reset_distinct(&mut keys);
                let after_reset = state.rows.first().map(|&row| {
                    projected.membership(&keys, columns.iter().map(|column| column.at(row)))
                });
                let _kept = projected.first_rows(&mut keys, state.rows.iter().copied(), &mut bulk);
                let counts = aggregate.into_iter().map(|record| record.value).collect();
                Ok(GroupObservations {
                    after_reset,
                    bulk,
                    incremental,
                    emitted,
                    counts,
                    probes,
                })
            },
        )
    }
    fn verify<'a>(expected: &GroupAnswers, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(answer) => {
                for (name, matched) in [
                    ("bulk-rows", answer.bulk == expected.first),
                    ("incremental-rows", answer.incremental == expected.first),
                    ("field-rows", answer.emitted == expected.first),
                    ("group-counts", answer.counts == expected.counts),
                    ("membership", answer.probes == expected.probes),
                    (
                        "membership-after-reset",
                        answer.after_reset == expected.after_reset,
                    ),
                ] {
                    checks.check(
                        name,
                        matched.then_some(()).ok_or_else(|| fixtures::err(name)),
                    );
                }
            }
            Err(fault) => checks.check("group-counts", Err(fixtures::err(fault))),
        }
    }
}

/// The six original tree elements with their kind, field and byte boundaries.
#[derive(serde::Deserialize)]
struct KindInput {
    /// Grammar spellings in dictionary order.
    kinds: [String; 5],
    /// Positive kind membership test.
    selected: [String; 2],
    /// Root, two nested nodes and three tokens in builder order.
    elements: [(u16, u16, u32, u32); 6],
}

/// Reproduce the captured nested syntax before selecting the worker lookup.
fn populate_kinds(storage: &mut impl TreeReadServicePort, elements: [(u16, u16, u32, u32); 6]) {
    let [root, first, token, second, left, right] = elements;
    let tree = storage.writer(6.into());
    tree.enter_node(root.0.into(), root.1.into(), root.2.into());
    tree.enter_node(first.0.into(), first.1.into(), first.2.into());
    tree.token(
        token.0.into(),
        token.1.into(),
        token.2.into(),
        token.3.into(),
    );
    tree.leave_node(first.3.into());
    tree.enter_node(second.0.into(), second.1.into(), second.2.into());
    for (kind, field, start, end) in [left, right] {
        tree.token(kind.into(), field.into(), start.into(), end.into());
    }
    tree.leave_node(second.3.into());
    tree.leave_node(root.3.into());
    let _root = tree.finished();
}

/// Reconstruct the original two-column relation independently of the answer.
fn kind_shape() -> Shape {
    Shape::from(
        [("id", CellKind::Node), ("kind", CellKind::Symbol)]
            .map(|(name, kind)| ShapeColumn {
                name: name.to_owned().into(),
                kind,
            })
            .to_vec(),
    )
}

/// A native read with input restoration and literal binding completed before timing.
pub(crate) struct KindBucket<Tree, Words, Tables, Frame> {
    /// Actual file and vocabulary in captured element order.
    input: Inputs<Tree>,
    /// File resources using the same word space as the predicate.
    context: Context<Words>,
    /// Independent worker table store.
    frame: Frame,
    /// Materialization policy chosen by the benchmark root.
    tables: Tables,
    /// Prepared columns in the captured order.
    shape: Shape,
    /// Positive membership test for the selected kinds.
    predicate: Scalar,
    /// Recorder and number of captured elements.
    measurement: (RecordingKit, MeasurementCount),
}

/// Materialize kind postings before the select kernel reads the temporary table.
pub(crate) struct KindBucketReplay;
impl<
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    Tables: NativeTablesServicePort + 'static,
    Frame: FrameOwnerServicePort<Store = Store> + 'static,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, (Tables, Frame)))> for KindBucketReplay
{
    const OPERATION: OperationId = OperationId::new("run.materialize-bucket");
    type Prepared = KindBucket<Tree, Words, Tables, Frame>;
    type Expected = Oracle;
    type Output<'a>
        = Result<BucketMaterialize<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, (mut tree, (tables, frame))): (
            RecordingKit,
            Words,
            (Tree, (Tables, Frame)),
        ),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let data: KindInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let mut intern = |name: String| {
            u64::from(u32::from(
                dictionaries.intern(&mut dictionary, name.as_bytes().into()),
            ))
            .into()
        };
        let grammar_kinds = TestTable::vocabulary(data.kinds.map(&mut intern));
        let selected = data
            .selected
            .into_iter()
            .map(|name| Scalar::Value(CellKind::Symbol, intern(name)))
            .collect();
        let predicate = Scalar::Member(
            Box::new(Scalar::Column(0.into(), 1.into(), CellKind::Symbol)),
            selected,
            Membership::Inside,
        );
        let count = MeasurementCount {
            name: "rows_in".into(),
            value: u64::try_from(data.elements.len())
                .map_err(fixtures::err)?
                .into(),
        };
        populate_kinds(&mut tree, data.elements);
        let input = Inputs {
            tables: Vec::new(),
            hosted: Vec::new(),
            closed: false,
            file: 0.into(),
            fail_next_fill: false,
            tree,
            grammar_kinds,
            grammar_fields: TestTable::vocabulary([]),
            text_policy: Vec::new(),
            extent: NativeExtent::Whole,
        };
        let context = Context {
            dictionaries,
            dictionary,
            rendered: BTreeMap::new(),
            bytes: Vec::new(),
        };
        Ok(Preparation {
            prepared: KindBucket {
                input,
                context,
                frame,
                tables,
                shape: kind_shape(),
                predicate,
                measurement: (kit, count),
            },
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let scan = BucketScan {
            projection: NativeProjection {
                writer: WriterSlot::Source,
                shape: &state.shape,
                form: TreeForm::Elements,
                columns: &[0.into(), 1.into()],
                used_columns: ryo_operators::run::types::ColumnMask::ALL,
            },
            extent: state.input.extent,
            file: state.input.file,
            source_ordinal: 0.into(),
            condition: &state.predicate,
            precomputed_required: None,
            max_bucket_rows: BucketBudget::Unbounded,
        };
        let rows = Tables::Rows::from((
            &state.tables,
            state.frame.lend(),
            &state.input,
            &mut state.context,
        ));
        let (kit, count) = &state.measurement;
        kit.measure_with_counts(
            "operators.native.kind-bucket".into(),
            std::slice::from_ref(count),
            || rows.materialize_bucket(scan),
        )
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(BucketMaterialize::Matched(bucket)) => {
                checks.check(
                    "filtered-kind-column",
                    (bucket.column == 1.into())
                        .then_some(())
                        .ok_or_else(|| fixtures::err("expected the kind column")),
                );
                fixtures::verify(expected, Ok(NodeTable::Materialized(bucket.table)), checks);
            }
            Ok(BucketMaterialize::Empty | BucketMaterialize::Declined) => checks.check(
                "filtered-kind-column",
                Err(fixtures::err("recorded kind postings not materialized")),
            ),
            Err(fault) => checks.check("filtered-kind-column", Err(fixtures::err(fault))),
        }
    }
}

/// Restore the indexed kind selection in the original physical worker.
pub(crate) struct KindReplay<const STOP: bool>;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    const STOP: bool,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for KindReplay<STOP>
{
    const OPERATION: OperationId = OperationId::new(if STOP {
        "stop.exclude-kinds"
    } else {
        "run.select-bucket"
    });
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (mut storage, bind)) = kit;
        if capture.operation_count(
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )? != 1
        {
            return Err(fixtures::err("expected one native kind scan"));
        }
        let input: KindInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let words = input.kinds.map(|name| {
            u64::from(u32::from(
                dictionaries.intern(&mut dictionary, name.as_bytes().into()),
            ))
        });
        let shape = kind_shape();
        let call = kind_select(input.selected);
        let columns = [0.into(), 1.into()];
        let source = PlanInput::Tree(TreeInput {
            catalog: Relation::SyntaxTree,
            form: TreeForm::Elements,
            relation: 0.into(),
            slot: 0.into(),
            columns: &columns,
        });
        populate_kinds(&mut storage, input.elements);
        let observer = kit.at_point(if STOP {
            "ryo_operators::stops::concepts::sets::service::excludes_kinds"
        } else {
            "ryo_operators::run::concepts::native_keyed::service::select_bucket"
        });
        let services = bind(observer.clone(), &storage, dictionaries.clone());
        let file_tree = (storage, services);
        let mut prepared = fixtures::restore_dictionary(
            file_tree,
            dictionaries.clone(),
            &[(&call, &[source])],
            &[shape],
            Vec::new(),
            observer,
            dictionary,
        )
        .map_err(fixtures::err)?;
        prepared.input.grammar_kinds = TestTable::vocabulary(words.map(Into::into));
        prepared.input.extent = NativeExtent::Whole;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_factory::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Build the same membership predicate for the native scan and its consuming axis.
fn kind_select<const N: usize>(selected: [String; N]) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![op::operands::types::SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            PlanExpression::In(ExpressionPair {
                left: Box::new(fixtures::col_expr(SourceAlias::Unwritten, "kind")),
                right: Box::new(PlanExpression::List(
                    selected
                        .into_iter()
                        .map(|word| PlanExpression::Literal(PlanConstant::Text(word.into())))
                        .collect(),
                )),
            })
            .into(),
        ),
        count: CountMark::Unmarked,
        probe: ProbeMark::Unmarked,
    })
}
/// Walk from the captured root to its children admitted by the kind filter.
pub(crate) struct NativeAxisReplay;
impl<
    Bind: FnOnce(RecordingKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for NativeAxisReplay
{
    const OPERATION: OperationId = OperationId::new("policy.native-axis");
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, OperatorFault>;
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, (mut storage, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Oracle>, ReplayError> {
        if capture.operation_count(
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )? != 1
        {
            return Err(fixtures::err("expected one native hierarchy walk"));
        }
        let input: KindInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        // Keep this oracle independent of the native kind scan. The root is
        // a candidate too, so a walk that simply echoes the domain must fail.
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("children.capture")?).map_err(fixtures::err)?,
        )?;
        let root_kind = input
            .kinds
            .get(usize::from(input.elements[0].0))
            .ok_or_else(|| fixtures::err("root kind missing from grammar"))?
            .clone();
        let [first, second] = input.selected;
        if root_kind == first || root_kind == second {
            return Err(fixtures::err("native axis needs a distinct root candidate"));
        }
        let select = kind_select([root_kind, first, second]);
        let mut dictionary = dictionaries.layer(&FrozenDictionary::default());
        let words = input.kinds.map(|name| {
            u64::from(u32::from(
                dictionaries.intern(&mut dictionary, name.as_bytes().into()),
            ))
        });
        populate_kinds(&mut storage, input.elements);
        let services = bind(kit, &storage, dictionaries.clone());
        let axis = OperatorCall::Axis(AxisArguments {
            from: 2.into(),
            relation: 1.into(),
            direction: Direction::Child,
            domain: 0.into(),
            exists: ExistsMark::Unmarked,
        });
        let source = PlanInput::Tree(TreeInput {
            catalog: Relation::SyntaxTree,
            form: TreeForm::Elements,
            relation: 0.into(),
            slot: 0.into(),
            columns: &[0.into(), 1.into()],
        });
        let edges = PlanInput::Tree(TreeInput {
            catalog: Relation::SyntaxChild,
            form: TreeForm::Edges,
            relation: 1.into(),
            slot: 1.into(),
            columns: &[],
        });
        let starts = Shape::from(vec![ShapeColumn {
            name: "id".to_owned().into(),
            kind: CellKind::Node,
        }]);
        let root = TestTable::from_rows(&starts, &[&[0]]);
        let mut prepared = fixtures::restore_dictionary(
            (storage, services),
            dictionaries,
            &[
                (&select, &[source]),
                (
                    &axis,
                    &[
                        PlanInput::Supplied(2.into()),
                        edges,
                        PlanInput::Node(0.into()),
                    ],
                ),
            ],
            &[
                kind_shape(),
                operator_catalog::prefix_shape(TreeForm::Edges),
                starts,
            ],
            vec![TestTable::vocabulary([]), TestTable::vocabulary([]), root],
            Off,
            dictionary,
        )
        .map_err(fixtures::err)?;
        prepared.input.extent = NativeExtent::Whole;
        prepared.input.grammar_kinds = TestTable::vocabulary(words.map(Into::into));
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        run_factory::execute(state)
    }
    fn verify<'a>(expected: &Oracle, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}
