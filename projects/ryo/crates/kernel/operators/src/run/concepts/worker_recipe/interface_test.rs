//! Graph recipes stay shared while the selected store owns its prepared shapes and temporaries.
use super::interface::WorkerRecipeServicePort as _;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::operator_catalog::types::OperatorName;
use crate::run::types::{FileBuffers, NodeTable, TableHandle};
use crate::steps::types::NodeAddress;
use crate::test_tables::{Store, TestTable};
use crate::{test_dispatch, test_kernels, test_operations};
use instrumentation::Off;
use std::sync::Arc;

#[test]
fn a_shared_recipe_survives_worker_local_storage_and_prepares_one_shape() {
    let mut work = test_operations::workload(OperatorName::Rows, 2, Off).unwrap();
    let worker = test_kernels::worker(ryo_symbols::factory::new(Off), Off);
    let step = worker
        .prepare(
            &work.plan,
            work.node,
            &[],
            &[],
            &mut work.context.dictionary,
        )
        .unwrap();
    let node = work.plan.0.nodes.last_mut().unwrap();
    let shared = node.binding.take().expect("graph binding");
    let FileBuffers {
        mut store,
        mut scratch,
    } = FileBuffers::from(Store::<false>::default());
    assert!(store.cached_recipe(&mut scratch, work.node, node).is_none());
    assert_eq!(scratch.prepared_shapes.as_slice(), []);
    let local = store
        .store_recipe(&mut scratch, work.node, node, step)
        .unwrap();
    assert!(Arc::ptr_eq(
        &local,
        scratch.steps[NodeAddress::from(work.node).0]
            .as_ref()
            .unwrap()
    ));
    let worker_cached = store.cached_recipe(&mut scratch, work.node, node).unwrap();
    assert!(Arc::ptr_eq(&local, &worker_cached));
    node.binding = Some(Arc::clone(&shared));
    let cached = store.cached_recipe(&mut scratch, work.node, node).unwrap();
    assert!(Arc::ptr_eq(&shared, &cached));
    assert_eq!(
        scratch.prepared_shapes.as_slice(),
        std::slice::from_ref(&node.shape)
    );
}

#[test]
fn releasing_temporaries_preserves_tables_below_the_mark() {
    let FileBuffers {
        mut store,
        mut scratch,
    } = FileBuffers::from(Store::<false>::default());
    let shape = test_dispatch::numeric_shape(1);
    scratch
        .temporaries
        .push(TestTable::from_rows(&shape, &[&[3]]));
    assert_eq!(store.output_rows(&NodeTable::Absent), 0_usize.into());
    assert_eq!(store.output_rows(&NodeTable::Empty), 0_usize.into());
    let result = TestTable::from_rows(&shape, &[&[7], &[8]]);
    scratch.temporaries.push(result.clone());
    assert_eq!(
        usize::from(store.output_rows(&NodeTable::Materialized(TableHandle::Lent(result)))),
        2
    );
    store.release_temporaries(&mut scratch, 1_usize.into());
    assert_eq!(scratch.temporaries.len(), 1);
    assert_eq!(scratch.temporaries[0].rows_as_words(), [[3]]);
}
