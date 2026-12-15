//! An owned column description needs one result vector and one string per field.
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_relations::catalog::interface::{CatalogServicePort as _, ResolveCatalog as _};
use ryo_relations::catalog::types::{Column, ParameterColumn};
use ryo_relations::description::interface::DescriptionServicePort as _;
use std::hint;

/// Measure the public reader with a fresh heap profiler.
fn measure_description() {
    let catalog = ryo_relations::factory::new(Off).catalog();
    let description = catalog.description();
    let fields = [ParameterColumn::Name, ParameterColumn::Kind]
        .map(|column| catalog.field(Column::Parameter(column)));
    let _profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    let columns = hint::black_box(description.describe(hint::black_box(fields).into_iter()));
    let live = HeapStats::get();
    assert_eq!(columns.len(), fields.len());
    assert!(live.total_blocks - before.total_blocks <= 3);
    assert_eq!(
        live.total_blocks - before.total_blocks,
        u64::try_from(live.curr_blocks - before.curr_blocks)
            .expect("live blocks fit the cumulative count")
    );
    drop(columns);
    let after = HeapStats::get();
    assert_eq!(after.curr_bytes, before.curr_bytes);
}

ryo_replay::allocation_cases! {
    fn describing_columns_only_allocates_the_returned_values() {
        measure_description();
    }
}
