//! A file mismatch can only prove emptiness while the file is open.
use crate::tables::{Store, TestTable};
use instrumentation::Off;
use ryo_operators::compare::types::Scalar;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::frame_owner::interface::FrameOwnerServicePort as _;
use ryo_operators::frame_owner::types::FrameLoan;
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prefix::interface::PrefixServicePort;
use ryo_operators::prepare::types::{BoundNode, PreparedProgram};
use ryo_operators::prepare::types::{PlanInput, PreparedNode};
use ryo_operators::run::types::FileBuffers;
use ryo_operators::scalar_selection;
use ryo_operators::scalar_selection::interface::ScalarSelectionServicePort;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::stop_file::interface::StopFileServicePort;
use ryo_operators::stops::concepts::decision::interface::DecisionServicePort;
use ryo_operators::stops::concepts::sets::interface::SetsServicePort;
use ryo_operators::stops::concepts::sets_binding::interface::SetsBindingServicePort;
use ryo_operators::stops::interface::StopsServicePort;
use ryo_operators::stops::types::{FactPredicate, StopAnswer};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

struct Delegating<W>(W);
impl<S: WorkerTablesServicePort, W: StopsServicePort<S>> StopsServicePort<S> for Delegating<W> {
    type Selection = W::Selection;
    type Prefix = W::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.0.prefix()
    }
    type Decision = W::Decision;
    type File<'a, P, R>
        = W::File<'a, P, R>
    where
        Self: 'a,
        S: 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
    fn decision(&self) -> &Self::Decision {
        self.0.decision()
    }
}

#[test]
fn an_external_policy_can_delegate_to_the_selected_decision() {
    let mut work = crate::producer::new(Off, 8, true);
    let policy = Delegating(ryo_operators::stops::factory::new(
        ryo_operators::stops::concepts::decision::factory::new(
            crate::run_factory::evaluation(scalar_selection::factory::new(Off), &Off),
            ryo_operators::stops::concepts::sets::factory::new(Off),
            Off,
        ),
        crate::run_factory::prefix(Off, &work.input.tree),
        &Off,
    ));
    let mut frame = ryo_operators::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        ryo_operators::write_policy::factory::new,
    );
    let shape = PreparedNode::from((&work.plan, work.node)).shape;
    frame.seed(work.node, TestTable::from_rows(shape, &[]));
    let mut check = crate::file_loans::new(&policy, frame.lend(), &work.input, &mut work.context);
    assert_eq!(check.stopped(&work.plan, work.node), StopAnswer::Empty);
}

#[test]
fn a_closed_stream_bypasses_the_cached_file_mismatch() {
    let mut mismatch = crate::stops::new("other.py");
    let mut matching = crate::stops::new("django/input.py");
    assert_eq!(matching(false), StopAnswer::Proceed);
    assert_eq!(mismatch(false), StopAnswer::Empty);
    assert_eq!(mismatch(false), StopAnswer::Empty);
    assert_eq!(mismatch(true), StopAnswer::Proceed);
}

/// A caller with independent knowledge that the source is absent.
#[derive(Clone)]
struct Absent;
impl SetsBindingServicePort for Absent {
    type Policy = Self;
    fn probe_policy(&self) -> &Self {
        self
    }
    type Probe<'a, S, P, F>
        = Self
    where
        S: WorkerTablesServicePort + 'a,
        F: ScalarSelectionServicePort + 'a,
        P: PlanInputsServicePort<S> + 'a;
}
impl<S: WorkerTablesServicePort, P, F> From<(&Self, &F, &FileBuffers<S>, &P)> for Absent {
    fn from((policy, _, _, _): (&Self, &F, &FileBuffers<S>, &P)) -> Self {
        policy.clone()
    }
}
impl SetsServicePort for Absent {
    fn excludes_kinds(&self, _: &PreparedProgram, _: &BoundNode, _: &Scalar) -> StopAnswer {
        panic!("a base relation has no kind predicate")
    }
    fn excludes_facts(
        &self,
        _: &PreparedProgram,
        _: &BoundNode,
        predicate: FactPredicate<'_>,
    ) -> StopAnswer {
        assert!(matches!(predicate, FactPredicate::Base));
        StopAnswer::Empty
    }
}

