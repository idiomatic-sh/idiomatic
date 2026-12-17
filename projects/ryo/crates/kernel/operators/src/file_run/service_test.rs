//! Exercise the same file contract on the outer worker and nested producer.
use super::interface::FileSessionServicePort;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorCall;
use crate::operator_catalog::types::OperatorName;
use crate::prefix::types::PrefixResolution;
use crate::prefix::types::{MatcherEvalStatus, MatcherFileState, PrefixHitOffset};
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixCondition, PrefixDedup, PrefixMatcher, PrefixMatcherId,
    PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::types::PlanInput;
use crate::prepare::types::PreparedProgram;
use crate::prepare::types_test as prepared;
use crate::run::interface::RunServicePort;
use crate::run::service_test::Calls;
use crate::run::types::FileBuffers;
use crate::run::types::NodeTable;
use crate::run::types::{NativeExtent, TextCarriage};
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::steps::types::PlanNodeId;
use crate::stops::types::StopAnswer;
use crate::test_operations;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::{self, Work};
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::Presence;

impl PartialEq for NodeTable<TestTable> {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Absent, Self::Absent) | (Self::Empty, Self::Empty) => true,
            (Self::Materialized(left), Self::Materialized(right)) => {
                left.shape() == right.shape() && left.rows_as_words() == right.rows_as_words()
            }
            _ => false,
        }
    }
}

