//! Each request gets independent file and offset state.
use crate::{
    locate::{interface::LocateServicePort as _, types::Place},
    tree_read::{
        interface::TreeReadServicePort as _,
        types::{FileColumns, KindBits, Presence},
    },
};
fn check(service: &impl super::interface::TreesServicePort) {
    use crate::tree_lookup::interface::TreeLookupServicePort as _;
    let columns = FileColumns {
        present: [KindBits::from(2)].into_iter().collect(),
        ..FileColumns::default()
    };
    assert_eq!(
        service.lookup().presence_of(&columns, 0.into()),
        Presence::Absent
    );
    assert_eq!(
        service.lookup().presence_of(&columns, 2.into()),
        Presence::Present
    );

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
    let queries = crate::tree_lookup::factory::new(
        instrumentation::Off,
        lookup.clone(),
        crate::numbering::factory::new(instrumentation::Off),
        crate::tree_text::factory::new(instrumentation::Off),
    );
    check(&super::factory::new(
        instrumentation::Off,
        queries.clone(),
        move || {
            crate::tree_read::factory::new(
                instrumentation::Off,
                lookup.clone(),
                crate::numbering::factory::new(instrumentation::Off),
                queries.clone(),
                crate::tree_write::factory::new(instrumentation::Off),
            )
        },
        || crate::locate::factory::new(instrumentation::Off),
    ));
}