#[test]
fn caller_selected_probes_reach_the_file_decision() {
    assert_eq!(
        unfilled_base(ryo_operators::stops::concepts::sets::factory::new(Off)),
        StopAnswer::Proceed
    );
    assert_eq!(unfilled_base(Absent), StopAnswer::Empty);
}

/// Open a base relation without requesting a provider fill.
fn unfilled_base(sets: impl SetsBindingServicePort + Clone) -> StopAnswer {
    let shape = crate::operator_catalog::node_shape("id");
    let mut work = crate::run_factory::restore(
        crate::run_factory::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        &OperatorCall::Base(0.into()),
        [PlanInput::Relation(0.into())],
        &[shape],
        Vec::new(),
        Off,
    )
    .expect("base relation");
    let policy = ryo_operators::stops::factory::new(
        ryo_operators::stops::concepts::decision::factory::new(
            crate::run_factory::evaluation(scalar_selection::factory::new(Off), &Off),
            sets,
            Off,
        ),
        crate::run_factory::prefix(Off, &work.input.tree),
        &Off,
    );
    let mut buffers = ryo_operators::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        ryo_operators::write_policy::factory::new,
    );
    work.input.fail_next_fill = true;
    let answer = crate::file_loans::new(&policy, buffers.lend(), &work.input, &mut work.context)
        .stopped(&work.plan, work.node);
    assert!(work.input.fail_next_fill);
    answer
}

/// The caller knows one producer is empty independently of the file's cached results.
#[derive(Clone)]
struct KnownEmpty<F>(PlanNodeId, F);
impl<F: ScalarSelectionServicePort + Send + Sync> DecisionServicePort for KnownEmpty<F> {
    type Selection = F;
    type Policy = Self;
    fn decision_policy(&self) -> &Self {
        self
    }
    type File<'a, Prefix, S, P, R>
        = SelectedNode<'a, F>
    where
        Self: 'a,
        Prefix: PrefixServicePort + 'a,
        S: WorkerTablesServicePort + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
struct SelectedNode<'a, F> {
    node: PlanNodeId,
    _selection: &'a F,
}
impl<'a, F, Prefix, S: WorkerTablesServicePort, P, R>
    From<(
        &'a KnownEmpty<F>,
        &'a Prefix,
        FrameLoan<&'a mut FileBuffers<S>>,
        &'a P,
        &'a mut R,
    )> for SelectedNode<'a, F>
{
    fn from(
        (policy, _, _, _, _): (
            &'a KnownEmpty<F>,
            &'a Prefix,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a P,
            &'a mut R,
        ),
    ) -> Self {
        Self {
            node: policy.0,
            _selection: &policy.1,
        }
    }
}
impl<F: ScalarSelectionServicePort> StopFileServicePort for SelectedNode<'_, F> {
    type Selection = F;
    fn stopped(&mut self, _: &PreparedProgram, node: PlanNodeId) -> StopAnswer {
        if node == self.node {
            StopAnswer::Empty
        } else {
            StopAnswer::Proceed
        }
    }
}

#[test]
fn external_decision_applies_only_to_the_caller_selected_node() {
    let mut work = crate::producer::new(Off, 8, true);
    let base = PlanNodeId::from(0);
    assert_ne!(work.node, base);
    let policy = ryo_operators::stops::factory::new(
        KnownEmpty(work.node, scalar_selection::factory::new(Off)),
        crate::run_factory::prefix(Off, &work.input.tree),
        &Off,
    );
    let mut buffers = ryo_operators::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        ryo_operators::write_policy::factory::new,
    );
    work.input.fail_next_fill = true;
    let mut file = crate::file_loans::new(&policy, buffers.lend(), &work.input, &mut work.context);
    assert_eq!(file.stopped(&work.plan, base), StopAnswer::Proceed);
    assert_eq!(file.stopped(&work.plan, work.node), StopAnswer::Empty);
    assert!(work.input.fail_next_fill);
}
