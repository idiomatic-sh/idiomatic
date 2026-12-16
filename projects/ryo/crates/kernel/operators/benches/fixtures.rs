//! Restore original ordered cells and execute the actual public evaluation services.
use crate::builder;
use crate::builder::{Context, Inputs, Work};
use crate::tables::{Store, TestTable};
use instrumentation::{Instruments, Off};
use op::prepare::interface::PrepareServicePort as _;
use op::prepare::types::PlanInput::Node;
use ryo_operators as op;
use ryo_operators::active_kernel;
use ryo_operators::active_kernel::interface::{ActiveKernelFactory, ActiveKernelServicePort};
use ryo_operators::compare::types::Comparator;
use ryo_operators::compare::types::ExpressionColumn;
use ryo_operators::compare::types::ExpressionPair;
use ryo_operators::compare::types::FunctionItems;
use ryo_operators::compare::types::PlanExpression;
use ryo_operators::compare::types::PlanNumber;
use ryo_operators::compare::types::RowComparison;
use ryo_operators::compare::types::SourceAlias;
use ryo_operators::compare::types::WholeNumber;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::kernel_prepare::interface::OperatorShapeServicePort;
use ryo_operators::kernels::interface::KernelsServicePort;
use ryo_operators::kernels::types::PreparedStep;
use ryo_operators::operands::types::CountMark;
use ryo_operators::operands::types::ProbeMark;
use ryo_operators::operands::types::RowCondition;
use ryo_operators::operands::types::SelectItem;
use ryo_operators::operands::types::SelectedColumns;
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::AntijoinArguments;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::operator_catalog::types::OrderArguments;
use ryo_operators::operator_catalog::types::ProjectArguments;
use ryo_operators::operator_catalog::types::SelectArguments;
use ryo_operators::operator_catalog::types::UnionArguments;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::types::LogicalNode;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::prepare::types::PlanInput;
use ryo_operators::prepare::types::PlanInputList;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::NativeExtent;
use ryo_operators::run::types::NodeTable;
use ryo_operators::run_driver::interface::RunDriverServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::stops::interface::StopsServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::intern::types::Dictionary;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, CellWord, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::fmt::{Debug, Display};

/// Inputs recorded at the original projection callback.
#[derive(serde::Deserialize)]
struct ProjectSource {
    /// Words from each source column in row order.
    input_columns: Vec<Vec<u64>>,
    /// Names of the original projection operands.
    input_names: Vec<String>,
    /// Optional explicit cell kinds when the captured input includes non-node columns.
    #[serde(default)]
    input_kinds: Vec<String>,
    /// Logical rows before projection.
    input_rows: usize,
    /// Ordinals mapping the input to the output schema.
    selection: Vec<usize>,
}
/// One table recorded at the original union callback.
#[derive(serde::Deserialize)]
struct UnionSource {
    /// One sequence of original words per column.
    columns: Vec<Vec<u64>>,
    /// Column names in physical order.
    names: Vec<String>,
    /// Optional explicit cell kinds when the captured input includes non-node columns.
    #[serde(default)]
    kinds: Vec<String>,
    /// Logical row count, also meaningful for a zero-width table.
    rows: usize,
    /// Ordinals mapping the input to the output schema.
    selection: Vec<usize>,
}
/// The tables passed to union in argument order.
#[derive(serde::Deserialize)]
struct UnionSources {
    /// Original union operands in their encounter order.
    inputs: Vec<UnionSource>,
}
/// Both invocations preserved by the observer.
#[derive(serde::Deserialize)]
struct Input {
    /// The captured projection.
    project: ProjectSource,
    /// The captured union.
    union: UnionSources,
}
/// Independent outputs captured after the original calls returned.
#[derive(serde::Deserialize)]
struct Expected {
    /// The captured projection.
    project: Oracle,
    /// The captured union.
    union: Oracle,
}
/// A captured rectangular table with explicit column names, cell kinds, and word columns.
#[derive(serde::Deserialize)]
pub(crate) struct CapturedTable {
    /// Column names in physical order.
    pub names: Vec<String>,
    /// Explicit cell kinds in column order.
    #[serde(default)]
    pub kinds: Vec<String>,
    /// Logical row count.
    pub rows: usize,
    /// Column-major raw cell words.
    pub columns: Vec<Vec<u64>>,
}

