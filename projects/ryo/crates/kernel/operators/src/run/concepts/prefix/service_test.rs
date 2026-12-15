//! Unit proofs for `run::concepts::prefix::service` lifecycle and shrinking.
#![cfg(test)]

use super::service::{
    begin_active_selection, clear_request, compiled_matcher_count, compiled_node_count,
    end_file_and_shrink, has_matchers,
};
use crate::prepare::types::PreparedProgram;
use crate::run::concepts::prefix::constants::SOFT_CAP_PREFIX_HITS;
use crate::test_tables::Store;
use ryo_table::table::types::Position;
use ryo_tree::tree_read::types::Presence;

#[test]
fn empty_program_reports_absent_and_end_file_shrinks_oversized_hits() {
    let program = PreparedProgram::default();
    assert_eq!(has_matchers(&program), Presence::Absent);
    assert_eq!(usize::from(compiled_matcher_count(&program)), 0_usize);
    assert_eq!(usize::from(compiled_node_count(&program)), 0_usize);

    let mut buffers = crate::FileBuffers::from(Store::<false>::default());
    begin_active_selection(&mut buffers);
    let scratch = buffers.scratch.prefix_mut();
    scratch
        .hit_positions
        .resize(SOFT_CAP_PREFIX_HITS * 2, Position::from(0));
    end_file_and_shrink(scratch);
    assert_eq!(scratch.hit_positions.len(), 0_usize);
    assert!(scratch.hit_positions.capacity() <= SOFT_CAP_PREFIX_HITS);
    clear_request(scratch);
    assert_eq!(scratch.root_matchers.len(), 0_usize);
}

#[test]
fn try_materialize_ignores_unbound_nodes_and_reports_fallback_empty_and_faults() {
    use super::interface::PrefixServicePort as _;
    use super::types::{MatcherEvalStatus, MatcherFileState, PrefixHitOffset};
    use crate::prepare::concepts::prefix::types::{
        MatcherPlan, PrefixCondition, PrefixDedup, PrefixMatcher, PrefixMatcherId,
        PrefixMaterializeMode, PrefixNodeBinding, PrefixOutCol, PrefixPhysicalCol, PrefixReg,
    };
    use crate::{NodeTable, OperatorFault, TextCarriage};
    use ryo_tree::tree_events::interface::TreeEventsServicePort as _;
    let kit = instrumentation::recording::Recorder::default();
    let owner =
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone());
    let mut work = crate::test_worker::restore_graph(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(instrumentation::Off),
        &[(
            &crate::OperatorCall::Base(0.into()),
            &[crate::PlanInput::Relation(0.into())],
        )],
        &[crate::test_dispatch::numeric_shape(1)],
        Vec::new(),
        instrumentation::Off,
    )
    .unwrap();
    work.input.extent = crate::NativeExtent::Own;
    work.input.text_policy = vec![TextCarriage::Omitted, TextCarriage::Carries];
    work.context.bytes.clear();
    {
        let writer = work.input.tree.writer(2.into());
        writer.enter_node(0.into(), 0.into(), 0.into());
        writer.token(1.into(), 0.into(), 0.into(), 1.into());
        writer.leave_node(1.into());
        let _root = writer.finished();
    }
    let scratch = work.worker.scratch.prefix_mut();
    scratch.hit_positions.push(1.into());
    scratch.states.push(MatcherFileState {
        epoch: scratch.file_epoch,
        status: MatcherEvalStatus::EmptyOwn,
        hit_end: PrefixHitOffset(1),
        ..Default::default()
    });
    let attempt = |state: &mut crate::test_worker::Work<instrumentation::Off, _, _>| {
        owner.try_materialize(
            &state.plan,
            state.node,
            &mut state.worker,
            &state.input,
            &mut state.context,
        )
    };
    assert!(matches!(attempt(&mut work), Ok(None)));
    let prefix = &mut work.plan.as_mut().prefix;
    prefix.node_to_binding = Box::from([Some(PrefixNodeBinding {
        matcher: PrefixMatcherId(0),
        output: Box::from([PrefixOutCol::Tree(PrefixReg(0), PrefixPhysicalCol::Id)]),
        dedup: PrefixDedup::None,
        mode: PrefixMaterializeMode::Direct,
    })]);
    assert!(matches!(attempt(&mut work), Ok(None)));
    work.plan.as_mut().prefix.matchers = Box::from([PrefixMatcher {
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
    // This binding and epoch are live. Suspension alone must prevent dispatch
    // and leave the same matcher usable once the enclosing scan resumes.
    work.worker.scratch.prefix_mut().suspended_depth = super::types::PrefixSuspendDepth(1);
    assert!(matches!(attempt(&mut work), Ok(None)));
    work.worker.scratch.prefix_mut().suspended_depth = super::types::PrefixSuspendDepth(0);
    assert!(matches!(attempt(&mut work), Ok(Some(NodeTable::Empty))));
    work.worker.scratch.prefix_mut().states[0].status = MatcherEvalStatus::HitsOwn;
    assert!(matches!(
        attempt(&mut work),
        Err(OperatorFault::InvalidSpan)
    ));
    let snapshot = kit
        .snapshot()
        .expect("prefix attempts close on every outcome");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::run::concepts::prefix::service::try_materialize"];
    assert_eq!(point.calls, 3);
    for name in ["Empty", "Fallback", "Failed"] {
        assert_eq!(point.outcomes[name], 1);
    }
}

use ryo_tree::tree_read::interface::TreeReadServicePort as _;
