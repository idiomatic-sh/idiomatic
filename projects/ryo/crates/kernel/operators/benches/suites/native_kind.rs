//! Rebuild and check the native syntax-kind captures.
use crate::builder::{Context, Inputs, Work};
use crate::fixtures::Oracle;
use crate::fixtures::Services;
use crate::tables::{Store, TestTable};
use crate::{builder, fixtures};
use instrumentation::Instruments as _;
use instrumentation::MeasurementCount;
use ryo_operators as op;
use ryo_operators::compare::types::{Membership, Scalar};
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::run::concepts::native_rows::interface::NativeRowsServicePort as _;
use ryo_operators::run::concepts::native_tables::interface::NativeTablesServicePort;
use ryo_operators::run::concepts::native_tables::schema::{
    BucketBudget, BucketMaterialize, BucketScan, NativeProjection,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{FileBuffers, WriterSlot};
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
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;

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
pub(crate) struct KindBucket<Tree, Words, Tables> {
    /// Actual file and vocabulary in captured element order.
    input: Inputs<Tree>,
    /// File resources using the same word space as the predicate.
    context: Context<Words>,
    /// Independent worker table store.
    buffers: FileBuffers<Store>,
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
impl<Tree: TreeReadServicePort, Words: InternServicePort, Tables: NativeTablesServicePort + 'static>
    ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Tables))> for KindBucketReplay
{
    const OPERATION: OperationId = OperationId::new("run.materialize-bucket");
    type Prepared = KindBucket<Tree, Words, Tables>;
    type Expected = Oracle;
    type Output<'a>
        = Result<BucketMaterialize<TestTable>, OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        (kit, dictionaries, (mut tree, tables)): (RecordingKit, Words, (Tree, Tables)),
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
                buffers: FileBuffers::from(Store::default()),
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
            },
            extent: state.input.extent,
            file: state.input.file,
            source_ordinal: 0.into(),
            condition: &state.predicate,
            max_bucket_rows: BucketBudget::Unbounded,
        };
        let rows = state
            .tables
            .bind(&mut state.buffers, &state.input, &mut state.context);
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
        let call = OperatorCall::Select(SelectArguments {
            sources: vec![op::operands::types::SelectSource {
                step: 0.into(),
                alias: SourceAlias::Unwritten,
            }],
            columns: SelectedColumns::All,
            condition: RowCondition::Tested(
                PlanExpression::In(ExpressionPair {
                    left: Box::new(fixtures::col_expr(SourceAlias::Unwritten, "kind")),
                    right: Box::new(PlanExpression::List(
                        input
                            .selected
                            .into_iter()
                            .map(|word| PlanExpression::Literal(PlanConstant::Text(word.into())))
                            .collect(),
                    )),
                })
                .into(),
            ),
            count: CountMark::Unmarked,
            probe: ProbeMark::Unmarked,
        });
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
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}
