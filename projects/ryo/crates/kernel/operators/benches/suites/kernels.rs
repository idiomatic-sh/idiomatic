//! Price and verify actual relational row kernels.
use crate::{builder, tables::TestTable};
use instrumentation::Instruments;
use ryo_operators::{self as op, NodeTable};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};

/// Pass-through wrapper exercising the `Kernels::kernel` trait boundary directly in benches.
#[derive(Clone, Debug)]
struct DirectKernel<K>(K);
impl<K: op::KernelPrepare> op::KernelPrepare for DirectKernel<K> {
    fn prepare(
        &self,
        program: &op::PreparedProgram,
        node: op::PlanNodeId,
        inputs: &[&ryo_table::Shape],
        kind_words: &[ryo_table::CellWord],
        symbols: &mut impl ryo_symbols::Intern,
    ) -> Result<op::kernels::types::PreparedStep, op::OperatorFault> {
        self.0.prepare(program, node, inputs, kind_words, symbols)
    }
}
impl<S: ryo_table::Tables, K: op::Kernels<S>> op::Kernels<S> for DirectKernel<K> {
    fn kernel<N, T, M, P, R>(
        &self,
        step: &op::kernels::types::PreparedStep,
        run: &mut op::kernels::types::KernelRun<'_, op::RunService<N, T, M>, S, P, R>,
    ) -> Result<(), op::OperatorFault>
    where
        N: op::Kernels<S>,
        T: op::stops::interface::Stops<S>,
        M: Instruments,
        P: op::PlanInputs<S>,
        R: op::Resources,
    {
        self.0.kernel(step, run)
    }
}

/// Run one complete captured invocation and verify its independent row answer.
pub(crate) struct ProjectReplay;
impl<I: Instruments> ReplayCase<I> for ProjectReplay {
    const OPERATION: OperationId = OperationId::new("project");
    type Prepared = builder::Work<I>;
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        crate::suites::prepare(capture, kit, true, <Self as ReplayCase<I>>::OPERATION)
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}

/// Build an aliased column expression for captured `Select` and `Band` plans.
fn col_expr(alias: op::SourceAlias, name: &str) -> op::PlanExpression {
    op::PlanExpression::Column(op::ExpressionColumn {
        alias,
        column: name.to_owned().into(),
    })
}

/// Build an aliased `SelectItem` projecting one column under its target output name.
fn select_item(alias: op::SourceAlias, column: &str, as_name: &str) -> op::SelectItem {
    op::SelectItem {
        value: col_expr(alias, column),
        name: as_name.to_owned().into(),
    }
}

