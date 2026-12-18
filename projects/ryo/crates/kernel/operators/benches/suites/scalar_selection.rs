//! Replay scalar predicates, selection graphs and partition filters.
use super::compare::{self, PredicateInput};
use crate::fixtures;
use crate::fixtures::PartitionGraph;
use crate::fixtures::Services;
use crate::fixtures::{CapturedTable, Oracle, select_item};
use crate::run_factory;
use crate::run_factory::{Context, Inputs, Work};
use crate::tables::{Store, TestTable};
use instrumentation::{Instruments, Off};
use op::prepare::types::PlanInput::Node;
use ryo_operators as op;
use ryo_operators::compare::types::Function;
use ryo_operators::compare::types::{Comparator, SharedExpression, SourceAlias};
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::operands::types::{
    CountMark, ProbeMark, RowCondition, SelectedColumns, SharedItems,
};
use ryo_operators::operator_catalog::errors::OperatorFault;
use ryo_operators::operator_catalog::types::OrderArguments;
use ryo_operators::operator_catalog::types::{AntijoinArguments, OperatorCall, SelectArguments};
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::interface::PrepareServicePort;
use ryo_operators::prepare::types::{
    LogicalNode, LogicalProgram, PlanInput, PlanInputList, StepScope,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::run::types::{NativeExtent, NodeTable};
use ryo_operators::scalar_selection;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, Counterexample, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError, Suite,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::Shape;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::collections::BTreeMap;
use std::path::Path;

/// Only the selected leaf can claim these calls.
const POINT: &str = "ryo_operators::scalar_selection::service::select";

/// Register both historical directions so a constant selector cannot pass.
pub(crate) fn register(suite: &mut Suite, root: &Path) -> Result<(), ReplayError> {
    suite.run_with::<ScalarSelectionReplay, _>(&Capture::manifest(&root.join("affix")), |kit| {
        scalar_selection::factory::new(kit.at_batch_point(POINT))
    })?;
    suite.run_with::<SuffixReplay, _>(&Capture::manifest(&root.join("ends_with")), |kit| {
        scalar_selection::factory::new(kit.at_point(POINT))
    })?;
    Ok(())
}

/// Select the authored affix function once for each historical predicate.
struct ScalarSelectionReplay;

impl Counterexample<ScalarSelectionReplay> for Function {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = if *self == Function::EndsWith {
            Function::StartsWith
        } else {
            Function::EndsWith
        };
        Ok(())
    }
}

impl<S: ScalarSelectionServicePort + 'static> ReplayCase<RecordingKit, S>
    for ScalarSelectionReplay
{
    const OPERATION: OperationId = OperationId::new("compare.select-function");
    type Prepared = (S, [Function; 2]);
    type Expected = [Function; 2];
    type Output<'a> = [Function; 2];

    fn prepare(
        capture: &Capture,
        kit: S,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (rows, answers) =
            compare::prefix_inputs(capture, <Self as ReplayCase<RecordingKit, S>>::OPERATION)?;
        // Each saved answer distinguishes prefix from suffix on the same two spellings.
        let expected = rows
            .iter()
            .zip(answers)
            .map(|([name, left, right], answer)| {
                if name != &answer.name {
                    return Err(fixtures::err("mismatched historical affix assertion"));
                }
                match (
                    left.starts_with(right) == answer.holds,
                    left.ends_with(right) == answer.holds,
                ) {
                    (true, false) => Ok(Function::StartsWith),
                    (false, true) => Ok(Function::EndsWith),
                    _ => Err(fixtures::err("ambiguous historical affix identity")),
                }
            })
            .collect::<Result<Vec<_>, _>>()?;
        Ok(Preparation {
            prepared: (kit, [Function::StartsWith; 2]),
            expected: expected.try_into().map_err(|cases: Vec<Function>| {
                fixtures::err(format!("expected both affix cases, got {}", cases.len()))
            })?,
        })
    }

    fn run((selection, functions): &mut Self::Prepared) -> Self::Output<'_> {
        functions.map(|function| selection.select(function))
    }

    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "function-identities",
            if &actual == expected {
                Ok(())
            } else {
                Err(fixtures::err(format!(
                    "expected {expected:?}, got {actual:?}"
                )))
            },
        );
    }
}

/// The original suffix bind selects exactly one scalar implementation.
struct SuffixReplay;
impl Counterexample<SuffixReplay> for Function {
    fn change(&mut self) -> Result<(), ReplayError> {
        *self = Function::StartsWith;
        Ok(())
    }
}

