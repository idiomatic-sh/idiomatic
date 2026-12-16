//! Measured syntax prefix planning and execution.
use super::operator_catalog;
use super::operator_catalog::{PrefixInput, SyntaxQuery};
use crate::builder::{Context, Inputs, Work};
use crate::fixtures::Oracle;
use crate::fixtures::Services;
use crate::tables::{Store, TestTable};
use crate::{builder, fixtures};
use ryo_operators::file_run::{factory as file_run, interface::FileRunServicePort as _};
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prefix::factory as prefix_policy;
use ryo_operators::prefix::interface::{PrefixSelectionServicePort as _, PrefixServicePort as _};
use ryo_operators::prefix_pass::{factory as prefix_pass, interface::PrefixPassServicePort as _};
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::run::concepts::{
    prefix_eval::{self, interface::PrefixEvalServicePort as _},
    prefix_match,
    prefix_materialize::{self, interface::PrefixMaterializeServicePort as _},
    prefix_pattern_eval, prefix_pattern_walk, prefix_union, row_groups,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::{
    operator_catalog::errors::OperatorFault, prepare::interface::PrepareServicePort as _,
    prepare::types::LogicalNode, prepare::types::PlanInput, prepare::types::PlanInputList,
    prepare::types::StepScope, prepare::types::TreeForm, prepare::types::TreeInput,
    run::types::NativeExtent, run::types::NodeTable, run::types::PrefixPassInput,
};
use ryo_relations::catalog::types::Relation;
use ryo_replay::{
    Capture, ComponentKit, OperationId, OracleChecks, Preparation, RecordingKit, ReplayCase,
    ReplayError,
};
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::Presence;
use std::collections::BTreeMap;
use std::marker::PhantomData;

/// Require the writer's retained recorder to reach union probes and the scanner's
/// retained recorder to reach dispatch. Both paths have independent entry checks.
pub(crate) fn observed_worker<Tree, Words>(
    kit: ComponentKit,
    tree: &Tree,
    words: Words,
) -> Services<
    impl KernelPrepareServicePort + use<Tree, Words>,
    impl RunServicePort<Store> + use<Tree, Words>,
    impl LogicalProgramServicePort + use<Tree, Words>,
>
where
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    let pass = prefix_match::factory::new(kit.clone(), tree.lookup().clone());
    let walk = prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
    let patterns = prefix_pattern_eval::factory::new(kit.clone(), pass.clone(), walk);
    let tables = prefix_materialize::factory::new(
        kit.clone(),
        pass.clone(),
        patterns.clone(),
        row_groups::factory::new(kit.clone()),
    );
    let unions =
        prefix_union::factory::new(tables.observer().clone(), patterns.clone(), tables.clone());
    let scan = prefix_eval::factory::new(kit.clone(), pass, patterns.clone(), unions.clone());
    let policy = prefix_policy::new(scan.observer().clone(), scan, patterns, tables, unions);
    fixtures::with_prefix(kit, policy, words)
}

/// Compile a captured prefix before activating any file-local matchers.
pub(super) fn compile_prefix<Tree, Words, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    input: &PrefixInput,
    kit: ComponentKit,
) -> Result<Work<Tree, Words, D>, OperatorFault>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    let compiler = builder::prefix_compiler(dictionaries.clone(), kit.clone());
    compile_with(file_tree, dictionaries, input, kit, compiler, false)
}