/// Build a binary comparison expression.
fn cmp_expr(
    comparator: op::Comparator,
    left: op::PlanExpression,
    right: op::PlanExpression,
) -> op::PlanExpression {
    op::PlanExpression::Compare(op::RowComparison {
        comparator,
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Build a logical conjunction expression.
fn and_expr(left: op::PlanExpression, right: op::PlanExpression) -> op::PlanExpression {
    op::PlanExpression::And(op::ExpressionPair {
        left: Box::new(left),
        right: Box::new(right),
    })
}

/// Build a whole-number literal expression.
fn whole_expr(value: i64) -> op::PlanExpression {
    op::PlanExpression::Number(op::PlanNumber::Whole(op::WholeNumber::from(value)))
}

/// Captured inputs for the two-step `Select` replay (1-source filter -> 2-source join + blind dedup).
#[derive(serde::Deserialize)]
struct SelectCaptureInput {
    /// Literal kind filter applied in the first 1-source `Select`.
    kind_filter: i64,
    /// Input node table filtered by the first `Select`.
    nodes: crate::suites::CapturedTable,
    /// Input call table joined by the second `Select`.
    calls: crate::suites::CapturedTable,
}

/// Captured inputs for the multi-equality `Band` join replay.
#[derive(serde::Deserialize)]
struct BandCaptureInput {
    /// Left interval table (`grp`, `scope`, `lo`, `hi`, `tag`).
    left: crate::suites::CapturedTable,
    /// Right point table (`grp`, `scope`, `pos`, `tag`).
    right: crate::suites::CapturedTable,
}

/// Captured inputs for the tree `Axis` traversal replay.
#[derive(serde::Deserialize)]
struct AxisCaptureInput {
    /// Start nodes (`id`, `file`).
    starts: crate::suites::CapturedTable,
    /// Parent-child edge relation (`parent`, `child`, `file`).
    edges: crate::suites::CapturedTable,
    /// Admitted domain nodes (`id`, `file`).
    domain: crate::suites::CapturedTable,
}

/// Captured inputs for the multi-key skewed `Antijoin` replay.
#[derive(serde::Deserialize)]
struct AntijoinCaptureInput {
    /// Left input table.
    left: crate::suites::CapturedTable,
    /// Right input table.
    right: crate::suites::CapturedTable,
    /// Left join key column names.
    left_on: Vec<String>,
    /// Right join key column names.
    right_on: Vec<String>,
}

/// One input row for the 1-to-many `Capture` replay.
#[derive(serde::Deserialize)]
struct CaptureInputRow {
    /// Node identifier.
    id: u64,
    /// Path string interned as a symbol cell.
    path: String,
    /// File identifier.
    file: u64,
}

/// Captured inputs for the 1-to-many `Capture` replay.
#[derive(serde::Deserialize)]
struct CaptureReplayInput {
    /// Pattern containing `{*...}` and `{...}` capture slots.
    pattern: String,
    /// Separator character set restricting non-crossing slots.
    separator: String,
    /// Ordered capture column names emitted by `Capture`.
    captures: Vec<String>,
    /// Input rows before expansion.
    rows: Vec<CaptureInputRow>,
}

/// One expected expanded row from the 1-to-many `Capture` replay.
#[derive(serde::Deserialize, PartialEq, Eq)]
struct CaptureExpectedRow {
    /// Node identifier.
    id: u64,
    /// Original path text.
    path: String,
    /// File identifier.
    file: u64,
    /// First captured prefix segment.
    prefix: String,
    /// Middle captured segment.
    middle: String,
    /// Final leaf segment.
    leaf: String,
}

/// Independently captured expected output for the 1-to-many `Capture` replay.
#[derive(serde::Deserialize)]
pub(crate) struct CaptureExpected {
    /// Expected column names in physical order.
    names: Vec<String>,
    /// Expected expanded rows in encounter order.
    rows: Vec<CaptureExpectedRow>,
}

/// Construct the 1-source filter, 2-source witness-dropping join, and blind-dedup antijoin calls.
fn select_calls(kind_filter: i64) -> [op::OperatorCall; 3] {
    let step0 = op::OperatorCall::Select(op::SelectArguments {
        sources: vec![op::SelectSource {
            step: 0.into(),
            alias: op::SourceAlias::Unwritten,
        }],
        columns: op::SelectedColumns::Items(op::SharedItems::from(vec![
            select_item(op::SourceAlias::Unwritten, "id", "id"),
            select_item(op::SourceAlias::Unwritten, "file", "file"),
            select_item(op::SourceAlias::Unwritten, "scope", "scope"),
        ])),
        condition: op::RowCondition::Tested(op::SharedExpression::from(cmp_expr(
            op::Comparator::Equal,
            col_expr(op::SourceAlias::Unwritten, "kind"),
            whole_expr(kind_filter),
        ))),
        probe: op::ProbeMark::Unmarked,
        count: op::CountMark::Unmarked,
    });
    let alias_a = op::SourceAlias::Written("a".to_owned().into());
    let alias_b = op::SourceAlias::Written("b".to_owned().into());
    let step1 = op::OperatorCall::Select(op::SelectArguments {
        sources: vec![
            op::SelectSource {
                step: 0.into(),
                alias: alias_a.clone(),
            },
            op::SelectSource {
                step: 1.into(),
                alias: alias_b.clone(),
            },
        ],
        columns: op::SelectedColumns::Items(op::SharedItems::from(vec![
            select_item(alias_a.clone(), "scope", "scope"),
            select_item(alias_a.clone(), "file", "file"),
        ])),
        condition: op::RowCondition::Tested(op::SharedExpression::from(and_expr(
            cmp_expr(
                op::Comparator::Equal,
                col_expr(alias_a.clone(), "id"),
                col_expr(alias_b.clone(), "caller"),
            ),
            cmp_expr(
                op::Comparator::Equal,
                col_expr(alias_a, "file"),
                col_expr(alias_b, "file"),
            ),
        ))),
        probe: op::ProbeMark::Unmarked,
        count: op::CountMark::Unmarked,
    });
    let step2 = op::OperatorCall::Antijoin(op::AntijoinArguments {
        left: 0.into(),
        right: 1.into(),
        left_on: vec!["scope".to_owned().into()],
        right_on: vec!["scope".to_owned().into()],
    });
    [step0, step1, step2]
}

/// Run a captured 1-source filter feeding a 2-source equality join with blind distinct projection.
pub(crate) struct SelectReplay;
impl<I: Instruments> ReplayCase<I> for SelectReplay {
    const OPERATION: OperationId = OperationId::new("select");
    type Prepared = builder::Work<I>;
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<I>>::OPERATION)? != 1 {
            return Err(crate::suites::err(
                "expected one original select invocation",
            ));
        }
        let input: SelectCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::suites::err)?;
        let expected = crate::suites::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?)
                .map_err(crate::suites::err)?,
        )?;
        let (nodes_shape, nodes_table) = input.nodes.to_table()?;
        let (calls_shape, calls_table) = input.calls.to_table()?;
        let [step0, step1, step2] = select_calls(input.kind_filter);
        let step0_inputs = [op::PlanInput::Supplied(0.into())];
        let step1_inputs = [
            op::PlanInput::Node(0.into()),
            op::PlanInput::Supplied(1.into()),
        ];
        let step2_inputs = [
            op::PlanInput::Supplied(0.into()),
            op::PlanInput::Node(1.into()),
        ];
        let mut logical = op::prepare::service::logical_program();
        op::prepare::service::input(&mut logical, op::PlanInput::Supplied(0.into()), nodes_shape);
        op::prepare::service::input(&mut logical, op::PlanInput::Supplied(1.into()), calls_shape);
        let _node0 = op::prepare::service::node(
            &mut logical,
            op::LogicalNode {
                call: &step0,
                inputs: op::PlanInputList(&step0_inputs),
                scope: op::StepScope::PerFile,
            },
        );
        let node1 = op::prepare::service::node(
            &mut logical,
            op::LogicalNode {
                call: &step1,
                inputs: op::PlanInputList(&step1_inputs),
                scope: op::StepScope::PerFile,
            },
        );
        let node2 = op::prepare::service::node(
            &mut logical,
            op::LogicalNode {
                call: &step2,
                inputs: op::PlanInputList(&step2_inputs),
                scope: op::StepScope::PerFile,
            },
        );
        op::prepare::service::emit(&mut logical, 0_u32.into(), node2, 0_u32.into());
        let mut context = builder::Context {
            rendered: std::collections::BTreeMap::new(),
            dictionary: ryo_symbols::intern::service::layer(
                &ryo_symbols::FrozenDictionary::default(),
            ),
            bytes: b"fixture text".to_vec(),
        };
        let kernels = builder::kernels(kit.clone());
        let plan = op::Prepare::prepare(
            &op::PrepareService::new(kernels.clone(), kit.clone()),
            &logical,
            &[],
            op::Resources::symbols(&mut context),
        )
        .map_err(crate::suites::err)?;
        let prepared = builder::Work {
            driver: op::RunService::new(kernels, op::StopsService::new(kit.clone()), kit),
            plan,
            worker: op::run::service::open(
                &crate::tables::Store::<false>::default(),
                ryo_table::WorkerShare(1.into()),
            ),
            input: builder::Inputs {
                tables: vec![nodes_table, calls_table],
                hosted: Vec::new(),
                closed: false,
                file: 0.into(),
                fail_next_fill: false,
                tree: ryo_tree::FileTree::default(),
                grammar_kinds: TestTable::vocabulary([]),
                grammar_fields: TestTable::vocabulary([]),
                text_policy: Vec::new(),
                extent: op::NativeExtent::Filled,
            },
            context,
            node: node1,
        };
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}

