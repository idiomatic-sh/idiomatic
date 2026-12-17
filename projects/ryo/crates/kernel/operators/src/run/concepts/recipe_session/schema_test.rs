//! Retaining a prepared operation shares its original allocation.
use super::schema::RecipeHandle;
use crate::kernel_prepare::interface::KernelPrepareServicePort as _;
use crate::operator_catalog::types::OperatorName;
use crate::{test_kernels, test_operations};
use instrumentation::Off;
use std::ptr;

#[test]
fn cloned_handles_keep_the_same_step_alive() {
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
    let handle = RecipeHandle::from(step);
    let kept = handle.clone();
    assert!(ptr::eq(kept.as_ref(), handle.as_ref()));
    drop(handle);
    assert_eq!(OperatorName::from(kept.as_ref()), OperatorName::Rows);
}