/// A prefix refusal must leave an unrelated physical as-of available.
pub(crate) fn check(
    service: &mut impl FileSessionServicePort<Table = TestTable>,
    plan: &PreparedProgram,
    node: PlanNodeId,
) {
    let base = PlanNodeId::from(0);
    assert_eq!(
        service.try_materialize(plan, base),
        Err(OperatorFault::InvalidSpan)
    );
    assert_eq!(
        service.try_materialize(plan, node),
        Ok(PrefixResolution::Fallback)
    );
    assert_eq!(
        service.as_of_excluding(plan, base, &[]),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        service.run(plan, u32::MAX.into()),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(service.stopped(plan, node), StopAnswer::Proceed);
    assert_eq!(service.is_known_empty(plan, node), Presence::Absent);
    assert_eq!(service.as_of_excluding(plan, node, &[1.into()]), Ok(()));
    assert_eq!(service.run(plan, node), Ok(()));
}

/// A projection must remain available after the wrong operation and an absent node.
pub(crate) fn project(
    service: &mut impl FileSessionServicePort<Table = TestTable>,
    plan: &PreparedProgram,
    node: PlanNodeId,
) {
    assert_eq!(
        service.as_of_excluding(plan, node, &[]),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(
        service.run(plan, u32::MAX.into()),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(service.stopped(plan, node), StopAnswer::Proceed);
    assert_eq!(service.is_known_empty(plan, node), Presence::Absent);
    assert_eq!(
        service.try_materialize(plan, node),
        Ok(PrefixResolution::Fallback)
    );
    assert_eq!(service.run(plan, node), Ok(()));
    assert_eq!(service.run(plan, node), Ok(()));
}

#[test]
fn repeated_demands_after_failure_share_one_materialization() -> Result<(), OperatorFault> {
    let kit = Recorder::default();
    let mut work = test_operations::workload(OperatorName::Project, 3, kit.clone())?;
    project(
        &mut work.worker.file()(&mut work.input, &mut work.context),
        &work.plan,
        work.node,
    );
    assert_eq!(kit, Calls("operators.worker.run", 3));
    assert_eq!(u64::from(work.worker.counts().step_runs), 1);
    let NodeTable::Materialized(output) = work.worker.table(work.node) else {
        panic!("expected projected rows")
    };
    assert_eq!(output.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    Ok(())
}

#[test]
fn excluded_files_leave_only_the_requested_keys() -> Result<(), OperatorFault> {
    let mut work = matcher()?;
    seed_match(work.worker.frame_mut(), MatcherEvalStatus::HitsOwn);
    check(
        &mut work.worker.file()(&mut work.input, &mut work.context),
        &work.plan,
        work.node,
    );
    assert!(matches!(work.worker.table(0.into()), NodeTable::Absent));
    let NodeTable::Materialized(rows) = work.worker.table(work.node) else {
        panic!("missing retained keys")
    };
    assert_eq!(rows.rows_as_words(), [[0, 0], [2, 2]]);
    Ok(())
}

#[test]
fn a_fresh_as_of_removes_only_keys_from_excluded_files() -> Result<(), OperatorFault> {
    for (excluded, expected) in [
        (vec![], vec![[0, 0], [1, 1], [2, 2]]),
        // File 0 owns nodes 0 and 2. Key 0 belongs to nodes 0 and 1.
        (vec![0.into()], vec![[1, 1]]),
        (vec![1.into()], vec![[0, 0], [2, 2]]),
    ] {
        let mut work = matcher()?;
        work.worker.file()(&mut work.input, &mut work.context)
            .as_of_excluding(&work.plan, work.node, &excluded)?;
        let NodeTable::Materialized(rows) = work.worker.table(work.node) else {
            panic!("missing as-of output")
        };
        // Nearest visits hash groups. Compare every pair, including duplicates.
        let mut pairs = rows.rows_as_words();
        pairs.sort_unstable();
        assert_eq!(pairs, expected);
    }
    Ok(())
}

/// A one-token prefix whose span extends beyond the supplied file bytes.
pub(crate) fn matcher() -> Result<
    Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
    OperatorFault,
> {
    let as_of = test_operations::calls()
        .into_iter()
        .find(|call| matches!(call, OperatorCall::AsOf(_)))
        .ok_or(OperatorFault::WrongOperation)?;
    let schema = test_operations::schema();
    let rows = TestTable::from_rows(
        &schema,
        &[
            &[0, 0, 1, 0, 0, 0, 7, 0, 0, 0],
            &[1, 0, 1, 0, 1, 0, 7, 1, 0, 1],
            &[2, 2, 3, 1, 2, 0, 7, 0, 0, 2],
        ],
    );
    let mut work = test_worker::restore_graph(
        test_worker::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &[
            (
                &OperatorCall::Base(0.into()),
                &[PlanInput::Relation(0.into())],
            ),
            (
                &as_of,
                &[PlanInput::Relation(0.into()), PlanInput::Relation(1.into())],
            ),
        ],
        &[schema.clone(), schema],
        vec![rows.clone(), rows],
        Off,
    )?;
    work.input.extent = NativeExtent::Own;
    work.input.text_policy = vec![TextCarriage::Omitted, TextCarriage::Carries];
    work.context.bytes.clear();
    {
        let writer = work.input.tree.writer(2.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.token(1.into(), 0.into(), 0.into(), 1.into());
        writer.leave_node(1.into());
        let _root = writer.finished();
    }

    let prefix = &mut prepared::edit_graph(&mut work.plan).prefix;
    prefix.node_to_matcher = Box::from([Some(PrefixMatcherId(0)), None]);
    prefix.node_to_binding = Box::from([
        Some(PrefixNodeBinding {
            matcher: PrefixMatcherId(0),
            output: Box::from([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]),
            dedup: PrefixDedup::None,
            mode: PrefixMaterializeMode::Direct,
        }),
        None,
    ]);
    prefix.matchers = Box::from([PrefixMatcher {
        relation: 0.into(),
        edges_relation: None,
        plan: MatcherPlan::SingleNode {
            required_kinds: Box::default(),
            condition: PrefixCondition::Always,
            reads_base_text: Presence::Present,
            needs_text: Presence::Present,
            needs_span: Presence::Absent,
        },
    }]);

    Ok(work)
}

/// Install the requested observation of the matcher in this frame's current epoch.
pub(crate) fn seed_match(frame: &mut FileBuffers<Store>, status: MatcherEvalStatus) {
    let scratch = frame.scratch.prefix.get_or_insert_default();
    scratch.hit_positions.push(1.into());
    scratch.states.push(MatcherFileState {
        epoch: scratch.file_epoch,
        status,
        hit_end: PrefixHitOffset(1),
        ..Default::default()
    });
}

#[test]
fn worker_and_driver_recorders_stay_separate() -> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let outer = Recorder::default();
    let nested = Recorder::default();
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let functions = kernels.selected_functions().clone();
    let driver = crate::run_driver::factory::new(
        kernels,
        crate::stops::factory::new(
            crate::stops::concepts::decision::factory::new(
                test_worker::evaluation(functions, &Off),
                crate::stops::concepts::sets::factory::new(Off),
                Off,
            ),
            work.worker.prefix().clone(),
            &Off,
        ),
        test_worker::evaluator(Off),
        crate::fact_selection::factory::new(nested.clone(), crate::write_policy::factory::new),
        nested.clone(),
    );
    let mut worker = crate::run::factory::new(
        driver,
        crate::frame_owner::factory::new(
            Store::<false>::default(),
            outer.clone(),
            crate::write_policy::factory::new,
        ),
        crate::file_run::factory::new,
    );
    // A failed file session must release the frame without replacing either recorder.
    assert_eq!(
        worker.file()(&mut work.input, &mut work.context).run(&work.plan, u32::MAX.into()),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(outer, Calls("operators.worker.run", 1));
    assert_eq!(nested, Calls("operators.run", 1));
    assert_eq!(nested, Calls("operators.kernel.project", 0));
    assert_eq!(outer, Calls("operators.run", 0));
    assert_eq!(nested, Calls("operators.worker.run", 0));
    assert_eq!(u64::from(worker.counts().step_runs), 0);

    worker.file()(&mut work.input, &mut work.context).run(&work.plan, work.node)?;
    assert_eq!(outer, Calls("operators.worker.run", 2));
    assert_eq!(outer, Calls("operators.run", 0));
    assert_eq!(outer, Calls("operators.kernel.project", 0));
    assert_eq!(nested, Calls("operators.worker.run", 0));
    assert_eq!(nested, Calls("operators.run", 2));
    assert_eq!(nested, Calls("operators.kernel.project", 1));
    assert_eq!(u64::from(worker.counts().step_runs), 1);
    Ok(())
}
