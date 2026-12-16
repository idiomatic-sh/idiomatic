//! Measured syntax prefix planning and execution.
use super::kernel_prepare::{self, PrefixCounts};
use super::operator_catalog;
use super::operator_catalog::{PrefixInput, SyntaxQuery};
use crate::builder::{Context, Inputs, Work};
use crate::fixtures::Oracle;
use crate::fixtures::Services;
use crate::tables::{Store, TestTable};
use crate::{builder, fixtures};
use regex::bytes::Regex;
use ryo_operators::file_run::{factory as file_run, interface::FileRunServicePort as _};
use ryo_operators::kernel_prepare::interface::KernelPrepareServicePort;
use ryo_operators::prefix::factory as prefix_policy;
use ryo_operators::prefix::interface::{PrefixSelectionServicePort as _, PrefixServicePort as _};
use ryo_operators::prefix_pass::interface::PrefixPassServicePort as _;
use ryo_operators::prepare::concepts::logical_program::interface::LogicalProgramServicePort;
use ryo_operators::prepare::concepts::prefix_compilation::interface::PrefixCompilationServicePort;
use ryo_operators::prepare::types::LogicalProgram;
use ryo_operators::run::concepts::{
    prefix_eval::{self, interface::PrefixEvalServicePort as _},
    prefix_materialize::{self, interface::PrefixMaterializeServicePort as _},
    prefix_pattern_eval,
    prefix_union::{self, interface::PrefixUnionServicePort as _},
    row_groups,
};
use ryo_operators::run::interface::RunServicePort;
use ryo_operators::{
    compare::types::Comparator,
    operands::types::ExistsMark,
    prefix::types::{PrefixEpoch, SpanEpochs},
    prepare::concepts::{
        prefix::{
            constants::MAX_PATTERN_REGS,
            schema::{BuiltPattern, ChainState, PrefixCompiler},
            types::{
                AxisPatternDir, ChildCountIdx, ChildCountSpec, ExistentialCheck, NodeCheck,
                PatternChildOrdinal, PatternCountLit, PatternGuard, PrefixAtom, PrefixCondition,
                PrefixPredicateId, PrefixReg, TreePattern,
            },
        },
        prefix_anchors::{self, interface::PrefixAnchorsServicePort as _},
        prefix_fields,
        prefix_pattern_snapshot::{self, interface::PrefixPatternSnapshotServicePort},
        prefix_predicates::{self, interface::PrefixPredicatesServicePort as _},
    },
    run::{
        concepts::{
            prefix_match::{
                self,
                interface::PrefixMatchServicePort,
                types::{AnchorSource, EvalOutcome},
            },
            prefix_pattern_walk::{
                self,
                interface::PrefixPatternWalkServicePort,
                types::{PatternEvalCtx, WalkOutcome},
            },
        },
        types::TextCarriage,
    },
    snapshot::{
        schema::{PredicateIndex, PrefixAtomSnapshot, PrefixConditionSnapshot},
        types::PreparedRestoreFault,
    },
};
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
use ryo_table::table::types::Position;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::{FileSummary, KindBits, Presence};
use std::collections::BTreeMap;
use std::marker::PhantomData;
use std::ops::ControlFlow;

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
    let scan = prefix_eval::factory::new(
        unions.observer().clone(),
        pass,
        patterns.clone(),
        unions.clone(),
    );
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
        operator_catalog::extend_edge(&mut steps);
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
    crate::file_loans::prefix_pass(selection, |_| NativeExtent::Own).execute_active_pass(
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
            let mut active_selection = work.worker.selection();
            active_selection.activate_nodes(&work.plan, &[work.node]);
            crate::file_loans::prefix_pass(active_selection, |_| NativeExtent::Own)
                .execute_active_pass(
                    &work.plan,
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

/// Observe one compilation without adding counters to the historical timings.
pub(crate) struct StagesReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for StagesReplay
{
    const OPERATION: OperationId = OperationId::new("prepare.structural-prefix");
    type Prepared = (
        PrefixInput,
        ComponentKit,
        Words,
        Option<(Tree, Services<K, D, G>)>,
    );
    type Expected = Oracle;
    type Output<'a> = (Result<NodeTable<TestTable>, OperatorFault>, PrefixCounts);
    fn prepare(
        capture: &Capture,
        (kit, words, (mut file, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        input.populate(&mut file);
        let kit =
            kit.at_point("ryo_operators::prepare::concepts::prefix::service::compile_program");
        let services = bind(kit.clone(), &file, words.clone());
        Ok(Preparation {
            prepared: (input, kit, words, Some((file, services))),
            expected,
        })
    }
    fn run((input, kit, words, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let counts = PrefixCounts::default();
        let result = (|| {
            let file = slot.take().ok_or(OperatorFault::NotRun)?;
            let compiler = kernel_prepare::observed_compiler(kit.clone(), words.clone(), &counts);
            let mut work = compile_with(file, words.clone(), input, kit.clone(), compiler, true)?;
            activate_prefix(&mut work);
            builder::execute(&mut work)
        })();
        (result, counts)
    }
    fn verify<'a>(expected: &Oracle, (actual, counts): Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        counts.verify(checks);
        fixtures::verify(expected, actual, checks);
    }
}

/// Isolate anchor selection from the later projection and table writer.
pub(crate) struct PrefixMatchReplay;
impl<
    Bind: FnOnce(ComponentKit, &Tree, Words) -> Services<K, D, G>,
    K: KernelPrepareServicePort + 'static,
    G: LogicalProgramServicePort + 'static,
    D: RunServicePort<Store> + 'static,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
> ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))> for PrefixMatchReplay
{
    const OPERATION: OperationId = OperationId::new("run.walk-prefix");
    type Prepared = (Inputs<Tree>, Vec<u8>, ChainState, TreePattern, ComponentKit);
    type Expected = Vec<u64>;
    type Output<'a> = Result<Vec<u64>, ReplayError>;
    fn prepare(
        capture: &Capture,
        (kit, words, (mut file, bind)): (RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<RecordingKit, (RecordingKit, Words, (Tree, Bind))>>::OPERATION,
        )?;
        input.populate(&mut file);
        let kit = kit
            .at_point("ryo_operators::run::concepts::prefix_match::service::select_rarest_anchor");
        let services = bind(kit.clone(), &file, words.clone());
        let counts = PrefixCounts::default();
        let compiler = kernel_prepare::observed_compiler(kit.clone(), words.clone(), &counts);
        let mut work = compile_with((file, services), words, &input, kit.clone(), compiler, true)
            .map_err(fixtures::err)?;
        let chain = counts
            .edge
            .into_inner()
            .ok_or_else(|| fixtures::err("missing structural edge"))?;
        let anchors =
            prefix_anchors::factory::new(kit.clone(), prefix_fields::factory::new(kit.clone()));
        let built: BuiltPattern = Option::from(anchors.build_tree_pattern(&chain))
            .ok_or_else(|| fixtures::err("no identifier anchor"))?;
        let codec = prefix_pattern_snapshot::factory::new(kit.clone());
        let snapshot = codec.snap_tree_pattern(&built.pattern);
        let no_predicates = 0_usize.into();
        check_span_predicates(&codec, kit.clone())?;
        let pattern = codec
            .restore_tree_pattern(
                snapshot,
                no_predicates,
                work.worker.prefix().compiled_matcher_count(&work.plan),
            )
            .map_err(|fault| fixtures::err(format!("{fault:?}")))?;
        // Request identifier text so a truncated second token must force fallback.
        *work
            .input
            .text_policy
            .get_mut(3)
            .ok_or_else(|| fixtures::err("missing identifier policy"))? = TextCarriage::Carries;
        let ids = expected
            .columns
            .into_iter()
            .next()
            .ok_or_else(|| fixtures::err("missing identifier column"))?;
        Ok(Preparation {
            prepared: (work.input, work.context.bytes, chain, pattern, kit),
            expected: ids,
        })
    }
    fn run((input, bytes, chain, pattern, kit): &mut Self::Prepared) -> Self::Output<'_> {
        let pass = prefix_match::factory::new(kit.clone(), input.tree.lookup().clone());
        let walk = prefix_pattern_walk::factory::new(kit.clone(), pass.clone());
        let file = PrefixPassInput {
            tree: input.tree.as_ref(),
            source: bytes.as_slice().into(),
            kind_words: input.grammar_kinds.vocabulary_words(),
            field_words: input.grammar_fields.vocabulary_words(),
            text_kinds: &input.text_policy,
        };
        let frame = PatternEvalCtx {
            input: &file,
            predicates: &[],
            is_own: Presence::Present,
            limit: FileSummary::from(file.tree).own_end,
            has_embedded: Presence::Absent,
            file_epoch: PrefixEpoch(1),
        };
        identifiers(&pass, &walk, frame, pattern, chain.as_ref())
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        checks.check(
            "ordered-identifiers",
            actual.and_then(|ids| {
                if ids == *expected {
                    Ok(())
                } else {
                    Err(fixtures::err(format!(
                        "unexpected identifier positions {ids:?}"
                    )))
                }
            }),
        );
    }
}

/// Both identifier spellings address the same dictionary word. Only code 3 occurs.
fn identifiers(
    pass: &impl PrefixMatchServicePort,
    walk: &impl PrefixPatternWalkServicePort,
    frame: PatternEvalCtx<'_>,
    pattern: &TreePattern,
    witnesses: &[ExistentialCheck],
) -> Result<Vec<u64>, ReplayError> {
    let codes = [KindBits::from(3), KindBits::from(6)];
    let count = walk.count_codes_postings(&frame, &codes);
    let anchor = pass
        .select_rarest_anchor(
            pattern,
            &[],
            frame.file_epoch,
            frame.is_own,
            &[count; MAX_PATTERN_REGS],
        )
        .map_err(fixtures::err)?;
    if usize::from(anchor.count) != 2
        || !matches!(anchor.source, AnchorSource::KindCodes)
        || walk.presence(&frame, codes[0]) != Presence::Present
        || walk.presence(&frame, codes[1]) != Presence::Absent
    {
        return Err(fixtures::err("identifier postings differ"));
    }
    check_spans(pass, walk, frame, &codes)?;
    let root = Position::from(0);
    let children: Vec<_> = walk.children(&frame, root).collect();
    if children != [Position::from(1), Position::from(2)] {
        return Err(fixtures::err("block children differ"));
    }
    let counts = [ChildCountSpec::default()];
    let leaf = PatternGuard::ChildCountLit(
        PrefixReg::default(),
        ChildCountIdx::default(),
        Comparator::Equal,
        PatternCountLit::default(),
    );
    if walk.eval_guards(&frame, &[leaf], &counts, &[root; MAX_PATTERN_REGS]) != EvalOutcome::NoMatch
    {
        return Err(fixtures::err(
            "block with identifiers passed the leaf guard",
        ));
    }
    let first = PatternGuard::OrdinalLit(
        PrefixReg::default(),
        Comparator::Equal,
        PatternChildOrdinal::default(),
    );
    let mut ids = Vec::new();
    for child in children {
        let parents: Vec<_> = walk
            .axis(
                &frame,
                child,
                AxisPatternDir::Parent,
                &NodeCheck::default(),
                ExistsMark::Unmarked,
                &mut Vec::new(),
            )
            .collect();
        if parents != [ControlFlow::Continue(root)]
            || witnesses.len() != 4
            || witnesses.iter().any(|check| {
                walk.eval_existential_check(&frame, check, child, &mut Vec::new())
                    != EvalOutcome::Match
            })
        {
            return Err(fixtures::err(
                "identifier failed block parent or exclusion check",
            ));
        }
        match walk.eval_guards(&frame, &[leaf, first], &counts, &[child; MAX_PATTERN_REGS]) {
            EvalOutcome::Match => ids.push(u64::from(u32::from(child))),
            EvalOutcome::NoMatch => {}
            EvalOutcome::Fallback => return Err(fixtures::err("ordinal guard declined")),
        }
    }
    Ok(ids)
}

/// A new file epoch invalidates the successful validation of the complete source.
fn check_spans(
    pass: &impl PrefixMatchServicePort,
    walk: &impl PrefixPatternWalkServicePort,
    frame: PatternEvalCtx<'_>,
    codes: &[KindBits],
) -> Result<(), ReplayError> {
    let mut epochs = SpanEpochs::default();
    let short = PrefixPassInput {
        source: b"a".as_slice().into(),
        ..*frame.input
    };
    let truncated = PatternEvalCtx {
        input: &short,
        file_epoch: PrefixEpoch(2),
        ..frame
    };
    if walk.validate_text_buckets(&frame, codes, &[], Presence::Absent, &mut epochs)
        != WalkOutcome::Done
        || walk.validate_text_buckets(&truncated, codes, &[], Presence::Absent, &mut epochs)
            != WalkOutcome::Fallback
        || !matches!(
            pass.validate_text_span(short.tree, short.source, short.text_kinds, 2.into()),
            Err(OperatorFault::InvalidSpan)
        )
    {
        return Err(fixtures::err("truncated identifier validation differs"));
    }
    Ok(())
}

/// The two source bytes occupy separate regex slots, even across a repeated request.
fn check_span_predicates(
    codec: &impl PrefixPatternSnapshotServicePort,
    kit: ComponentKit,
) -> Result<(), ReplayError> {
    let predicates = prefix_predicates::factory::new(kit);
    let mut compiler = PrefixCompiler::default();
    for (source, index) in [("^a$", 0), ("^b$", 1), ("^a$", 0)] {
        let regex = Regex::new(source).map_err(fixtures::err)?;
        let id: PrefixPredicateId =
            Option::from(predicates.intern_span_regex(&mut compiler, &regex))
                .ok_or_else(|| fixtures::err("span predicate declined"))?;
        let actual = PrefixCondition::All(Box::new([PrefixAtom::SpanRegex(id)]));
        let expected = PrefixConditionSnapshot::All(vec![PrefixAtomSnapshot::SpanRegex(
            PredicateIndex(index),
        )]);
        let restored = codec.restore_condition(expected.clone(), 2_usize.into());
        if codec.snap_condition(&actual) != expected
            || !matches!(&restored, Ok(value) if value == &actual)
        {
            return Err(fixtures::err("span predicate index differs"));
        }
        let invalid = codec.restore_condition(expected, 0_usize.into());
        if !matches!(invalid, Err(PreparedRestoreFault::InvalidPrefixIndex)) {
            return Err(fixtures::err("accepted missing span predicate"));
        }
    }
    Ok(())
}
