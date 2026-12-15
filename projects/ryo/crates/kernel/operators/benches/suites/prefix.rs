//! Measured syntax prefix planning, execution and restoration.
use super::operator_catalog::{PrefixInput, SyntaxQuery, prefix_shape, prefix_steps};
use ryo_operators::{self as ops, Prepare as _};
use ryo_replay::{Capture, OperationId, OracleChecks, Preparation, ReplayCase, ReplayError};
use ryo_tree::tree_read::types::Presence;
/// Compile a captured prefix before activating any file-local matchers.
pub(super) fn compile_prefix<Tree, Words, Prefix>(
    file_tree: (Tree, Prefix),
    dictionaries: Words,
    input: &PrefixInput,
    kit: ryo_replay::ComponentKit,
) -> Result<crate::builder::Work<ryo_replay::ComponentKit, Tree, Words, Prefix>, ops::OperatorFault>
where
    Prefix: ryo_operators::prefix::interface::PrefixServicePort,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
{
    use crate::{
        builder,
        tables::{Store, TestTable},
    };
    use ops::prepare::service as plan;
    let (mut dictionary, grammar_kinds, grammar_fields) = input.grammar();
    let columns = [0.into(), 1.into(), 2.into(), 3.into(), 4.into()];
    let source = ops::PlanInput::Tree(ops::TreeInput {
        relation: 0.into(),
        catalog: ryo_relations::catalog::types::Relation::SyntaxTree,
        slot: 0.into(),
        form: ops::TreeForm::Elements,
        columns: &columns,
    });
    let edges = ops::PlanInput::Tree(ops::TreeInput {
        relation: 1.into(),
        catalog: ryo_relations::catalog::types::Relation::SyntaxChild,
        slot: 1.into(),
        form: ops::TreeForm::Edges,
        columns: &columns,
    });
    let shape = prefix_shape(ops::TreeForm::Elements);
    let steps = prefix_steps(&input.query, source, edges);
    let mut logical = plan::logical_program();
    plan::input(&mut logical, source, shape.clone());
    if matches!(
        input.query,
        SyntaxQuery::Union { .. } | SyntaxQuery::Edge { .. } | SyntaxQuery::Sibling { .. }
    ) {
        plan::input(&mut logical, edges, prefix_shape(ops::TreeForm::Edges));
    }
    let node = steps
        .iter()
        .map(|(call, inputs)| {
            plan::node(
                &mut logical,
                ops::LogicalNode {
                    call,
                    inputs: ops::PlanInputList(inputs),
                    scope: ops::StepScope::PerFile,
                },
            )
        })
        .last()
        .ok_or(ops::OperatorFault::MissingInput)?;
    plan::emit(&mut logical, 0.into(), node, 0.into());
    let kernels = builder::kernels(dictionaries.clone(), kit.clone());
    let plan = ops::PrepareService::new(kernels.clone(), dictionaries.clone(), kit.clone())
        .prepare(&logical, grammar_kinds.vocabulary_words(), &mut dictionary)?;
    let (tree, prefix) = file_tree;
    let worker = ops::FileBuffers::from(Store::<false>::default());
    let text_policy = input.text_policy();
    Ok(builder::Work {
        driver: ops::RunService::new(
            kernels,
            ops::StopsService::new(ryo_operators::FunctionItems::all(), prefix, kit.clone()),
            kit,
        ),
        plan,
        worker,
        input: builder::Inputs {
            tables: vec![TestTable::from_rows(&shape, &[])],
            hosted: Vec::new(),
            closed: false,
            file: 7.into(),
            fail_next_fill: false,
            tree,
            grammar_kinds,
            grammar_fields,
            text_policy,
            extent: ops::NativeExtent::Own,
        },
        context: builder::Context {
            dictionaries,
            dictionary,
            bytes: input.source.as_bytes().to_vec(),
            rendered: std::collections::BTreeMap::new(),
        },
        node,
    })
}

