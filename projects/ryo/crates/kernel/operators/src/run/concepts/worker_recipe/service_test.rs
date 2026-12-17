//! Shared recipe checks use the worker and store selected by the caller.
use super::interface::WorkerRecipeServicePort;
use crate::file_run::interface::FileSessionServicePort as _;
use crate::frame_owner::interface::FrameOwnerServicePort as _;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::kernel_prepare::types::PreparedStep;
use crate::operator_catalog::errors::OperatorFault;
use crate::operator_catalog::types::OperatorName;
use crate::prepare::types::BoundNode;
use crate::prepare::types_test as prepared;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort;
use crate::run::concepts::recipe_session::schema::{RecipeHandle, RecipeLookup};
use crate::run::interface::RunServicePort;
use crate::run::service_test::Calls;
use crate::run::service_test::ScanRecorder;
use crate::run::types::{FileBuffers, NodeTable, Publication, TableHandle};
use crate::run_driver::interface::RunDriverServicePort;
use crate::scalar_bindings::interface::ScalarBindingsServicePort as _;
use crate::steps::schema::NodeAddress;
use crate::steps::types::PlanNodeId;
use crate::test_tables::{Store, TestTable};
use crate::test_worker::Work;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use crate::{test_dispatch, test_operations, test_worker};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_table::table::types::{Count, RowCount};
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use ryo_tree::tree_read::interface::TreeReadServicePort;
use std::sync::{Arc, Mutex};

#[test]
fn worker_caches_prepared_steps_and_releases_only_new_temporaries() {
    check(&super::factory::new(
        ScanRecorder {
            scope: "recipe",
            events: Recorder::default(),
        },
        crate::run::concepts::writers::factory::new(Off),
    ));
}

fn check<W>(worker: &W)
where
    W: WorkerRecipeServicePort<Kit = ScanRecorder>,
{
    assert_eq!(worker.observer().scope, "recipe");
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let mut work = test_operations::workload(OperatorName::Project, 3, Off).unwrap();
    let id = work.node;
    prepared::edit_graph(&mut work.plan).nodes[NodeAddress::from(id).0].binding = None;
    let node = &work.plan.as_ref()[id];
    let shapes = node.source_shapes.iter().collect::<Vec<_>>();
    let kernels = test_worker::kernels(crate::kernel_fixture::symbols(Off), Off);
    let step = kernels
        .prepare(&work.plan, id, &shapes, &[], &mut work.context.dictionary)
        .unwrap();
    assert!(matches!(
        W::Session::from((worker, FrameLoan(&mut buffers))).cached_recipe(id, node),
        RecipeLookup::Miss
    ));
    let saved = W::Session::from((worker, FrameLoan(&mut buffers)))
        .store_recipe(id, node, step)
        .unwrap();
    assert_eq!(OperatorName::from(saved.as_ref()), OperatorName::Project);
    assert!(buffers.scratch.prepared.contains_key(&id));
    let RecipeLookup::Hit(cached) =
        W::Session::from((worker, FrameLoan(&mut buffers))).cached_recipe(id, node)
    else {
        panic!("cached step missing")
    };
    assert!(std::ptr::eq(saved.as_ref(), cached.as_ref()));
    let shape = test_dispatch::numeric_shape(1);
    let rows = TestTable::from_rows(&shape, &[&[5], &[9]]);
    let empty = Publication(NodeTable::Empty);
    let materialized = Publication(NodeTable::Materialized(TableHandle::Lent(rows.clone())));
    assert_eq!(
        W::Session::from((worker, FrameLoan(&mut buffers))).output_rows(&empty),
        RowCount::from(0_usize)
    );
    assert_eq!(
        W::Session::from((worker, FrameLoan(&mut buffers))).output_rows(&materialized),
        RowCount::from(2_usize)
    );
    // Reusing the frame must not make the previous materialized count stick.
    assert_eq!(
        W::Session::from((worker, FrameLoan(&mut buffers))).output_rows(&empty),
        RowCount::from(0_usize)
    );
    // An owned zero-column result can still represent several matches.
    let unit_rows = TestTable::from_rows(&test_dispatch::numeric_shape(0), &[&[], &[], &[]]);
    let owned = Publication(NodeTable::Materialized(TableHandle::Owned(unit_rows)));
    let absent = Publication(NodeTable::Absent);
    assert_eq!(
        W::Session::from((worker, FrameLoan(&mut buffers))).output_rows(&owned),
        RowCount::from(3_usize)
    );
    assert_eq!(
        W::Session::from((worker, FrameLoan(&mut buffers))).output_rows(&absent),
        RowCount::from(0_usize)
    );
    drop(materialized);
    buffers.scratch.temporaries.push(rows);
    buffers
        .scratch
        .temporaries
        .push(TestTable::from_rows(&shape, &[&[7]]));
    W::Session::from((worker, FrameLoan(&mut buffers))).release_temporaries(1.into());
    assert_eq!(buffers.scratch.temporaries.len(), 1);
    assert_eq!(buffers.scratch.temporaries[0].rows_as_words(), [[5], [9]]);
    assert_eq!(buffers.store.pooled_tables(), 1);
    W::Session::from((worker, FrameLoan(&mut buffers))).release_temporaries(0.into());
    assert_eq!(buffers.scratch.temporaries.len(), 0);
    assert_eq!(buffers.store.pooled_tables(), 2);
    let events = &worker.observer().events;
    assert_eq!(
        events,
        &Calls(
            "ryo_operators::run::concepts::worker_recipe::service::cached_recipe",
            2
        )
    );
    assert_eq!(
        events,
        &Calls(
            "ryo_operators::run::concepts::worker_recipe::service::store_recipe",
            1
        )
    );
    assert_eq!(
        events,
        &Calls(
            "ryo_operators::run::concepts::worker_recipe::service::output_rows",
            5
        )
    );
    assert_eq!(
        events,
        &Calls(
            "ryo_operators::run::concepts::worker_recipe::service::release_temporaries",
            2
        )
    );
}

