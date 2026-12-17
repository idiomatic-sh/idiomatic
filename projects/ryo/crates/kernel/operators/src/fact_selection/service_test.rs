//! Repeat direct and gated demands through a selected, stateful reader.
use super::interface::FactSelectionServicePort;
use crate::fact_reader::{interface::FactReaderServicePort, types::FactSource};
use crate::file_resources::interface::FileResourcesServicePort;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::{interface::FrameOwnerServicePort as _, types::FrameLoan};
use crate::operator_catalog::{errors::OperatorFault, types::OperatorCall};
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::prepare::types::PlanInput;
use crate::run::interface::RunServicePort;
use crate::run::service_test::Calls;
use crate::run::types::FileBuffers;
use crate::run::types::NodeTable;
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::Work;
use crate::{test_streams, test_worker};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::schema::Shape;
use ryo_table::table::types::{CellKind, ShapeColumn};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::cell::OnceCell;
use std::sync::atomic::{AtomicBool, Ordering};

struct RefuseOnce<'worker, F>(&'worker F, AtomicBool);
impl<F: FactSelectionServicePort> FactSelectionServicePort for RefuseOnce<'_, F> {
    type Kit = F::Kit;
    type Writes = F::Writes;
    fn writes(&self) -> &Self::Writes {
        self.0.writes()
    }
    fn observer(&self) -> &F::Kit {
        self.0.observer()
    }
    type Session<'a, S, P, R>
        = Attempt<'a, F::Session<'a, S, P, R>>
    where
        Self: 'a,
        S: Tables + 'a,
        P: PlanInputsServicePort<S> + 'a,
        R: FileResourcesServicePort + 'a;
}
struct Attempt<'a, T>(&'a AtomicBool, T);
impl<
    'a,
    F: FactSelectionServicePort,
    S: Tables,
    P: PlanInputsServicePort<S>,
    R: FileResourcesServicePort,
>
    From<(
        &'a RefuseOnce<'_, F>,
        FrameLoan<&'a mut FileBuffers<S>>,
        &'a mut P,
        &'a mut R,
    )> for Attempt<'a, F::Session<'a, S, P, R>>
{
    fn from(
        (owner, frame, provider, resources): (
            &'a RefuseOnce<'_, F>,
            FrameLoan<&'a mut FileBuffers<S>>,
            &'a mut P,
            &'a mut R,
        ),
    ) -> Self {
        Self(
            &owner.1,
            F::Session::from((owner.0, frame, provider, resources)),
        )
    }
}
impl<S: Tables, T: FactReaderServicePort<S>> FactReaderServicePort<S> for Attempt<'_, T> {
    fn read_fact<'t>(
        self,
        source: FactSource<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<S::Reader<'t>, OperatorFault>
    where
        S: 't,
    {
        if self.0.swap(false, Ordering::Relaxed) {
            return Err(OperatorFault::WrongBinding);
        }
        self.1.read_fact(source, slot)
    }
}
#[test]
fn direct_and_gated_demands_reuse_the_selected_policy() -> Result<(), OperatorFault> {
    let relation = 0.into();
    let base = OperatorCall::Base(relation);
    let project = test_streams::project(&["file"]);
    let direct = [PlanInput::Relation(relation)];
    let gate = [PlanInput::Node(0.into())];
    check(
        &super::factory::new(Recorder::default(), crate::write_policy::factory::new),
        &[(&project, direct.as_slice())],
    )?;
    check(
        &super::factory::new(Recorder::default(), crate::write_policy::factory::new),
        &[(&base, direct.as_slice()), (&project, gate.as_slice())],
    )
}
fn check<'p>(
    selection: &impl FactSelectionServicePort<Kit = Recorder>,
    steps: &[(&'p OperatorCall, &'p [PlanInput<'p>])],
) -> Result<(), OperatorFault> {
    let shape = Shape::from(vec![ShapeColumn {
        name: String::from("file").into(),
        kind: CellKind::File,
    }]);
    let table = TestTable::from_rows(&shape, &[&[17]]);
    let mut work = test_worker::restore_graph(
        test_worker::empty_tree(),
        crate::kernel_fixture::symbols(Off),
        steps,
        &[shape],
        vec![table],
        Off,
    )?;
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let functions = kernels.selected_functions().clone();
    let kit = selection.observer().clone();
    assert_eq!(selection.observer(), &Calls("operators.fill", 0));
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
        RefuseOnce(selection, AtomicBool::new(true)),
        Off,
    );
    exercise(&driver, &mut work, &kit)?;
    assert_eq!(selection.observer(), &Calls("operators.fill", 1));
    Ok(())
}
fn exercise<D, T, W, K>(
    driver: &D,
    work: &mut Work<T, W, K>,
    kit: &Recorder,
) -> Result<(), OperatorFault>
where
    D: RunDriverServicePort<Store>,
    T: TreeReadServicePort,
    W: InternServicePort,
    K: RunServicePort<Store>,
{
    let mut frame = crate::frame_owner::factory::new(
        Store::<false>::default(),
        Off,
        crate::write_policy::factory::new,
    );
    assert_eq!(
        D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context))
            .run(&work.plan, work.node),
        Err(OperatorFault::WrongBinding)
    );
    assert_eq!(kit, &Calls("operators.fill", 0));
    D::Demand::from((driver, frame.lend(), &mut work.input, &mut work.context))
        .run(&work.plan, work.node)?;
    assert_eq!(kit, &Calls("operators.fill", 1));
    let NodeTable::Materialized(output) = NodeTable::from((frame.view().0, work.node)) else {
        panic!("expected the selected file column")
    };
    assert_eq!(output.rows_as_words(), [[17]]);
    Ok(())
}
