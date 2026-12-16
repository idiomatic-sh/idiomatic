//! Repeated lookups keep the same selection for the worker.
use super::interface::ScanBindingsServicePort;
use crate::kernels::concepts::execution_policies::interface::ExecutionPoliciesServicePort as _;
use crate::operator_catalog::concepts::columns::interface::ColumnsServicePort as _;
use crate::operator_catalog::concepts::columns::service_test as pairs;
use crate::run::concepts::row_groups::service_test::{self as grouping, Projection};
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_table::table::types::RowHit;
use ryo_table::table_write::interface::TableWriteServicePort as _;
use std::ptr;
use std::sync::atomic::Ordering;

#[test]
fn selected_bindings_are_retained_across_operations() {
    let policies = crate::builder::execution(Recorder::default(), ryo_symbols::factory::new(Off));
    let selected = policies.scans();
    assert!(ptr::eq(selected, policies.scans()));
    check(selected);
}
fn check(selected: &impl ScanBindingsServicePort) {
    let hierarchy = selected.hierarchy();
    assert!(ptr::eq(hierarchy, selected.hierarchy()));
    let single_source = selected.single_source();
    assert!(ptr::eq(single_source, selected.single_source()));
    let paired_columns = selected.paired_columns();
    assert!(ptr::eq(paired_columns, selected.paired_columns()));
    let sets = selected.sets();
    assert!(ptr::eq(sets, selected.sets()));
    let partitions = selected.partitions();
    assert!(ptr::eq(partitions, selected.partitions()));
    let selection = selected.selection();
    assert!(ptr::eq(selection, selected.selection()));
}

#[test]
fn paired_membership_uses_the_selected_policy_for_build_probe_and_deduplication() {
    let (groups, calls) = grouping::traced(Projection::All);
    let matcher = crate::operator_catalog::concepts::ordered_match_groups::factory::new(
        Off,
        crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
    );
    let paired = crate::operator_catalog::concepts::columns::factory::new(Off, matcher, groups);
    let shape = crate::test_dispatch::numeric_shape(1);
    let left = TestTable::from_rows(&shape, &[&[1], &[7], &[7], &[3]]);
    let right = TestTable::from_rows(&shape, &[&[3], &[7]]);
    let mut writer = TestWriter::new(&shape);
    pairs::open(&paired, &left.reader(), &right.reader(), [], &mut writer)
        .copy_matching(&[0.into()], RowHit::Hit)
        .unwrap();
    assert_eq!(writer.finish().rows_as_words(), [[7], [3]]);
    assert_eq!(calls.membership.load(Ordering::Relaxed), 4);
    assert_eq!(calls.first.load(Ordering::Relaxed), 5);
}