/// Activate a fresh worker against either the original plan or its validated snapshot.
pub(super) fn activate_prefix(
    work: &mut crate::builder::Work<
        ryo_replay::ComponentKit,
        impl ryo_tree::tree_read::interface::TreeReadServicePort,
        impl ryo_symbols::intern::interface::InternServicePort,
        impl ryo_operators::prefix::interface::PrefixServicePort,
    >,
) {
    let scan = <_ as ops::Run<crate::tables::Store>>::prefix(&work.driver);
    scan.begin_active_selection(&mut work.worker);
    scan.activate_root(&mut work.worker, &work.plan, work.node);
    scan.execute_active_pass(
        &work.plan,
        &ops::PrefixPassInput {
            tree: work.input.tree.as_ref(),
            source: work.context.bytes.as_slice().into(),
            kind_words: work.input.grammar_kinds.vocabulary_words(),
            field_words: work.input.grammar_fields.vocabulary_words(),
            text_kinds: &work.input.text_policy,
        },
        |_| ops::NativeExtent::Own,
        &mut work.worker,
    );
}

/// Bind and activate the original file's syntax prefix.
fn prefix_work<Tree, Words, Prefix>(
    file_tree: (Tree, Prefix),
    dictionaries: Words,
    input: &PrefixInput,
    kit: ryo_replay::ComponentKit,
) -> Result<crate::builder::Work<ryo_replay::ComponentKit, Tree, Words, Prefix>, ops::OperatorFault>
where
    Prefix: ryo_operators::prefix::interface::PrefixServicePort,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
{
    let mut work = compile_prefix(file_tree, dictionaries, input, kit)?;
    activate_prefix(&mut work);
    Ok(work)
}

/// Decode one captured file and its independently recorded node IDs.
pub(super) fn prefix_fixture(
    capture: &Capture,
    operation: OperationId,
) -> Result<(PrefixInput, crate::fixtures::Oracle), ReplayError> {
    use crate::fixtures::err;
    if capture.operation_count(operation)? != 1 {
        return Err(err("expected a single prefix program"));
    }
    let input: PrefixInput = serde_json::from_slice(capture.file("input.capture")?).map_err(err)?;
    let dimensions = match input.query {
        SyntaxQuery::Single { .. } => (4, 3),
        SyntaxQuery::Union { .. } | SyntaxQuery::Edge { .. } | SyntaxQuery::Sibling { .. } => {
            (7, 2)
        }
    };
    if (input.kinds.len(), input.tokens.len()) != dimensions {
        return Err(err("captured grammar or token count differs"));
    }
    let expected = crate::fixtures::validate_oracle(
        serde_json::from_slice(capture.file("expected.capture")?).map_err(err)?,
    )?;
    Ok((input, expected))
}

