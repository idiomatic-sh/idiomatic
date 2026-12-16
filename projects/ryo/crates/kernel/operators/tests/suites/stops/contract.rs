//! A file mismatch can only prove emptiness while the file is open.
use crate::tables::{Store, TestTable};
use instrumentation::Off;
use ryo_operators::compare::types::{FunctionItems, Scalar};
use ryo_operators::operator_catalog::types::OperatorCall;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prepare::types::{BoundNode, PreparedProgram};
use ryo_operators::prepare::types::{PlanInput, PreparedNode};
use ryo_operators::run::types::FileBuffers;
use ryo_operators::stop_file::factory as decision;
use ryo_operators::stops::concepts::decision::interface::DecisionServicePort as _;
use ryo_operators::stops::concepts::sets::interface::SetsBindingServicePort;
use ryo_operators::stops::concepts::sets::interface::SetsServicePort;
use ryo_operators::stops::interface::StopsServicePort;
use ryo_operators::stops::types::{FactPredicate, StopAnswer};
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

struct Delegating<W>(W);
impl<S: WorkerTablesServicePort, W: StopsServicePort<S>> StopsServicePort<S> for Delegating<W> {
    type Selection = W::Selection;
    type Prefix = W::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.0.prefix()
    }
    type Decision = W::Decision;
    fn decision(&self) -> &Self::Decision {
        self.0.decision()
    }
}

#[test]
fn an_external_policy_can_delegate_to_the_selected_decision() {
    let mut work = crate::producer::projection(Off, 8, true);
    let policy = Delegating(ryo_operators::stops::factory::new(
        ryo_operators::stops::concepts::decision::factory::new(
            crate::builder::evaluation(FunctionItems, &Off),
            ryo_operators::stops::concepts::sets::factory::new(Off),
            Off,
        ),
        crate::builder::prefix(Off, &work.input.tree),
    ));
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let shape = PreparedNode::from((&work.plan, work.node)).shape;
    buffers.seed(work.node, TestTable::from_rows(shape, &[]));
    let mut check = decision::new(&policy, &mut buffers, &work.input, &mut work.context);
    assert_eq!(check.stopped(&work.plan, work.node), StopAnswer::Empty);
}

#[test]
fn a_closed_stream_bypasses_the_cached_file_mismatch() {
    let mut mismatch = crate::stops::file_equals("other.py");
    let mut matching = crate::stops::file_equals("django/input.py");
    assert_eq!(matching(false), StopAnswer::Proceed);
    assert_eq!(mismatch(false), StopAnswer::Empty);
    assert_eq!(mismatch(false), StopAnswer::Empty);
    assert_eq!(mismatch(true), StopAnswer::Proceed);
}

/// A caller with independent knowledge that the source is absent.
#[derive(Clone)]
struct Absent;
impl SetsBindingServicePort for Absent {
    type Probe<'a, S, P>
        = Self
    where
        S: WorkerTablesServicePort + 'a,
        P: PlanInputsServicePort<S> + 'a;
}
impl<S: WorkerTablesServicePort, P> From<(&Self, &FileBuffers<S>, &P)> for Absent {
    fn from((policy, _, _): (&Self, &FileBuffers<S>, &P)) -> Self {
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
    let shape = Shape::from(vec![ShapeColumn {
        name: "id".to_owned().into(),
        kind: CellKind::Node,
    }]);
    let mut work = crate::builder::restore(
        crate::builder::empty_tree(),
        ryo_symbols::factory::new(Off),
        &OperatorCall::Base(0.into()),
        [PlanInput::Relation(0.into())],
        &[shape],
        Vec::new(),
        Off,
    )
    .expect("base relation");
    let policy = ryo_operators::stops::factory::new(
        ryo_operators::stops::concepts::decision::factory::new(
            crate::builder::evaluation(FunctionItems, &Off),
            sets,
            Off,
        ),
        crate::builder::prefix(Off, &work.input.tree),
    );
    let mut buffers = FileBuffers::from(Store::<false>::default());
    work.input.fail_next_fill = true;
    let answer = decision::new(&policy, &mut buffers, &work.input, &mut work.context)
        .stopped(&work.plan, work.node);
    assert!(work.input.fail_next_fill);
    answer
}
