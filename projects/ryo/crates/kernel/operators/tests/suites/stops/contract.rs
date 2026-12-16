//! A file mismatch can only prove emptiness while the file is open.
use crate::tables::{Store, TestTable};
use instrumentation::Off;
use ryo_operators::compare::types::FunctionItems;
use ryo_operators::file_resources::interface::FileResourcesServicePort;
use ryo_operators::plan_inputs::interface::PlanInputsServicePort;
use ryo_operators::prepare::types::PreparedNode;
use ryo_operators::run::types::FileBuffers;
use ryo_operators::stops::concepts::decision::factory as decision;
use ryo_operators::stops::interface::{StopDecisionServicePort, StopsServicePort};
use ryo_operators::stops::types::StopAnswer;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort;

struct Delegating<W>(W);
impl<S: WorkerTablesServicePort, W: StopsServicePort<S>> StopsServicePort<S> for Delegating<W> {
    type Selection = W::Selection;
    type Prefix = W::Prefix;
    fn prefix(&self) -> &Self::Prefix {
        self.0.prefix()
    }
    fn bind<'a, P, R>(
        policy: &'a Self,
        buffers: &'a mut FileBuffers<S>,
        inputs: &'a P,
        resources: &'a mut R,
    ) -> impl StopDecisionServicePort + 'a
    where
        S: 'a,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        decision::new(&policy.0, buffers, inputs, resources)
    }
}

#[test]
fn an_external_policy_can_delegate_to_the_selected_decision() {
    let mut work = crate::producer::projection(Off, 8, true);
    let policy = Delegating(ryo_operators::stops::factory::new(
        crate::builder::evaluation(FunctionItems, &Off),
        crate::builder::prefix(Off, &work.input.tree),
        Off,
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