impl CapturedTable {
    /// Restore this captured table into a typed `Shape` and `TestTable`.
    pub(crate) fn to_table(&self) -> Result<(Shape, TestTable), ReplayError> {
        source(&self.columns, &self.names, &self.kinds, self.rows)
    }
}

/// Validate a captured `Oracle` shape before using it for replay verification.
pub(crate) fn validate_oracle(oracle: Oracle) -> Result<Oracle, ReplayError> {
    if oracle.columns.len() != oracle.names.len()
        || oracle.columns.iter().any(|col| col.len() != oracle.rows)
    {
        return Err(err("invalid independent reference answer"));
    }
    Ok(oracle)
}

/// Physical answer from the original executor.
#[derive(serde::Deserialize, Eq, PartialEq)]
pub(crate) struct Oracle {
    /// Column names in physical order.
    pub names: Vec<String>,
    /// Logical row count, also meaningful for a zero-width table.
    pub rows: usize,
    /// One sequence of original words per column.
    pub columns: Vec<Vec<u64>>,
}
/// Retain a diagnostic from fixture restoration or execution.
pub(crate) fn err(message: impl Display) -> ReplayError {
    ReplayError::new(message.to_string())
}
/// Decode one captured cell kind spelling.
fn cell_kind(kind: &str) -> Result<CellKind, ReplayError> {
    match kind {
        "Node" => Ok(CellKind::Node),
        "File" => Ok(CellKind::File),
        "Symbol" => Ok(CellKind::Symbol),
        "Number" => Ok(CellKind::Number),
        "Span" => Ok(CellKind::Span),
        "Flag" => Ok(CellKind::Flag),
        other => Err(err(format!("unexpected captured cell kind {other}"))),
    }
}
/// Rebuild one rectangular input with the recorded column and row order.
pub(crate) fn source(
    columns: &[Vec<u64>],
    names: &[String],
    kinds: &[String],
    rows: usize,
) -> Result<(Shape, TestTable), ReplayError> {
    if columns.len() != names.len()
        || (!kinds.is_empty() && kinds.len() != names.len())
        || columns.iter().any(|column| column.len() != rows)
    {
        return Err(err("invalid captured column dimensions"));
    }
    let shape = Shape::from(
        names
            .iter()
            .enumerate()
            .map(|(index, name)| {
                let kind = match kinds.get(index) {
                    Some(explicit) => cell_kind(explicit)?,
                    None if name == "file" => CellKind::File,
                    None => CellKind::Node,
                };
                Ok(ShapeColumn {
                    name: name.clone().into(),
                    kind,
                })
            })
            .collect::<Result<Vec<_>, ReplayError>>()?,
    );
    let data = (0..rows)
        .map(|row| {
            columns
                .iter()
                .map(|column| {
                    column
                        .get(row)
                        .copied()
                        .ok_or_else(|| err("missing captured word"))
                })
                .collect::<Result<Vec<_>, _>>()
        })
        .collect::<Result<Vec<_>, _>>()?;
    let table = TestTable::from_rows(&shape, &data.iter().map(Vec::as_slice).collect::<Vec<_>>());
    Ok((shape, table))
}
/// The physical inputs and one independent original answer for a captured invocation.
pub(crate) struct Invocation {
    /// Operator arguments reconstructed from the original invocation.
    pub call: OperatorCall,
    /// Original input layouts.
    pub shapes: Vec<Shape>,
    /// Physical inputs in argument order.
    pub tables: Vec<TestTable>,
    /// Independently recorded output.
    pub oracle: Oracle,
}
/// Restore the authenticated row-kernel capture without running a service.
pub(crate) fn invocation(
    cap: &Capture,
    project: bool,
    op: OperationId,
) -> Result<Invocation, ReplayError> {
    if cap.operation_count(op)? != 1 {
        return Err(err("expected one original invocation"));
    }
    let input: Input = serde_json::from_slice(cap.file("input.capture")?).map_err(err)?;
    let expected: Expected = serde_json::from_slice(cap.file("expected.capture")?).map_err(err)?;
    let (operation, shapes, tables, oracle) = if project {
        let dataset = input.project;
        let (shape, table) = source(
            &dataset.input_columns,
            &dataset.input_names,
            &dataset.input_kinds,
            dataset.input_rows,
        )?;
        let columns = dataset
            .selection
            .iter()
            .map(|ordinal| {
                dataset
                    .input_names
                    .get(*ordinal)
                    .cloned()
                    .map(Into::into)
                    .ok_or_else(|| err("bad projection ordinal"))
            })
            .collect::<Result<_, _>>()?;
        (
            OperatorCall::Project(ProjectArguments {
                from: 0.into(),
                columns,
            }),
            vec![shape],
            vec![table],
            expected.project,
        )
    } else {
        let mut shapes = Vec::new();
        let mut tables = Vec::new();
        let [left, _] = input.union.inputs.as_slice() else {
            return Err(err("union requires two original tables"));
        };
        let output_names = &left.names;
        for dataset in &input.union.inputs {
            if dataset
                .selection
                .iter()
                .map(|ordinal| dataset.names.get(*ordinal))
                .ne(output_names.iter().map(Some))
            {
                return Err(err("invalid union correspondence"));
            }
            let (shape, table) = source(
                &dataset.columns,
                &dataset.names,
                &dataset.kinds,
                dataset.rows,
            )?;
            shapes.push(shape);
            tables.push(table);
        }
        (
            OperatorCall::Union(UnionArguments {
                left: 0.into(),
                right: 1.into(),
                extra: Vec::new(),
            }),
            shapes,
            tables,
            expected.union,
        )
    };
    if oracle.columns.len() != oracle.names.len()
        || oracle.columns.iter().any(|col| col.len() != oracle.rows)
    {
        return Err(err("invalid independent reference answer"));
    }
    if oracle.rows == 0 {
        return Err(err(
            "historical Project and Union captures require nonempty output",
        ));
    }
    Ok(Invocation {
        call: operation,
        shapes,
        tables,
        oracle,
    })
}