/// Decode the same multi-equality join for both binding and execution replays.
pub(crate) fn band_invocation(
    capture: &Capture,
    operation: OperationId,
) -> Result<crate::suites::Invocation, ReplayError> {
    if capture.operation_count(operation)? != 1 {
        return Err(crate::suites::err("expected one original band invocation"));
    }
    let input: BandCaptureInput =
        serde_json::from_slice(capture.file("input.capture")?).map_err(crate::suites::err)?;
    let expected = crate::suites::validate_oracle(
        serde_json::from_slice(capture.file("expected.capture")?).map_err(crate::suites::err)?,
    )?;
    let (left_shape, left_table) = input.left.to_table()?;
    let (right_shape, right_table) = input.right.to_table()?;
    let alias_a = op::SourceAlias::Written("a".to_owned().into());
    let alias_b = op::SourceAlias::Written("b".to_owned().into());
    let eq_pred = and_expr(
        cmp_expr(
            op::Comparator::Equal,
            col_expr(alias_a.clone(), "grp"),
            col_expr(alias_b.clone(), "grp"),
        ),
        cmp_expr(
            op::Comparator::Equal,
            col_expr(alias_a.clone(), "scope"),
            col_expr(alias_b.clone(), "scope"),
        ),
    );
    let range_pred = and_expr(
        cmp_expr(
            op::Comparator::GreaterOrEqual,
            col_expr(alias_b.clone(), "pos"),
            col_expr(alias_a.clone(), "lo"),
        ),
        cmp_expr(
            op::Comparator::LessOrEqual,
            col_expr(alias_b.clone(), "pos"),
            col_expr(alias_a.clone(), "hi"),
        ),
    );
    let tag_pred = and_expr(
        cmp_expr(
            op::Comparator::Greater,
            col_expr(alias_a.clone(), "tag"),
            whole_expr(0),
        ),
        cmp_expr(
            op::Comparator::Greater,
            col_expr(alias_b.clone(), "tag"),
            whole_expr(0),
        ),
    );
    let call = op::OperatorCall::Select(op::SelectArguments {
        sources: vec![
            op::SelectSource {
                step: 0.into(),
                alias: alias_a.clone(),
            },
            op::SelectSource {
                step: 1.into(),
                alias: alias_b,
            },
        ],
        columns: op::SelectedColumns::Items(op::SharedItems::from(vec![
            select_item(alias_a.clone(), "grp", "grp"),
            select_item(alias_a.clone(), "scope", "scope"),
            select_item(alias_a.clone(), "lo", "lo"),
            select_item(alias_a, "hi", "hi"),
        ])),
        condition: op::RowCondition::Tested(op::SharedExpression::from(and_expr(
            and_expr(eq_pred, range_pred),
            tag_pred,
        ))),
        probe: op::ProbeMark::Probed(1.into()),
        count: op::CountMark::Unmarked,
    });

    Ok(crate::suites::Invocation {
        call,
        shapes: vec![left_shape, right_shape],
        tables: vec![left_table, right_table],
        oracle: expected,
    })
}