/// Price compilation while verifying all resulting prefix hits.
pub(crate) struct PrefixReplay<T>(std::marker::PhantomData<T>);
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: PrefixTarget,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for PrefixReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        PrefixInput,
        ryo_replay::ComponentKit,
        Words,
        Option<(Tree, Prefix)>,
    );
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<ops::NodeTable<crate::tables::TestTable>, ops::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, (Tree, Bind)),
            >>::OPERATION,
        )?;
        let mut file = file;
        input.populate(&mut file);
        let observer = kit.at_point(T::POINT);
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        Ok(Preparation {
            prepared: (input, observer, dictionaries, Some(file_tree)),
            expected,
        })
    }
    fn run((input, kit, dictionaries, slot): &mut Self::Prepared) -> Self::Output<'_> {
        let file_tree = slot.take().ok_or(ops::OperatorFault::NotRun)?;
        crate::builder::execute(&mut prefix_work(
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
        crate::fixtures::verify(expected, actual, checks);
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
pub(crate) struct HitReplay<T>(std::marker::PhantomData<T>);
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: PrefixTarget,
> ReplayCase<ryo_replay::RecordingKit, (ryo_replay::RecordingKit, Words, (Tree, Bind))>
    for HitReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = crate::builder::Work<ryo_replay::ComponentKit, Tree, Words, Prefix>;
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<ops::NodeTable<crate::tables::TestTable>, ops::OperatorFault>;
    fn prepare(
        capture: &Capture,
        kit: (ryo_replay::RecordingKit, Words, (Tree, Bind)),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let (kit, dictionaries, (file, bind)) = kit;
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                (ryo_replay::RecordingKit, Words, (Tree, Bind)),
            >>::OPERATION,
        )?;
        let mut file = file;
        input.populate(&mut file);
        let observer = kit.at_point(T::POINT);
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        let mut work = compile_prefix(file_tree, dictionaries, &input, observer)
            .map_err(crate::fixtures::err)?;
        let scan = <_ as ops::Run<crate::tables::Store>>::prefix(&work.driver);
        if matches!(input.query, SyntaxQuery::Single { .. }) {
            if scan.has_matchers(&work.plan) != Presence::Present
                || scan.compiled_matcher_count(&work.plan) != 1_usize.into()
                || scan.compiled_node_count(&work.plan) != 1_usize.into()
            {
                return Err(crate::fixtures::err(
                    "expected one matcher bound to the single selection",
                ));
            }
            scan.run_prefix_pass(
                &work.plan,
                &[work.node],
                &ops::PrefixPassInput {
                    tree: work.input.tree.as_ref(),
                    source: work.context.bytes.as_slice().into(),
                    kind_words: work.input.grammar_kinds.vocabulary_words(),
                    field_words: work.input.grammar_fields.vocabulary_words(),
                    text_kinds: &work.input.text_policy,
                },
                |_| ops::NativeExtent::Own,
                &mut work.worker,
            );
            if scan.is_known_empty(
                &work.plan,
                work.node,
                &mut work.worker,
                &work.input,
                &mut work.context,
            ) == Presence::Present
            {
                return Err(crate::fixtures::err(
                    "three matching aliases reported as empty",
                ));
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
        let scan = <_ as ops::Run<crate::tables::Store>>::prefix(&state.driver);
        scan.try_materialize(
            &state.plan,
            state.node,
            &mut state.worker,
            &state.input,
            &mut state.context,
        )?
        .ok_or(ops::OperatorFault::NotRun)
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        crate::fixtures::verify(expected, actual, checks);
    }
}

/// Extract a compiled graph, reconstruct it and check the restored graph's actual rows.
pub(crate) struct SnapshotReplay<T>(std::marker::PhantomData<T>);
impl<
    Bind: FnOnce(ryo_replay::ComponentKit, &Tree) -> Prefix,
    S: ops::SnapshotServicePort + 'static,
    F: FnOnce(ryo_replay::ComponentKit) -> S,
    Prefix: ryo_operators::prefix::interface::PrefixServicePort + 'static,
    Tree: ryo_tree::tree_read::interface::TreeReadServicePort,
    Words: ryo_symbols::intern::interface::InternServicePort,
    T: PrefixTarget,
> ReplayCase<ryo_replay::RecordingKit, ((ryo_replay::RecordingKit, Words, (Tree, Bind)), F)>
    for SnapshotReplay<T>
{
    const OPERATION: OperationId = T::OPERATION;
    type Prepared = (
        crate::builder::Work<ryo_replay::ComponentKit, Tree, Words, Prefix>,
        S,
    );
    type Expected = crate::fixtures::Oracle;
    type Output<'a> = Result<
        Result<ops::NodeTable<crate::tables::TestTable>, ops::OperatorFault>,
        ops::PreparedRestoreFault,
    >;
    fn prepare(
        capture: &Capture,
        kit: ((ryo_replay::RecordingKit, Words, (Tree, Bind)), F),
    ) -> Result<Preparation<Self::Prepared, Self::Expected>, ReplayError> {
        let ((kit, dictionaries, (file, bind)), snapshots) = kit;
        let (input, expected) = prefix_fixture(
            capture,
            <Self as ReplayCase<
                ryo_replay::RecordingKit,
                ((ryo_replay::RecordingKit, Words, (Tree, Bind)), F),
            >>::OPERATION,
        )?;
        let mut file = file;
        input.populate(&mut file);
        let observer = kit.at_point(T::POINT);
        let prefix = bind(observer.clone(), &file);
        let file_tree = (file, prefix);
        let work = compile_prefix(file_tree, dictionaries.clone(), &input, observer.clone())
            .map_err(crate::fixtures::err)?;
        Ok(Preparation {
            prepared: (work, snapshots(observer)),
            expected,
        })
    }
    fn run((work, snapshots): &mut Self::Prepared) -> Self::Output<'_> {
        let snapshot = snapshots.snapshot_prepared(&work.plan);
        work.plan = snapshots.restore_prepared(snapshot)?;
        activate_prefix(work);
        Ok(crate::builder::execute(work))
    }
    fn verify<'a>(expected: &Self::Expected, actual: Self::Output<'a>, checks: &mut OracleChecks)
    where
        Self::Prepared: 'a,
    {
        match actual {
            Ok(rows) => crate::fixtures::verify(expected, rows, checks),
            Err(fault) => checks.check("restore", Err(crate::fixtures::err(format!("{fault:?}")))),
        }
    }
}