/// Kernel preparation and execution share the same configured operations.
pub(crate) struct Services<K, D, G> {
    /// Register logical graph inputs outside the kernel binding stage.
    pub(crate) builder: G,
    /// Prepare the same kernels used by the driver.
    pub(crate) kernels: K,
    /// Execute prepared operations on the replay's store.
    pub(crate) worker: D,
}

/// Bind only after the replay has selected its observer and populated its tree.
pub(crate) fn services<I, Tree, Words>(
    kit: I,
    tree: &Tree,
    dictionaries: Words,
) -> Services<
    impl KernelPrepareServicePort + use<I, Tree, Words>,
    impl RunServicePort<Store> + use<I, Tree, Words>,
    impl LogicalProgramServicePort + use<I, Tree, Words>,
>
where
    I: Instruments,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    with_prefix(kit.clone(), builder::prefix(kit, tree), dictionaries)
}

/// Preserve an explicitly selected prefix for the worker construction replay.
pub(crate) fn with_prefix<I, Prefix, Words>(
    kit: I,
    prefix: Prefix,
    dictionaries: Words,
) -> Services<
    impl KernelPrepareServicePort,
    impl RunServicePort<Store>,
    impl LogicalProgramServicePort,
>
where
    I: Instruments,
    Prefix: PrefixServicePort,
    Words: InternServicePort,
{
    configured(kit.clone(), prefix, builder::kernels(dictionaries, kit))
}
/// Keep the worker and planner on the same kernel implementation.
pub(crate) fn configured(
    kit: impl Instruments,
    prefix: impl PrefixServicePort,
    kernels: impl KernelsServicePort<Store, Selection = FunctionItems>,
) -> Services<
    impl KernelPrepareServicePort,
    impl RunServicePort<Store>,
    impl LogicalProgramServicePort,
> {
    let stops = ryo_operators::stops::factory::new(
        ryo_operators::stops::concepts::decision::factory::new(
            builder::evaluation(FunctionItems, &kit),
            ryo_operators::stops::concepts::sets::factory::new(kit.clone()),
            kit.clone(),
        ),
        prefix,
        &kit,
    );
    with_stops(kit, kernels, stops)
}
/// Preserve the caller's choice of observed or ordinary stop decisions.
pub(crate) fn with_stops(
    kit: impl Instruments,
    kernels: impl KernelsServicePort<Store, Selection = FunctionItems>,
    stops: impl StopsServicePort<Store, Selection = FunctionItems>,
) -> Services<
    impl KernelPrepareServicePort,
    impl RunServicePort<Store>,
    impl LogicalProgramServicePort,