#[derive(Debug, PartialEq, Eq)]
enum RecipeEvent {
    Lookup(PlanNodeId),
    Refused(PlanNodeId, OperatorName),
    Cleanup(Count),
}

/// Refuse new recipes while retaining the normal frame cleanup policy.
#[derive(Clone)]
struct Refusing<W> {
    worker: W,
    events: Arc<Mutex<Vec<RecipeEvent>>>,
}

impl<W: WorkerRecipeServicePort> WorkerRecipeServicePort for Refusing<W> {
    type Kit = W::Kit;
    fn observer(&self) -> &Self::Kit {
        self.worker.observer()
    }
    type Session<'a, S>
        = RefusingSession<'a, W::Session<'a, S>>
    where
        Self: 'a,
        S: Tables + 'a;
}

struct RefusingSession<'a, R> {
    inner: R,
    events: &'a Mutex<Vec<RecipeEvent>>,
}

impl<'a, W, S> From<(&'a Refusing<W>, FrameLoan<&'a mut FileBuffers<S>>)>
    for RefusingSession<'a, W::Session<'a, S>>
where
    W: WorkerRecipeServicePort,
    S: Tables,
{
    fn from((policy, frame): (&'a Refusing<W>, FrameLoan<&'a mut FileBuffers<S>>)) -> Self {
        Self {
            inner: W::Session::from((&policy.worker, frame)),
            events: &policy.events,
        }
    }
}

impl<S: Tables, R: RecipeSessionServicePort<S>> RecipeSessionServicePort<S>
    for RefusingSession<'_, R>
{
    fn cached_recipe(&mut self, id: PlanNodeId, _node: &BoundNode) -> RecipeLookup {
        self.events.lock().unwrap().push(RecipeEvent::Lookup(id));
        RecipeLookup::Miss
    }

    fn store_recipe(
        &mut self,
        id: PlanNodeId,
        _node: &BoundNode,
        step: PreparedStep,
    ) -> Result<RecipeHandle, OperatorFault> {
        self.events
            .lock()
            .unwrap()
            .push(RecipeEvent::Refused(id, step.0.name));
        Err(OperatorFault::Interrupted)
    }

    fn output_rows(&self, output: &Publication<S::Table>) -> RowCount {
        self.inner.output_rows(output)
    }

    fn release_temporaries(&mut self, mark: Count) {
        self.events.lock().unwrap().push(RecipeEvent::Cleanup(mark));
        self.inner.release_temporaries(mark);
    }
}

fn demand<D>(
    driver: &D,
    work: &mut Work<impl TreeReadServicePort, impl InternServicePort, impl RunServicePort<Store>>,
) -> Result<(), OperatorFault>
where
    D: RunDriverServicePort<Store>,
{
    D::Demand::from((
        driver,
        work.worker.frame_owner().lend(),
        &mut work.input,
        &mut work.context,
    ))
    .run(&work.plan, work.node)
}

#[test]
fn selected_recipe_policy_can_refuse_a_projection_without_poisoning_the_frame()
-> Result<(), OperatorFault> {
    let mut work = test_operations::workload(OperatorName::Project, 3, Off)?;
    let prepared = work.worker.frame().scratch.prepared_shapes.len();
    let events = Arc::new(Mutex::new(Vec::new()));
    let recipes = Refusing {
        worker: super::factory::new(Off, crate::run::concepts::writers::factory::new(Off)),
        events: Arc::clone(&events),
    };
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
        crate::run::concepts::node_publication::factory::new(Off, recipes),
        crate::fact_selection::factory::new(Off, crate::write_policy::factory::new),
        Off,
    );
    assert_eq!(demand(&driver, &mut work), Err(OperatorFault::Interrupted));
    assert_eq!(
        events.lock().unwrap().as_slice(),
        [
            RecipeEvent::Lookup(work.node),
            RecipeEvent::Refused(work.node, OperatorName::Project),
            RecipeEvent::Cleanup(0.into()),
        ]
    );
    assert!(matches!(work.worker.table(work.node), NodeTable::Absent));
    let state = &work.worker.frame().scratch;
    assert_eq!(state.prepared_shapes.len(), prepared);
    assert!(
        state
            .steps
            .get(NodeAddress::from(work.node).0)
            .and_then(Option::as_ref)
            .is_none()
    );
    // Retry the identical node and store through the fixture's original recipe policy.
    let NodeTable::Materialized(rows) = test_worker::execute(&mut work)? else {
        panic!("the projection must still be available");
    };
    assert_eq!(rows.rows_as_words(), [[0, 0], [0, 1], [1, 2]]);
    assert_eq!(events.lock().unwrap().len(), 3);
    Ok(())
}