/// Bind the captured graph with the selected prefix stages.
pub(super) fn compile_with<Tree, Words, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    input: &PrefixInput,
    kit: ComponentKit,
    compiler: impl PrefixCompilationServicePort + Sync,
    extend: bool,
) -> Result<Work<Tree, Words, D>, OperatorFault>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    let (mut dictionary, grammar_kinds, grammar_fields) = input.grammar();
    let columns = [0.into(), 1.into(), 2.into(), 3.into(), 4.into()];
    let source = PlanInput::Tree(TreeInput {
        relation: 0.into(),
        catalog: Relation::SyntaxTree,
        slot: 0.into(),
        form: TreeForm::Elements,
        columns: &columns,
    });
    let edges = PlanInput::Tree(TreeInput {
        relation: 1.into(),
        catalog: Relation::SyntaxChild,
        slot: 1.into(),
        form: TreeForm::Edges,
        columns: &columns,
    });
    let shape = operator_catalog::prefix_shape(TreeForm::Elements);
    let mut steps = operator_catalog::prefix_steps(&input.query, source, edges);
    if extend {
        super::prefix_query::extend_edge(&mut steps);
    }
    let builder = &file_tree.1.builder;
    let mut logical = LogicalProgram::default();
    builder.input(&mut logical, source, shape.clone());
    if matches!(
        input.query,
        SyntaxQuery::Union { .. } | SyntaxQuery::Edge { .. } | SyntaxQuery::Sibling { .. }
    ) {
        builder.input(
            &mut logical,
            edges,
            operator_catalog::prefix_shape(TreeForm::Edges),
        );
    }
    let node = steps
        .iter()
        .map(|(call, inputs)| {
            builder.node(
                &mut logical,
                LogicalNode {
                    call,
                    inputs: PlanInputList(inputs),
                    scope: StepScope::PerFile,
                },
            )
        })
        .last()
        .ok_or(OperatorFault::MissingInput)?;
    builder.emit(&mut logical, 0.into(), node, 0.into());
    let (
        tree,
        Services {
            kernels, worker, ..
        },
    ) = file_tree;
    let plan = builder::planner(
        kernels,
        dictionaries.clone(),
        builder::relation_catalog(kit.clone()),
        compiler,
        kit,
    )
    .prepare(&logical, grammar_kinds.vocabulary_words(), &mut dictionary)?;
    let text_policy = input.text_policy();
    Ok(Work {
        plan,
        worker,
        input: Inputs {
            tables: vec![TestTable::from_rows(&shape, &[])],
            hosted: Vec::new(),
            closed: false,
            file: 7.into(),
            fail_next_fill: false,
            tree,
            grammar_kinds,
            grammar_fields,
            text_policy,
            extent: NativeExtent::Own,
        },
        context: Context {
            dictionaries,
            dictionary,
            bytes: input.source.as_bytes().to_vec(),
            rendered: BTreeMap::new(),
        },
        node,
    })
}

/// Activate a fresh worker against either the original plan or its validated snapshot.
pub(super) fn activate_prefix(
    work: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) {
    let mut selection = work.worker.selection();
    selection.begin_active_selection();
    selection.activate_root(&work.plan, work.node);
    prefix_pass::new(selection, |_| NativeExtent::Own).execute_active_pass(
        &work.plan,
        &PrefixPassInput {
            tree: work.input.tree.as_ref(),
            source: work.context.bytes.as_slice().into(),
            kind_words: work.input.grammar_kinds.vocabulary_words(),
            field_words: work.input.grammar_fields.vocabulary_words(),
            text_kinds: &work.input.text_policy,
        },
    );
}

/// Bind and activate the original file's syntax prefix.
fn prefix_work<Tree, Words, K, D, G>(
    file_tree: (Tree, Services<K, D, G>),
    dictionaries: Words,
    input: &PrefixInput,
    kit: ComponentKit,
) -> Result<Work<Tree, Words, D>, OperatorFault>
where
    K: KernelPrepareServicePort,
    G: LogicalProgramServicePort,
    D: RunServicePort<Store>,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
{
    let mut work = compile_prefix(file_tree, dictionaries, input, kit)?;
    activate_prefix(&mut work);
    Ok(work)
}

/// Decode one captured file and its independently recorded node IDs.
pub(super) fn prefix_fixture(
    capture: &Capture,
    operation: OperationId,
) -> Result<(PrefixInput, Oracle), ReplayError> {
    if capture.operation_count(operation)? != 1 {
        return Err(fixtures::err("expected a single prefix program"));
    }
    let input: PrefixInput =
        serde_json::from_slice(capture.file("input.capture")?).map_err(fixtures::err)?;
    let dimensions = match input.query {
        SyntaxQuery::Single { .. } => (4, 3),
        SyntaxQuery::Union { .. } | SyntaxQuery::Edge { .. } | SyntaxQuery::Sibling { .. } => {
            (7, 2)
        }
    };
    if (input.kinds.len(), input.tokens.len()) != dimensions {
        return Err(fixtures::err("captured grammar or token count differs"));
    }
    let expected = fixtures::validate_oracle(
        serde_json::from_slice(capture.file("expected.capture")?).map_err(fixtures::err)?,
    )?;
    Ok((input, expected))
}