/// Run a captured multi-equality band join exercising `operators.kernel.select.band`.
pub(crate) struct BandReplay;
impl<I: Instruments> ReplayCase<I> for BandReplay {
    const OPERATION: OperationId = OperationId::new("band");
    type Prepared = builder::Work<I>;
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let crate::suites::Invocation {
            call,
            shapes,
            tables,
            oracle: expected,
        } = band_invocation(capture, <Self as ReplayCase<I>>::OPERATION)?;
        let prepared = builder::restore(
            &call,
            [
                op::PlanInput::Supplied(0.into()),
                op::PlanInput::Supplied(1.into()),
            ],
            &shapes,
            tables,
            kit,
        )
        .map_err(crate::suites::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}

/// Run a captured transitive descendant `Axis` traversal over a multi-depth syntax forest.
pub(crate) struct AxisReplay;
impl<I: Instruments> ReplayCase<I> for AxisReplay {
    const OPERATION: OperationId = OperationId::new("axis");
    type Prepared = builder::Work<I>;
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<I>>::OPERATION)? != 1 {
            return Err(crate::suites::err("expected one original axis invocation"));
        }
        let input: AxisCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::suites::err)?;
        let expected = crate::suites::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?)
                .map_err(crate::suites::err)?,
        )?;
        let (starts_shape, starts_table) = input.starts.to_table()?;
        let (edges_shape, edges_table) = input.edges.to_table()?;
        let (domain_shape, domain_table) = input.domain.to_table()?;
        let call = op::OperatorCall::Axis(op::AxisArguments {
            from: 0.into(),
            relation: 1.into(),
            direction: op::Direction::Descendant,
            domain: 2.into(),
            exists: op::ExistsMark::Unmarked,
        });
        let prepared = builder::restore(
            &call,
            [
                op::PlanInput::Supplied(0.into()),
                op::PlanInput::Supplied(1.into()),
                op::PlanInput::Supplied(2.into()),
            ],
            &[starts_shape, edges_shape, domain_shape],
            vec![starts_table, edges_table, domain_table],
            kit,
        )
        .map_err(crate::suites::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}