> {
    let builder = ryo_operators::prepare::concepts::logical_program::factory::new(kit.clone());
    let worker = op::run::factory::new(
        op::run_driver::factory::new(
            kernels.clone(),
            stops,
            op::run::concepts::evaluate::factory::new(kit.clone()),
            kit.clone(),
        ),
        Store::<false>::default(),
        kit,
    );
    Services {
        builder,
        kernels,
        worker,
    }
}

/// Prepare the graph with the kernels already bound to the replay driver.
pub(crate) fn restore_dictionary<'plan, Tree, I, Words, K, D, G>(
    (
        tree,
        Services {
            kernels,
            worker,
            builder,
        },
    ): (Tree, Services<K, D, G>),
    dictionaries: Words,
    steps: &[(&'plan OperatorCall, &'plan [PlanInput<'plan>])],
    shapes: &[Shape],
    tables: Vec<TestTable>,
    kit: I,
    dictionary: Dictionary,
) -> Result<Work<Tree, Words, D>, OperatorFault>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
{
    builder::with_driver(
        (tree, dictionaries, worker, builder),
        steps,
        shapes,
        tables,
        kit,
        dictionary,
        kernels,
    )
}

/// Restore a replay using its already selected syntax worker.
pub(crate) fn restore_bound<Tree, I, Words, Inputs, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    op: &OperatorCall,
    inputs: Inputs,
    shapes: &[Shape],
    tables: Vec<TestTable>,
    kit: I,
) -> Result<Work<Tree, Words, D>, OperatorFault>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Inputs: IntoIterator<Item = PlanInput<'static>>,
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
{
    let sources = inputs.into_iter().collect::<Vec<_>>();
    restore_graph_bound(
        file_tree,
        dictionaries,
        &[(op, sources.as_slice())],
        shapes,
        tables,
        kit,
    )
}
/// Restore a replay using its already selected syntax worker.
pub(crate) fn restore_graph_bound<'plan, Tree, I, Words, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    steps: &[(&'plan OperatorCall, &'plan [PlanInput<'plan>])],
    shapes: &[Shape],
    tables: Vec<TestTable>,
    kit: I,
) -> Result<Work<Tree, Words, D>, OperatorFault>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
{
    let base = dictionaries.layer(&FrozenDictionary::default());
    restore_dictionary(file_tree, dictionaries, steps, shapes, tables, kit, base)
}

/// A captured worker together with its independently recorded answer.
type PreparedWork<Tree, Words, D> = Preparation<Work<Tree, Words, D>, Oracle>;
/// Build one worker over the captured source tables.
pub(crate) fn prepare<Tree, I, Words, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    cap: &Capture,
    kit: I,
    project: bool,
    op: OperationId,
) -> Result<PreparedWork<Tree, Words, D>, ReplayError>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
{
    prepare_invocation(file_tree, dictionaries, invocation(cap, project, op)?, kit)
}

/// Restore a decoded worker with one supplied source per captured table.
pub(crate) fn prepare_invocation<Tree, I, Words, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    data: Invocation,
    kit: I,
) -> Result<PreparedWork<Tree, Words, D>, ReplayError>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    I: Instruments,
    Words: InternServicePort,
{
    let Invocation {
        call,
        shapes,
        tables,
        oracle,
    } = data;
    let sources = (0..shapes.len()).map(|ordinal| PlanInput::Supplied(ordinal.into()));
    Ok(Preparation {
        prepared: restore_bound(
            file_tree,
            dictionaries,
            &call,
            sources,
            &shapes,
            tables,
            kit,
        )
        .map_err(err)?,
        expected: oracle,
    })
}