impl<S: ScalarSelectionServicePort + 'static> ReplayCase<RecordingKit, S> for SuffixReplay {
    const OPERATION: OperationId = OperationId::new("compare.select-suffix");
    type Prepared = S;
    type Expected = Function;
    type Output<'a> = Function;

    fn prepare(capture: &Capture, kit: S) -> Result<Preparation<S, Function>, ReplayError> {
        let input: PredicateInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let answers: Vec<bool> =
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?;
        if capture.operation_count(<Self as ReplayCase<RecordingKit, S>>::OPERATION)? != 1
            || !input
                .subjects
                .iter()
                .map(|word| word.ends_with(&input.right))
                .eq(answers.iter().copied())
            || input
                .subjects
                .iter()
                .map(|word| word.starts_with(&input.right))
                .eq(answers.iter().copied())
        {
            return Err(fixtures::err(
                "historical verdicts must distinguish suffix from prefix",
            ));
        }
        Ok(Preparation {
            prepared: kit,
            expected: Function::EndsWith,
        })
    }

    fn run(state: &mut S) -> Function {
        state.select(Function::EndsWith)
    }

    fn verify<'a>(expected: &Function, actual: Function, checks: &mut OracleChecks)
    where
        S: 'a,
    {
        checks.check(
            "suffix-identity",
            if actual == *expected {
                Ok(())
            } else {
                Err(fixtures::err(format!(
                    "expected {expected:?}, got {actual:?}"
                )))
            },
        );
    }
}

/// Captured inputs for the two-step `Select` replay (1-source filter -> 2-source join + blind dedup).
#[derive(serde::Deserialize)]
struct SelectCaptureInput {
    /// Literal kind filter applied in the first 1-source `Select`.
    kind_filter: i64,
    /// Input node table filtered by the first `Select`.
    nodes: CapturedTable,
    /// Input call table joined by the second `Select`.
    calls: CapturedTable,
}

