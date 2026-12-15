//! Verify policy selection through the normal single-source dispatch path.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::BoundCondition;
use crate::kernels::types::Evaluation;
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::native_keyed::schema::BucketedScan;
use crate::steps::types::SourceOrdinal;
use crate::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

use crate::compare::types::FunctionItems;
use crate::operator_catalog::types::OperatorName;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::interface::RunServicePort as _;
use crate::run::types::NodeTable;
use crate::test_tables::{Store, TestTable};
use crate::{builder, test_operations};
use instrumentation::Off;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

#[derive(Clone)]
struct EmptyNative(Arc<AtomicUsize>);

impl NativeKeyedServicePort for EmptyNative {
    fn select_bucket<'t, D, S, P, R>(
        &self,
        _run: &mut Evaluation<'_, D, S, P, R>,
        ordinal: SourceOrdinal,
        _condition: BoundCondition<'_>,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<BucketedScan<S::Reader<'t>>, OperatorFault>
    where
        S: Tables + 't,
        P: PlanInputsServicePort<S>,
        R: FileResourcesServicePort,
    {
        assert_eq!(ordinal, 0.into());
        assert!(slot.get().is_none());
        assert_eq!(self.0.fetch_add(1, Ordering::Relaxed), 0);
        Ok(BucketedScan::Empty)
    }
}

#[test]
fn injected_native_probe_can_short_circuit_a_nonempty_select() {
    let baseline = select_using(crate::run::concepts::native_keyed::factory::new(Off));
    assert!(matches!(baseline, NodeTable::Materialized(_)));
    let calls = Arc::new(AtomicUsize::default());
    let replacement = select_using(EmptyNative(Arc::clone(&calls)));
    assert_eq!(calls.load(Ordering::Relaxed), 1);
    assert!(matches!(replacement, NodeTable::Empty));
}

fn select_using(native: impl NativeKeyedServicePort + Clone + Send + Sync) -> NodeTable<TestTable> {
    let mut work = test_operations::workload(OperatorName::Select, 3, Off).unwrap();
    let policies = super::factory::new(
        crate::run::concepts::evaluate::factory::new(Off),
        crate::run::concepts::inputs::factory::new(
            Off,
            crate::run::concepts::native_tables::factory::new(Off),
        ),
        native,
        crate::kernels::concepts::select_order::factory::new(Off),
    );
    let kernels = crate::kernels::factory::new(
        &builder::operator_catalog(Off),
        crate::compare::factory::new(FunctionItems, builder::globs(&Off), Off),
        ryo_symbols::factory::new(Off),
        Off,
        crate::kernels::concepts::select::factory::new(Off),
        crate::kernels::concepts::select_uniqueness::factory::new(Off),
        policies,
    );
    let mut driver = crate::run::factory::new(
        crate::run_driver::factory::new(
            kernels,
            crate::stops::factory::new(
                FunctionItems,
                builder::prefix(Off, &work.input.tree),
                builder::globs(&Off),
                Off,
            ),
            crate::run::concepts::evaluate::factory::new(Off),
            Off,
        ),
        Store::<false>::default(),
        Off,
    );
    driver
        .run(&work.plan, work.node, &mut work.input, &mut work.context)
        .unwrap();
    let result = driver.table(work.node);
    driver.ended();
    result
}