/// Compare the output names against the independently captured layout.
pub(crate) fn verify_shape(
    oracle: &Oracle,
    result: Result<Shape, OperatorFault>,
    checks: &mut OracleChecks,
) {
    checks.check(
        "ordered-output-names",
        result.map_err(err).and_then(|shape| {
            if shape
                .as_ref()
                .iter()
                .map(|column| column.name.as_ref())
                .eq(oracle.names.iter().map(String::as_str))
            {
                Ok(())
            } else {
                Err(err("schema differs from the original output"))
            }
        }),
    );
}
/// Compare row count, column names and ordered cell words independently.
pub(crate) fn verify(
    oracle: &Oracle,
    actual: Result<NodeTable<TestTable>, OperatorFault>,
    checks: &mut OracleChecks,
) {
    let Ok(NodeTable::Materialized(table)) = actual else {
        checks.check(
            "materialized-output",
            Err(err(
                "production operation did not return a materialized table",
            )),
        );
        return;
    };
    let check = |holds: bool, label: &str| if holds { Ok(()) } else { Err(err(label)) };
    checks.check(
        "logical-row-count",
        check(
            oracle.rows == usize::from(table.rows()),
            "row count differs",
        ),
    );
    checks.check(
        "ordered-output-names",
        check(
            table.names().eq(oracle.names.iter().map(String::as_str)),
            "output schema differs",
        ),
    );
    let rows = table.rows_as_words();
    checks.check(
        "ordered-cell-words",
        check(
            rows.len() == oracle.rows
                && rows.iter().enumerate().all(|(ordinal, row)| {
                    row.iter()
                        .map(Some)
                        .eq(oracle.columns.iter().map(|column| column.get(ordinal)))
                }),
            "ordered cells differ",
        ),
    );
}

/// Each iteration performs one selected public call and consumes its returned value.
pub(crate) fn repeat<T>(count: u32, mut operation: impl FnMut() -> T) {
    for _ in 0..count {
        drop(std::hint::black_box(operation()));
    }
}

/// Divan requires an infallible callback. A refused operation invalidates its measurement.
#[track_caller]
#[expect(
    clippy::expect_used,
    reason = "Divan cannot return the fixture or operation error to its caller"
)]
pub(crate) fn checked<T, E>(result: Result<T, E>, description: &str) -> T
where
    E: Debug,
{
    result.expect(description)
}

/// Build an aliased column expression for captured `Select` and `Band` plans.
pub(crate) fn col_expr(alias: SourceAlias, name: &str) -> PlanExpression {
    PlanExpression::Column(ExpressionColumn {
        alias,
        column: name.to_owned().into(),
    })
}

/// Build an aliased `SelectItem` projecting one column under its target output name.
pub(crate) fn select_item(alias: SourceAlias, column: &str, as_name: &str) -> SelectItem {
    SelectItem {
        value: col_expr(alias, column),
        name: as_name.to_owned().into(),
    }
}

