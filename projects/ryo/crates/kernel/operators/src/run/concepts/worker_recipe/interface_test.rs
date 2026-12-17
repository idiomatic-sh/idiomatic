//! Graph recipes stay shared while the selected store owns its prepared shapes and temporaries.
use super::interface::WorkerRecipeServicePort;
use crate::frame_owner::types::FrameLoan;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::operator_catalog::types::OperatorName;
use crate::prepare::types_test as prepared;
use crate::run::concepts::recipe_session::interface::RecipeSessionServicePort as _;
use crate::run::concepts::recipe_session::schema::RecipeLookup;
use crate::run::types::FileBuffers;
use crate::steps::schema::NodeAddress;
use crate::test_tables::Store;
use crate::{test_kernels, test_operations};
use instrumentation::Off;
use std::sync::Arc;

#[test]
fn a_shared_recipe_survives_worker_local_storage_and_prepares_one_shape() {
    check_shared(&super::factory::new(
        Off,
        crate::run::concepts::writers::factory::new(Off),
    ));
}

fn check_shared<W>(policy: &W)
where
    W: WorkerRecipeServicePort,
{
    let mut work = test_operations::workload(OperatorName::Rows, 2, Off).unwrap();
    let worker = test_kernels::worker(crate::kernel_fixture::symbols(Off), Off);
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
    let node = &mut prepared::edit_graph(&mut work.plan).nodes[address];
    let shared = node.binding.take().expect("graph binding");
    let mut buffers = FileBuffers::from(Store::<false>::default());
    assert!(matches!(
        W::Session::from((policy, FrameLoan(&mut buffers))).cached_recipe(work.node, node),
        RecipeLookup::Miss
    ));
    assert_eq!(buffers.scratch.prepared_shapes.as_slice(), []);
    let local = W::Session::from((policy, FrameLoan(&mut buffers)))
        .store_recipe(work.node, node, step)
        .unwrap();
    assert!(std::ptr::eq(
        local.as_ref(),
        buffers.scratch.steps[address].as_deref().unwrap()
    ));
    let RecipeLookup::Hit(worker_cached) =
        W::Session::from((policy, FrameLoan(&mut buffers))).cached_recipe(work.node, node)
    else {
        panic!("cached step missing")
    };
    assert!(std::ptr::eq(local.as_ref(), worker_cached.as_ref()));
    node.binding = Some(Arc::clone(&shared));
    let RecipeLookup::Hit(cached) =
        W::Session::from((policy, FrameLoan(&mut buffers))).cached_recipe(work.node, node)
    else {
        panic!("cached step missing")
    };
    assert!(std::ptr::eq(shared.as_ref(), cached.as_ref()));
    assert_eq!(
        buffers.scratch.prepared_shapes.as_slice(),
        std::slice::from_ref(&node.shape)
    );
}