/// Run a captured multi-key `Antijoin` with a heavily skewed first key column.
pub(crate) struct AntijoinReplay;
impl<I: Instruments> ReplayCase<I> for AntijoinReplay {
    const OPERATION: OperationId = OperationId::new("antijoin");
    type Prepared = builder::Work<I>;
    type Expected = crate::suites::Oracle;
    type Output<'a>
        = Result<NodeTable<TestTable>, op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        if capture.operation_count(<Self as ReplayCase<I>>::OPERATION)? != 1 {
            return Err(crate::suites::err(
                "expected one original antijoin invocation",
            ));
        }
        let input: AntijoinCaptureInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::suites::err)?;
        let expected = crate::suites::validate_oracle(
            serde_json::from_slice(capture.file("expected.capture")?)
                .map_err(crate::suites::err)?,
        )?;
        let (left_shape, left_table) = input.left.to_table()?;
        let (right_shape, right_table) = input.right.to_table()?;
        let call = op::OperatorCall::Antijoin(op::AntijoinArguments {
            left: 0.into(),
            right: 1.into(),
            left_on: input.left_on.into_iter().map(Into::into).collect(),
            right_on: input.right_on.into_iter().map(Into::into).collect(),
        });
        let prepared = builder::restore(
            &call,
            [
                op::PlanInput::Supplied(0.into()),
                op::PlanInput::Supplied(1.into()),
            ],
            &[left_shape, right_shape],
            vec![left_table, right_table],
            kit,
        )
        .map_err(crate::suites::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        builder::execute(state)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::suites::verify(expected, actual, checks);
    }
}

/// Decode one interned symbol word from `dictionary` into UTF-8 text.
fn decode_symbol(dictionary: &ryo_symbols::Dictionary, word: u64) -> Result<String, ReplayError> {
    use ryo_symbols::Lookup as _;
    let id = u32::try_from(word).map_err(crate::suites::err)?;
    let bytes: &[u8] = dictionary.text(id.into()).into();
    std::str::from_utf8(bytes)
        .map(str::to_owned)
        .map_err(crate::suites::err)
}

/// Decode one expanded capture output row into its comparable string/integer record.
fn decode_capture_row(
    row: &[u64],
    dictionary: &ryo_symbols::Dictionary,
) -> Result<CaptureExpectedRow, ReplayError> {
    let &[id, path_word, file, prefix_word, middle_word, leaf_word] = row else {
        return Err(crate::suites::err("unexpected capture output width"));
    };
    Ok(CaptureExpectedRow {
        id,
        path: decode_symbol(dictionary, path_word)?,
        file,
        prefix: decode_symbol(dictionary, prefix_word)?,
        middle: decode_symbol(dictionary, middle_word)?,
        leaf: decode_symbol(dictionary, leaf_word)?,
    })
}