/// Construct the 1-source filter, 2-source witness-dropping join, and blind-dedup antijoin calls.
fn select_calls(kind_filter: i64) -> [OperatorCall; 3] {
    let step0 = OperatorCall::Select(SelectArguments {
        sources: vec![op::operands::types::SelectSource {
            step: 0.into(),
            alias: SourceAlias::Unwritten,
        }],
        columns: SelectedColumns::Items(SharedItems::from(vec![
            select_item(SourceAlias::Unwritten, "id", "id"),
            select_item(SourceAlias::Unwritten, "file", "file"),
            select_item(SourceAlias::Unwritten, "scope", "scope"),
        ])),
        condition: RowCondition::Tested(SharedExpression::from(fixtures::cmp_expr(
            Comparator::Equal,
            fixtures::col_expr(SourceAlias::Unwritten, "kind"),
            fixtures::whole_expr(kind_filter),
        ))),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let alias_a = SourceAlias::Written("a".to_owned().into());
    let alias_b = SourceAlias::Written("b".to_owned().into());
    let step1 = OperatorCall::Select(SelectArguments {
        sources: vec![
            op::operands::types::SelectSource {
                step: 0.into(),
                alias: alias_a.clone(),
            },
            op::operands::types::SelectSource {
                step: 1.into(),
                alias: alias_b.clone(),
            },
        ],
        columns: SelectedColumns::Items(SharedItems::from(vec![
            select_item(alias_a.clone(), "scope", "scope"),
            select_item(alias_a.clone(), "file", "file"),
        ])),
        condition: RowCondition::Tested(SharedExpression::from(fixtures::and_expr(
            fixtures::cmp_expr(
                Comparator::Equal,
                fixtures::col_expr(alias_a.clone(), "id"),
                fixtures::col_expr(alias_b.clone(), "caller"),
            ),
            fixtures::cmp_expr(
                Comparator::Equal,
                fixtures::col_expr(alias_a, "file"),
                fixtures::col_expr(alias_b, "file"),
            ),
        ))),
        probe: ProbeMark::Unmarked,
        count: CountMark::Unmarked,
    });
    let step2 = OperatorCall::Antijoin(AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["scope".to_owned().into()],
        right_on: vec!["scope".to_owned().into()],
    });
    [step0, step1, step2]
}

/// Decoded relation inputs shared by execution and stop metadata checks.
pub(crate) struct SelectGraph {
    /// Original node filter.
    kind_filter: i64,
    /// Filter input.
    nodes: (Shape, TestTable),
    /// Join input.
    calls: (Shape, TestTable),
}
impl SelectGraph {
    /// Decode captured tables before measuring any production work.
    pub(crate) fn decode(
        capture: &Capture,
        operation: OperationId,
    ) -> Result<(Self, Oracle), ReplayError> {
        if capture.operation_count(operation)? != 1 {
            return Err(fixtures::err("expected one original select invocation"));
        }
        let input: SelectCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
        let expected = fixtures::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
        )?;

        Ok((
            Self {
                kind_filter: input.kind_filter,
                nodes: input.nodes.to_table()?,
                calls: input.calls.to_table()?,
            },
            expected,
        ))
    }
    /// Install the graph including the downstream antijoin that makes the join distinct.
    pub(crate) fn bind<Tree, I, Words, K, D, G>(
        &self,
        file_tree: (Tree, Services<K, D, G>),
        dictionaries: Words,
        kit: I,
        node_source: PlanInput<'_>,
    ) -> Result<Work<Tree, Words, D>, OperatorFault>
    where
        K: KernelPrepareServicePort,
        G: LogicalProgramServicePort,
        D: RunServicePort<Store>,
        Tree: TreeReadServicePort,
        I: Instruments,
        Words: InternServicePort,
    {
        let (nodes_shape, nodes_table) = self.nodes.clone();
        let (calls_shape, calls_table) = self.calls.clone();
        let [step0, step1, step2] = select_calls(self.kind_filter);
        let step0_inputs = [node_source];
        let step1_inputs = [Node(0.into()), PlanInput::Supplied(1.into())];
        let step2_inputs = [node_source, Node(1.into())];
        let builder = &file_tree.1.builder;
        let mut logical = LogicalProgram::default();
        builder.input(&mut logical, node_source, nodes_shape);
        builder.input(&mut logical, PlanInput::Supplied(1.into()), calls_shape);
        let _node0 = builder.node(
            &mut logical,
            LogicalNode {
                call: &step0,
                inputs: PlanInputList(&step0_inputs),
                scope: StepScope::PerFile,
            },
        );
        let node1 = builder.node(
            &mut logical,
            LogicalNode {
                call: &step1,
                inputs: PlanInputList(&step1_inputs),
                scope: StepScope::PerFile,
            },
        );
        let node2 = builder.node(
            &mut logical,
            LogicalNode {
                call: &step2,
                inputs: PlanInputList(&step2_inputs),
                scope: StepScope::PerFile,
            },
        );
        builder.emit(&mut logical, 0_u32.into(), node2, 0_u32.into());
        let mut context = Context {
            dictionaries: dictionaries.clone(),
            rendered: BTreeMap::new(),
            dictionary: dictionaries.layer(&FrozenDictionary::default()),
            bytes: b"fixture text".to_vec(),
        };
        let (
            file_tree,
            Services {
                kernels, worker, ..
            },
        ) = file_tree;
        let prepare = run_factory::planner(
            kernels,
            dictionaries.clone(),
            run_factory::relation_catalog(kit.clone()),
            run_factory::prefix_compiler(dictionaries, kit.clone()),
            kit,
        );
        let plan = PrepareServicePort::prepare(
            &prepare,
            &logical,
            &[],
            FileResourcesServicePort::symbols(&mut context),
        )?;
        let prepared = Work {
            worker,
            plan,
            input: Inputs {
                tables: vec![nodes_table, calls_table],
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
            context,
            node: node1,
        };

        Ok(prepared)
    }
}

/// Run a captured 1-source filter feeding a 2-source equality join with blind distinct projection.
pub(crate) struct SelectReplay;
impl<
    Bind: FnOnce(I, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    I: Instruments,
> ReplayCase<I, (I, Words, (Tree, Bind))> for SelectReplay
{
    const OPERATION: OperationId = OperationId::new("select");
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
        let (input, expected) = SelectGraph::decode(
            capture,
            <Self as ReplayCase<I, (I, Words, (Tree, Bind))>>::OPERATION,
        )?;
        let prepared = input
            .bind(
                file_tree,
                dictionaries.clone(),
                kit,
                PlanInput::Supplied(0.into()),
            )
            .map_err(fixtures::err)?;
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
            fixtures::cmp_expr(
                comparator,
                fixtures::col_expr(SourceAlias::Unwritten, column),
                fixtures::whole_expr(value),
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
            fixtures::cmp_expr(
                Comparator::Equal,
                fixtures::col_expr(driver, "grp"),
                fixtures::col_expr(heavy, "grp"),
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
        .ok_or_else(|| fixtures::err("missing partition output"))?;
    builder.emit(&mut graph, 0.into(), node, 0.into());
    let mut dictionary = crate::kernel_fixture::symbols(Off).layer(&FrozenDictionary::default());
    for symbol in input.symbols {
        let _word = dictionaries.intern(&mut dictionary, symbol.as_bytes().into());
    }
    let (
        file_tree,
        Services {
            kernels, worker, ..
        },
    ) = file_tree;
    let plan = run_factory::planner(
        kernels,
        dictionaries.clone(),
        run_factory::relation_catalog(kit.clone()),
        run_factory::prefix_compiler(dictionaries.clone(), kit.clone()),
        kit,
    )
    .prepare(&graph, &[], &mut dictionary)
    .map_err(fixtures::err)?;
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
