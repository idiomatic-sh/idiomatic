//! Exercise a recursive driver independently from the worker's normal stop policy.
use super::interface::RunDriverServicePort;
use crate::compare::service_test::Calls;
use crate::file_run::interface::FileRunServicePort as _;
use crate::operator_catalog::types::OperatorCall;
use crate::prefix::interface::PrefixServicePort as _;
use crate::prefix::types::{
    MatcherEvalStatus, MatcherFileState, PrefixHitOffset, PrefixResolution,
};
use crate::prepare::concepts::prefix::types::{
    MatcherPlan, PrefixCondition, PrefixDedup, PrefixMatcher, PrefixMatcherId,
    PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
};
use crate::prepare::types::PlanInput;
use crate::run::interface::RunServicePort;
use crate::run::types::{NativeExtent, TextCarriage};
use crate::test_tables::Store;
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{compare::types::FunctionItems, run::types::FileBuffers};
use crate::{
    operator_catalog::errors::OperatorFault, operator_catalog::types::OperatorName,
    run::types::NodeTable, stops::types::StopAnswer, test_operations, test_worker,
};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::Presence;
use std::sync::Arc;

mod demand;

/// Refusing an inappropriate as-of request must leave a projection available to the driver.
#[test]
fn driver_preserves_frame_for_a_valid_request_after_rejecting_an_exclusion()
-> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let kit = Recorder::default();
    check(
        &super::factory::new(
            test_worker::kernels(ryo_symbols::factory::new(Off), Off),
            crate::stops::factory::new(
                crate::stops::concepts::decision::factory::new(
                    crate::builder::evaluation(FunctionItems, &Off),
                    crate::stops::concepts::sets::factory::new(Off),
                    Off,
                ),
                work.worker.prefix().clone(),
                &Off,
            ),
            crate::run::concepts::evaluate::factory::new(Off),
            kit.clone(),
        ),
        &mut work,
        &kit,
    )
}

fn check<Tree, Words, W>(
    driver: &impl RunDriverServicePort<Store>,
    work: &mut Work<Tree, Words, W>,
    kit: &Recorder,
) -> Result<(), OperatorFault>
where
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    W: RunServicePort<Store>,
{
    assert_eq!(kit, &Calls("operators.run", 0));
    assert_eq!(driver.prefix().has_matchers(&work.plan), Presence::Absent);
    exercise_frame(driver, work, kit)?;
    assert_eq!(kit, &Calls("operators.run", 4));
    check_exclusion(driver)?;
    check_matcher(driver)?;
    Ok(())
}

