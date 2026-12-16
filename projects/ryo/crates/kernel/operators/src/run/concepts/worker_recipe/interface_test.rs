//! Graph recipes stay shared while the selected store owns its prepared shapes and temporaries.
use super::interface::{RecipeSessionServicePort as _, WorkerRecipeServicePort};
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::operator_catalog::types::OperatorName;
use crate::run::types::{FileBuffers, NodeTable, Publication, TableHandle};
use crate::steps::types::NodeAddress;
use crate::test_tables::{Store, TestTable};
use crate::{test_dispatch, test_kernels, test_operations};
use instrumentation::Off;
use std::sync::Arc;

#[test]
fn a_shared_recipe_survives_worker_local_storage_and_prepares_one_shape() {
    check_shared(&super::factory::new(Off));
}

fn check_shared<W>(policy: &W)
where
    W: WorkerRecipeServicePort,
{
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
    let address = NodeAddress::from(work.node).0;
    let node = &mut work.plan.0.nodes[address];
    let shared = node.binding.take().expect("graph binding");
    let mut buffers = FileBuffers::from(Store::<false>::default());
    assert!(
        W::Session::from((policy, &mut buffers))
            .cached_recipe(work.node, node)
            .is_none()
    );
    assert_eq!(buffers.scratch.prepared_shapes.as_slice(), []);
    let local = W::Session::from((policy, &mut buffers))
        .store_recipe(work.node, node, step)
        .unwrap();
    assert!(Arc::ptr_eq(
        &local,
        buffers.scratch.steps[address].as_ref().unwrap()
    ));
    let worker_cached = W::Session::from((policy, &mut buffers))
        .cached_recipe(work.node, node)
        .unwrap();
    assert!(Arc::ptr_eq(&local, &worker_cached));
    node.binding = Some(Arc::clone(&shared));
    let cached = W::Session::from((policy, &mut buffers))
        .cached_recipe(work.node, node)
        .unwrap();
    assert!(Arc::ptr_eq(&shared, &cached));
    assert_eq!(
        buffers.scratch.prepared_shapes.as_slice(),
        std::slice::from_ref(&node.shape)
    );
}

#[test]
fn releasing_temporaries_preserves_tables_below_the_mark() {
    check_release(&super::factory::new(Off));
}

fn check_release<W>(policy: &W)
where
    W: WorkerRecipeServicePort,
{
    let mut buffers = FileBuffers::from(Store::<false>::default());
    let shape = test_dispatch::numeric_shape(1);
    buffers
        .scratch
        .temporaries
        .push(TestTable::from_rows(&shape, &[&[3]]));
    assert_eq!(
        W::Session::from((policy, &mut buffers)).output_rows(&Publication(NodeTable::Absent)),
        0_usize.into()
    );
    assert_eq!(
        W::Session::from((policy, &mut buffers)).output_rows(&Publication(NodeTable::Empty)),
        0_usize.into()
    );
    let result = TestTable::from_rows(&shape, &[&[7], &[8]]);
    buffers.scratch.temporaries.push(result.clone());
    assert_eq!(
        usize::from(
            W::Session::from((policy, &mut buffers)).output_rows(&Publication(
                NodeTable::Materialized(TableHandle::Lent(result))
            ))
        ),
        2
    );
    W::Session::from((policy, &mut buffers)).release_temporaries(1_usize.into());
    assert_eq!(buffers.scratch.temporaries.len(), 1);
    assert_eq!(buffers.scratch.temporaries[0].rows_as_words(), [[3]]);
}
