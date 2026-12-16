//! Repeated lookups keep the same selection for the worker.
use super::interface::ScanBindingsServicePort as _;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort as _;
use instrumentation::Off;
use std::ptr;

#[test]
fn selected_bindings_are_retained_across_operations() {
    let policies = crate::builder::execution(Off, ryo_symbols::factory::new(Off));
    let selected = policies.scans();
    assert!(ptr::eq(selected.hierarchy(), policies.scans().hierarchy()));
    assert!(ptr::eq(
        selected.single_source(),
        policies.scans().single_source()
    ));
    assert!(ptr::eq(
        selected.paired_columns(),
        policies.scans().paired_columns()
    ));
    assert!(ptr::eq(selected.sets(), policies.scans().sets()));
    assert!(ptr::eq(selected.selection(), policies.scans().selection()));
}
