//! A borrowed matcher must select the original policy for every column loan.
use super::interface::OrderedMatchGroupsServicePort as _;
use crate::kernels::concepts::composite_probe::types::CompositeProbeReader;
use crate::operator_catalog::collections::operators::project::types::ProjectWriter;
use crate::operator_catalog::concepts::paired_columns::interface::PairedColumnsServicePort as _;
use crate::test_tables::{TestTable, TestWriter};
use instrumentation::Off;
use instrumentation::recording::Recorder;
use std::ptr;

#[test]
fn borrowing_the_policy_preserves_the_workers_selection() {
    let owner = super::factory::new(
        Recorder::default(),
        crate::operator_catalog::concepts::ordered_match_keys::factory::new(Off),
    );
    let binding = crate::operator_catalog::concepts::paired_columns::factory::new(
        Off,
        &owner,
        crate::run::concepts::row_groups::factory::new(Off, ProjectWriter::default()),
        CompositeProbeReader::default(),
    );
    let shape = crate::test_dispatch::numeric_shape(1);
    let table = TestTable::from_rows(&shape, &[&[1]]);
    let reader = table.reader();
    let mut sink = TestWriter::new(&shape);
    let pair = crate::operator_catalog::concepts::paired_columns::service_test::open(
        &binding,
        &reader,
        &reader,
        [],
        &mut sink,
    );
    assert!(ptr::eq(*pair.matcher(), ptr::from_ref(&owner)));
    assert!(ptr::eq(pair.matcher().group_policy(), owner.group_policy()));
}
