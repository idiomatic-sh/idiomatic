//! Each request gets independent file and offset state.
use crate::{
    locate::{interface::LocateServicePort as _, types::Place},
    tree_read::interface::TreeReadServicePort as _,
};
fn check(service: &impl super::interface::TreesServicePort) {
    assert_eq!(service.empty().element_count(), 0.into());
    assert_eq!(
        service.locate().place_of(b"a".as_slice().into(), 1.into()),
        Place::At {
            line: 1.into(),
            column: 2.into()
        }
    );
}
#[test]
fn empty_workers_start_before_any_input() {
    use ryo_table::table::interface::TableServicePort as _;
    let lookup = ryo_table::factory::new(
        instrumentation::Off,
        ryo_table::row_lookup::types::IndexSpare::default(),
    )
    .row_lookup();
    check(&super::factory::new(
        instrumentation::Off,
        move || {
            crate::tree_read::factory::new(
                instrumentation::Off,
                lookup.clone(),
                crate::numbering::factory::new(instrumentation::Off),
                crate::tree_text::factory::new(instrumentation::Off),
                crate::tree_write::factory::new(instrumentation::Off),
            )
        },
        || crate::locate::factory::new(instrumentation::Off),
    ));
}