fn exercise_frame<D, Tree, Words, W>(
    driver: &D,
    work: &mut Work<Tree, Words, W>,
    kit: &Recorder,
) -> Result<(), OperatorFault>
where
    D: RunDriverServicePort<Store>,
    Tree: TreeReadServicePort,
    Words: InternServicePort,
    W: RunServicePort<Store>,
{
    let frame = &mut FileBuffers::from(Store::<false>::default());
    crate::file_run::service_test::check(
        &mut D::Demand::from((driver, &mut *frame, &mut work.input, &mut work.context)),
        &work.plan,
        work.node,
    );
    // The rejection, evaluation and cache hit all close a demand.
    assert_eq!(kit, &Calls("operators.run", 3));
    assert_eq!(kit, &Calls("operators.kernel.project", 1));
    let NodeTable::Materialized(original) = frame.table(work.node) else {
        panic!("projected rows were not published")
    };
    assert_eq!(original.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    let counts = frame.counts();
    let temporary_count = frame.scratch.temporaries.len();
    assert_eq!(
        D::Demand::from((driver, &mut *frame, &mut work.input, &mut work.context))
            .stopped(&work.plan, work.node),
        StopAnswer::Proceed
    );
    assert_eq!(
        D::Demand::from((driver, &mut *frame, &mut work.input, &mut work.context)).as_of_excluding(
            &work.plan,
            u32::MAX.into(),
            &[]
        ),
        Err(OperatorFault::NotRun)
    );
    assert_eq!(
        D::Demand::from((driver, &mut *frame, &mut work.input, &mut work.context)).as_of_excluding(
            &work.plan,
            work.node,
            &[]
        ),
        Err(OperatorFault::WrongOperation)
    );
    assert_eq!(kit, &Calls("operators.run", 3));
    assert_eq!(kit, &Calls("operators.kernel.project", 1));
    let NodeTable::Materialized(retained) = frame.table(work.node) else {
        panic!("rejection cleared the existing projection")
    };
    assert!(Arc::ptr_eq(original.as_ref(), retained.as_ref()));
    assert_eq!(counts.step_runs, frame.counts().step_runs);
    assert_eq!(counts.nodes_made, frame.counts().nodes_made);
    assert_eq!(temporary_count, frame.scratch.temporaries.len());
    frame.ended();
    frame.request_ended();
    assert!(matches!(frame.table(work.node), NodeTable::Absent));
    D::Demand::from((driver, &mut *frame, &mut work.input, &mut work.context))
        .run(&work.plan, work.node)?;
    assert_eq!(kit, &Calls("operators.kernel.project", 2));
    let NodeTable::Materialized(output) = frame.table(work.node) else {
        panic!("projected rows were not published")
    };
    assert_eq!(output.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    frame.ended();
    frame.request_ended();
    Ok(())
}

fn check_exclusion<D>(driver: &D) -> Result<(), OperatorFault>
where
    D: RunDriverServicePort<Store>,
{
    let mut work = test_operations::workload(OperatorName::AsOf, 3, Off)?;
    let mut frame = FileBuffers::from(Store::<false>::default());
    assert_eq!(
        D::Demand::from((driver, &mut frame, &mut work.input, &mut work.context)).as_of_excluding(
            &work.plan,
            work.node,
            &[1.into()]
        ),
        Ok(())
    );
    let NodeTable::Materialized(rows) = frame.table(work.node) else {
        panic!("missing retained keys");
    };
    assert_eq!(rows.rows_as_words(), [[0, 0], [2, 2]]);
    Ok(())
}

fn check_matcher<D>(driver: &D) -> Result<(), OperatorFault>
where
    D: RunDriverServicePort<Store>,
{
    let mut work = test_worker::restore_graph(
        test_worker::empty_tree(),
        ryo_symbols::factory::new(Off),
        &[(
            &OperatorCall::Base(0.into()),
            &[PlanInput::Relation(0.into())],
        )],
        &[crate::test_dispatch::numeric_shape(1)],
        Vec::new(),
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

    let mut frame = FileBuffers::from(Store::<false>::default());
    let scratch = frame.scratch.prefix.get_or_insert_default();
    scratch.hit_positions.push(1.into());
    scratch.states.push(MatcherFileState {
        epoch: scratch.file_epoch,
        status: MatcherEvalStatus::EmptyOwn,
        hit_end: PrefixHitOffset(1),
        ..Default::default()
    });
    let prefix = &mut work.plan.0.prefix;
    prefix.node_to_matcher = Box::from([Some(PrefixMatcherId(0))]);
    prefix.node_to_binding = Box::from([Some(PrefixNodeBinding {
        matcher: PrefixMatcherId(0),
        output: Box::from([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    })]);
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

    assert_eq!(driver.prefix().has_matchers(&work.plan), Presence::Present);
    {
        let mut service = D::Demand::from((driver, &mut frame, &mut work.input, &mut work.context));
        assert_eq!(
            service.is_known_empty(&work.plan, work.node),
            Presence::Present
        );
        assert!(matches!(
            service.try_materialize(&work.plan, work.node),
            Ok(PrefixResolution::Ready(NodeTable::Empty))
        ));
        assert_eq!(service.run(&work.plan, work.node), Ok(()));
        assert_eq!(service.stopped(&work.plan, work.node), StopAnswer::Empty);
    }
    // A live hit requires source bytes for the token's nonempty span.
    frame.scratch.prefix.as_mut().unwrap().states[0].status = MatcherEvalStatus::HitsOwn;
    let mut service = D::Demand::from((driver, &mut frame, &mut work.input, &mut work.context));
    assert_eq!(
        service.is_known_empty(&work.plan, work.node),
        Presence::Absent
    );
    assert!(matches!(
        service.try_materialize(&work.plan, work.node),
        Err(OperatorFault::InvalidSpan)
    ));
    Ok(())
}