/// Build a binary comparison expression.
pub(crate) fn cmp_expr(
    comparator: Comparator,
    left: PlanExpression,
    right: PlanExpression,
) -> PlanExpression {
    PlanExpression::Compare(RowComparison {
        comparator,
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Build a logical conjunction expression.
pub(crate) fn and_expr(left: PlanExpression, right: PlanExpression) -> PlanExpression {
    PlanExpression::And(ExpressionPair {
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Build a whole-number literal expression.
pub(crate) fn whole_expr(value: i64) -> PlanExpression {
    PlanExpression::Number(PlanNumber::Whole(WholeNumber::from(value)))
}

/// Tables and symbol order from the seeded partition reference case.
#[derive(serde::Deserialize)]
pub(crate) struct PartitionInput {
    /// Heavy side of the join.
    data: CapturedTable,
    /// Small set of group keys.
    driver: CapturedTable,
    /// Original dictionary encounter order.
    symbols: Vec<String>,
}

/// Select all columns from one filtered input.
fn partition_filter(column: &str, comparator: Comparator, value: i64) -> OperatorCall {
    OperatorCall::Select(SelectArguments {
        sources: vec![op::operands::types::SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::All,
        condition: RowCondition::Tested(
            cmp_expr(
                comparator,
                col_expr(SourceAlias::Unwritten, column),
                whole_expr(value),
            )
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Project the matching group's ordered rows from the restricted side.
fn partition_join() -> OperatorCall {
    let driver = SourceAlias::Written("d".to_owned().into());
    let heavy = SourceAlias::Written("h".to_owned().into());
    OperatorCall::Select(SelectArguments {
        sources: vec![
            op::operands::types::SelectSource {
                step: 0.into(),
                alias: driver.clone(),
            },
            op::operands::types::SelectSource {
                step: 1.into(),
                alias: heavy.clone(),
            },
        ],
        columns: SelectedColumns::Items(
            vec![
                select_item(driver.clone(), "grp", "grp"),
                select_item(heavy.clone(), "val", "val"),
                select_item(heavy.clone(), "rk", "rk"),
                select_item(heavy.clone(), "st", "st"),
            ]
            .into(),
        ),
        condition: RowCondition::Tested(
            cmp_expr(
                Comparator::Equal,
                col_expr(driver, "grp"),
                col_expr(heavy, "grp"),
            )
            .into(),
        ),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    })
}

/// Rebuild the emitted seventeen-node graph using the original catalog slots.
fn partition_steps(
    data: PlanInput<'static>,
    driver: PlanInput<'static>,
) -> Vec<(OperatorCall, Vec<PlanInput<'static>>)> {
    let mut steps = vec![
        (
            partition_filter("val", Comparator::GreaterOrEqual, 0),
            vec![data],
        ),
        (
            partition_filter("val", Comparator::Equal, 4),
            vec![Node(0.into())],
        ),
    ];
    for index in 2_u32..14 {
        let previous = if index == 2 { 0 } else { index - 1 };
        let keys = vec!["grp".to_owned().into(), "val".to_owned().into()];
        steps.push((
            OperatorCall::Antijoin(AntijoinArguments {
                left: 0.into(),
                right: 1.into(),
                left_on: keys.clone(),
                right_on: keys,
            }),
            vec![Node(previous.into()), Node(1.into())],
        ));
    }
    steps.push((
        OperatorCall::Order(OrderArguments {
            from: 0.into(),
            keys: vec!["grp".to_owned().into()],
            by: vec![op::operands::types::OrderComparison {
                column: "val".to_owned().into(),
                kind: op::operands::types::OrderKind::Number,
                direction: op::operands::types::SortDirection::Ascending,
            }],
            position: "pos".to_owned().into(),
            rank: "rk".to_owned().into(),
            step: "st".to_owned().into(),
        }),
        vec![Node(13.into())],
    ));
    steps.push((
        partition_filter("grp", Comparator::GreaterOrEqual, 0),
        vec![driver],
    ));
    steps.push((partition_join(), vec![Node(15.into()), Node(14.into())]));
    steps
}

/// Select the production graph associated with the recorded inputs.
#[derive(Clone, Copy)]
pub(crate) enum PartitionGraph {
    /// An ordered partner behind a long filter chain.
    Ordered,
    /// A driver probes the result of a second difference.
    Nested,
}

/// Restrict a nested relation difference to the three keys in the driver.
fn nested_steps(
    data: PlanInput<'static>,
    driver: PlanInput<'static>,
) -> Vec<(OperatorCall, Vec<PlanInput<'static>>)> {
    let anti = || {
        OperatorCall::Antijoin(AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: vec!["grp".to_owned().into()],
            right_on: vec!["grp".to_owned().into()],
        })
    };
    vec![
        (partition_filter("val", Comparator::Equal, 4), vec![data]),
        (anti(), vec![data, Node(0.into())]),
        (anti(), vec![driver, Node(1.into())]),
    ]
}

/// Restore and bind all supplied relations before the measured probe.
pub(crate) fn partition_work<Tree, Words, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    input: PartitionInput,
    scenario: PartitionGraph,
    kit: impl Instruments,
) -> Result<Work<Tree, Words, D>, ReplayError>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    let (data_shape, data) = input.data.to_table()?;
    let (driver_shape, driver) = input.driver.to_table()?;
    let catalog = |index: u32, slot: usize| PlanInput::Catalog {
        input: index.into(),
        relation: Relation::SyntaxTree,
        slot: slot.into(),
    };
    let data_input = catalog(0, 0);
    let driver_input = catalog(2, 2);
    let steps = match scenario {
        PartitionGraph::Ordered => partition_steps(data_input, driver_input),
        PartitionGraph::Nested => nested_steps(data_input, driver_input),
    };
    let builder = &file_tree.1.builder;
    let mut graph = LogicalProgram::default();
    builder.input(&mut graph, data_input, data_shape.clone());
    builder.input(&mut graph, driver_input, driver_shape);
    let node = steps
        .iter()
        .map(|(call, inputs)| {
            builder.node(
                &mut graph,
                LogicalNode {
                    call,
                    inputs: PlanInputList(inputs),
                    scope: StepScope::PerFile,
                },
            )
        })
        .last()
        .ok_or_else(|| err("missing partition output"))?;
    builder.emit(&mut graph, 0.into(), node, 0.into());
    let mut dictionary = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    for symbol in input.symbols {
        let _word = dictionaries.intern(&mut dictionary, symbol.as_bytes().into());
    }
    let (
        file_tree,
        Services {
            kernels, worker, ..
        },
    ) = file_tree;
    let plan = builder::planner(
        kernels,
        dictionaries.clone(),
        builder::relation_catalog(kit.clone()),
        builder::prefix_compiler(dictionaries.clone(), kit.clone()),
        kit,
    )
    .prepare(&graph, &[], &mut dictionary)
    .map_err(err)?;
    Ok(Work {
        worker,
        plan,
        input: Inputs {
            tables: vec![data, TestTable::from_rows(&data_shape, &[]), driver],
            hosted: Vec::new(),
            closed: false,
            file: 0.into(),
            fail_next_fill: false,
            tree: file_tree,
            grammar_kinds: TestTable::vocabulary([]),
            grammar_fields: TestTable::vocabulary([]),
            text_policy: Vec::new(),
            extent: NativeExtent::Filled,
        },
        context: Context {
            dictionaries,
            dictionary,
            bytes: b"fixture text".to_vec(),
            rendered: BTreeMap::new(),
        },
        node,
    })
}

impl<Owner: ?Sized> Counterexample<Owner> for Oracle {
    fn change(&mut self) -> Result<(), ReplayError> {
        <Vec<String> as Counterexample<Owner>>::change(&mut self.names)?;
        Ok(())
    }
}

/// Pass-through wrapper exercising the `KernelsServicePort::kernel` trait boundary directly in benches.
#[derive(Clone, Debug)]
pub(crate) struct DirectKernel<K>(pub(crate) K);
impl<K: KernelPrepareServicePort> OperatorShapeServicePort<OperatorCall> for DirectKernel<K> {
    fn shape_of(&self, call: &OperatorCall, inputs: &[&Shape]) -> Result<Shape, OperatorFault> {
        self.0.shape_of(call, inputs)
    }
}
impl<K: KernelPrepareServicePort> KernelPrepareServicePort for DirectKernel<K> {
    fn prepare(
        &self,
        program: &PreparedProgram,
        node: PlanNodeId,
        inputs: &[&Shape],
        kind_words: &[CellWord],
        symbols: &mut Dictionary,
    ) -> Result<PreparedStep, OperatorFault> {
        self.0.prepare(program, node, inputs, kind_words, symbols)
    }
}
impl<S: WorkerTablesServicePort, K: KernelsServicePort<S>> KernelsServicePort<S>
    for DirectKernel<K>
{
    type Selection = K::Selection;
}

impl<S: WorkerTablesServicePort, K: KernelsServicePort<S>> ActiveKernelFactory<S>
    for DirectKernel<K>
{
    fn bind<'a, D, P, R>(
        kernels: &'a Self,
        driver: &'a D,
        inputs: &'a mut P,
        resources: &'a mut R,
    ) -> impl ActiveKernelServicePort<'a, S> + 'a
    where
        S: 'a,
        D: RunDriverServicePort<S>,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        active_kernel::factory::new(&kernels.0, driver, inputs, resources)
    }
}

/// Defer binding until the case selects its component recorder and populates its file.
pub(crate) fn bind_scan<Tree, Words, Bind>(
    tree: Tree,
    (kit, dictionaries): (RecordingKit, Words),
    bind: Bind,
) -> (RecordingKit, Words, (Tree, Bind)) {
    (kit, dictionaries, (tree, bind))
}

/// Prepare just the symbol service for programs without a file.
pub(crate) fn bind_words(kit: RecordingKit) -> (RecordingKit, impl InternServicePort) {
    (kit, ryo_symbols::factory::new(Off))
}