/// Price compilation while verifying all resulting prefix hits.
pub(crate) struct PrefixReplay<T>(PhantomData<T>);
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: PrefixTarget,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for PrefixReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        PrefixInput,
        ComponentKit,
        Words,
        Option<(Tree, Services<K, D, G>)>,
    );
    type Expected = Oracle;
    type Output<'a> = Result<NodeTable<TestTable>, OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        let mut file = file;
        input.populate(&mut file);
        let observer = kit.at_point(T::POINT);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        Ok(Preparation {
            prepared: (input, observer, dictionaries, Some(file_tree)),
            expected,
        })
    }
    fn run((input, kit, dictionaries, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let file_tree = slot.take().ok_or(OperatorFault::NotRun)?;
        builder::execute(&mut prefix_work(
            file_tree,
            dictionaries.clone(),
            input,
            kit.clone(),
        )?)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        fixtures::verify(expected, actual, checks);
    }
}

/// Select the planner or worker entry that owns a syntax operation.
pub(crate) trait PrefixTarget {
    /// Manifest operation.
    const OPERATION: OperationId;
    /// Single priced service entry.
    const POINT: &'static str;
}

/// Time hit materialization after compiling and activating the prefix.
pub(crate) struct HitReplay<T, const PROBE: bool = false>(PhantomData<T>);

impl<
    const PROBE: bool,
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    T: PrefixTarget,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for HitReplay<T, PROBE>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = Work<Tree, Words, D>;
    type Expected = Oracle;
    type Output<'a> = (
        Option<Presence>,
        Result<NodeTable<TestTable>, OperatorFault>,
    );
    fn prepare(
        capture: &Capture,
        kit: (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        let mut file = file;
        input.populate(&mut file);
        let observer = kit.at_point(T::POINT);
        let services = bind(observer.clone(), &file, dictionaries.clone());
        let file_tree = (file, services);
        let mut work =
            compile_prefix(file_tree, dictionaries, &input, observer).map_err(fixtures::err)?;
        let scan = work.worker.prefix();
        if matches!(input.query, SyntaxQuery::Single { .. }) {
            if scan.has_matchers(&work.plan) != Presence::Present
                || scan.compiled_matcher_count(&work.plan) != 1_usize.into()
                || scan.compiled_node_count(&work.plan) != 1_usize.into()
            {
                return Err(fixtures::err(
                    "expected one matcher bound to the single selection",
                ));
            }
            prefix_pass::new(work.worker.selection(), |_| NativeExtent::Own).run_prefix_pass(
                &work.plan,
                &[work.node],
                &PrefixPassInput {
                    tree: work.input.tree.as_ref(),
                    source: work.context.bytes.as_slice().into(),
                    kind_words: work.input.grammar_kinds.vocabulary_words(),
                    field_words: work.input.grammar_fields.vocabulary_words(),
                    text_kinds: &work.input.text_policy,
                },
            );
            if file_run::new(&mut work.worker, &mut work.input, &mut work.context)
                .is_known_empty(&work.plan, work.node)
                == Presence::Present
            {
                return Err(fixtures::err("three matching aliases reported as empty"));
            }
        } else {
            activate_prefix(&mut work);
        }
        Ok(Preparation {
            prepared: work,
            expected,
        })
    }
    fn run(state: &mut Self::Prepared) -> Self::Output<'_> {
        let mut file = file_run::new(&mut state.worker, &mut state.input, &mut state.context);
        let empty = PROBE.then(|| file.is_known_empty(&state.plan, state.node));
        let table = file
            .try_materialize(&state.plan, state.node)
            .and_then(|answer| Option::from(answer).ok_or(OperatorFault::NotRun));
        (empty, table)
    }
    fn verify<'a>(
        expected: &Self::Expected,
        (empty, actual): Self::Output<'a>,
        checks: &mut OracleChecks,
    ) where
        Self::Prepared: 'a,
    {
        if PROBE {
            let answer = if expected.rows == 0 {
                Presence::Present
            } else {
                Presence::Absent
            };
            checks.check(
                "known-empty",
                if empty == Some(answer) {
                    Ok(())
                } else {
                    Err(fixtures::err("speculative prefix answer differs"))
                },
            );
        }
        fixtures::verify(expected, actual, checks);
    }
}