/// Run a captured 1-to-many pattern `Capture` and verify every decoded capture spelling.
pub(crate) struct CaptureReplay;
impl<I: Instruments> ReplayCase<I> for CaptureReplay {
    const OPERATION: OperationId = OperationId::new("capture");
    type Prepared = builder::Work<I>;
    type Expected = CaptureExpected;
    type Output<'a>
        = Result<(NodeTable<TestTable>, &'a ryo_symbols::Dictionary), op::OperatorFault>
    where
        Self::Prepared: 'a;
    fn prepare(
        capture: &Capture,
        kit: I,
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        use ryo_symbols::Intern as _;
        if capture.operation_count(<Self as ReplayCase<I>>::OPERATION)? != 1 {
            return Err(crate::suites::err(
                "expected one original capture invocation",
            ));
        }
        let input: CaptureReplayInput =
            serde_json::from_slice(capture.file("input.capture")?).map_err(crate::suites::err)?;
        let expected: CaptureExpected = serde_json::from_slice(capture.file("expected.capture")?)
            .map_err(crate::suites::err)?;
        let mut dictionary =
            ryo_symbols::intern::service::layer(&ryo_symbols::FrozenDictionary::default());
        let shape = ryo_table::Shape::from(vec![
            ryo_table::ShapeColumn {
                name: "id".to_owned().into(),
                kind: ryo_table::CellKind::Node,
            },
            ryo_table::ShapeColumn {
                name: "path".to_owned().into(),
                kind: ryo_table::CellKind::Symbol,
            },
            ryo_table::ShapeColumn {
                name: "file".to_owned().into(),
                kind: ryo_table::CellKind::File,
            },
        ]);
        let mut raw_rows = Vec::with_capacity(input.rows.len());
        for row in &input.rows {
            let symbol = u64::from(u32::from(dictionary.intern(row.path.as_bytes().into())));
            raw_rows.push([row.id, symbol, row.file]);
        }
        let table = TestTable::from_rows(
            &shape,
            &raw_rows
                .iter()
                .map(<[u64; 3]>::as_slice)
                .collect::<Vec<_>>(),
        );
        let separator = if input.separator.is_empty() {
            op::CaptureSeparator::Unwritten
        } else {
            op::CaptureSeparator::Written(input.separator.into())
        };
        let call = op::OperatorCall::Capture(op::CaptureArguments {
            from: 0.into(),
            path: "path".to_owned().into(),
            pattern: input.pattern.into(),
            captures: input.captures.into_iter().map(Into::into).collect(),
            separator,
        });
        let sources = [op::PlanInput::Supplied(0.into())];
        let prepared =
            builder::using_dictionary(&[(&call, &sources)], &[shape], vec![table], kit, dictionary)
                .map_err(crate::suites::err)?;
        Ok(Preparation { prepared, expected })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let output = builder::execute(state)?;
        Ok((output, &state.context.dictionary))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        use ryo_table::StoredRead as _;
        let Ok((NodeTable::Materialized(table), dictionary)) = actual else {
            checks.check(
                "nonempty-output",
                Err(crate::suites::err("capture returned nonempty table")),
            );
            return;
        };
        let check = |holds: bool, label: &str| {
            if holds {
                Ok(())
            } else {
                Err(crate::suites::err(label))
            }
        };
        checks.check(
            "logical-row-count",
            check(
                expected.rows.len() == usize::from(table.rows()),
                "row count differs",
            ),
        );
        checks.check(
            "ordered-output-names",
            check(
                table.names().eq(expected.names.iter().map(String::as_str)),
                "output schema differs",
            ),
        );
        let decoded = table
            .rows_as_words()
            .iter()
            .map(|row| decode_capture_row(row, dictionary))
            .collect::<Result<Vec<_>, _>>();
        checks.check(
            "ordered-captured-spellings",
            decoded.and_then(|rows| check(rows == expected.rows, "captured spellings differ")),
        );
    }
}
/// Exercise the operation selected by the catalog through Run with warm file-local storage.
pub(crate) fn measure(bencher: divan::Bencher<'_, '_>, size: u32, kind: op::OperatorName) {
    let mut work = crate::suites::checked(
        crate::test_operations::workload(kind, size, instrumentation::Off),
        "registered kernel binds",
    );
    let check = crate::suites::checked(builder::execute(&mut work), "registered kernel executes");
    assert!(
        !matches!(check, NodeTable::Absent),
        "registered kernel produced no result"
    );
    drop(check);
    op::run::service::ended(&mut work.worker);
    let wrapped = op::RunService::new(
        DirectKernel(builder::kernels(instrumentation::Off)),
        op::StopsService::new(instrumentation::Off),
        instrumentation::Off,
    );
    crate::suites::checked(
        op::Run::run(
            &wrapped,
            &work.plan,
            work.node,
            &mut work.worker,
            &mut work.input,
            &mut work.context,
        ),
        "wrapped kernel executes",
    );
    op::run::service::ended(&mut work.worker);
    bencher.bench_local(|| {
        let rows = crate::suites::checked(builder::execute(&mut work), "checked kernel executes");
        drop(std::hint::black_box(rows));
        op::run::service::ended(&mut work.worker);
    });
}
