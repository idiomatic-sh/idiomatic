//! Behavioral proof of `CompositeProbeBindingService` composite-key matching and suffix filtering.
use super::interface::CompositeProbeBindingServicePort;
use crate::kernels::concepts::composite_probe::interface::CompositeProbeServicePort as _;
use crate::run::service_test::{Calls, ScanRecorder};
use crate::test_tables::TestTable;
use instrumentation::recording::Recorder;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, RowCount, RowHit, RowNumber, ShapeColumn};
use ryo_table::table_columns::interface::TableColumnsServicePort as _;

const RIGHT_PROBE: &str =
    "ryo_operators::kernels::concepts::composite_probe_binding::service::unmatched_against_right";
const LEFT_GROUPS: &str =
    "ryo_operators::kernels::concepts::composite_probe_binding::service::unmatched_left_groups";

#[test]
fn composite_probe_binding_filters_unmatched_rows_and_records_points() {
    let events = Recorder::default();
    let binding = super::factory::new(ScanRecorder {
        scope: "probe",
        events: events.clone(),
    });
    assert_eq!(
        binding.word_match(CellWord::from(7_u64), CellWord::from(7_u64)),
        RowHit::Hit
    );
    assert_eq!(
        binding.word_match(CellWord::from(7_u64), CellWord::from(8_u64)),
        RowHit::Miss
    );
    check(&binding);
    assert_eq!(events, Calls(RIGHT_PROBE, 1));
    assert_eq!(events, Calls(LEFT_GROUPS, 1));
}

fn check<B>(binding: &B)
where
    B: CompositeProbeBindingServicePort,
{
    let shape = Shape::from(vec![
        ShapeColumn {
            name: "a".to_owned().into(),
            kind: CellKind::Node,
        },
        ShapeColumn {
            name: "b".to_owned().into(),
            kind: CellKind::Node,
        },
    ]);
    let left_table = TestTable::from_rows(&shape, &[&[1, 10], &[2, 20], &[1, 10], &[3, 30]]);
    let right_table = TestTable::from_rows(&shape, &[&[1, 10]]);
    let left_reader = left_table.reader();
    let right_reader = right_table.reader();
    let left_cols = [
        left_reader.column(ColumnNumber::from(0_u32)),
        left_reader.column(ColumnNumber::from(1_u32)),
    ];
    let right_cols = [
        right_reader.column(ColumnNumber::from(0_u32)),
        right_reader.column(ColumnNumber::from(1_u32)),
    ];
    let reader = B::Reader::from((binding, left_cols.as_slice(), right_cols.as_slice()));
    assert_eq!(
        reader.key_match(RowNumber::from(0_u32), RowNumber::from(0_u32)),
        RowHit::Hit
    );
    assert_eq!(
        reader.key_match(RowNumber::from(1_u32), RowNumber::from(0_u32)),
        RowHit::Miss
    );
    let against_right: Vec<u32> = reader
        .unmatched_against_right(
            RowCount::from(4_usize),
            RowCount::from(1_usize),
            0_u32.into(),
        )
        .expect("probe against right")
        .map(u32::from)
        .collect();
    assert_eq!(against_right, vec![1, 3]);
    let left_groups: Vec<u32> = reader
        .unmatched_left_groups(
            RowCount::from(4_usize),
            RowCount::from(1_usize),
            1_u32.into(),
        )
        .expect("probe left groups")
        .map(u32::from)
        .collect();
    assert_eq!(left_groups, vec![1, 3]);
}
