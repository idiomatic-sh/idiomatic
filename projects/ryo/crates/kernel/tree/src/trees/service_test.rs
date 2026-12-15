//! Each request gets independent file and offset state.
use super::interface::TreesServicePort;
use crate::locate::interface::LocateServicePort as _;
use crate::locate::types::Place;
use crate::tree_lookup::interface::TreeLookupServicePort as _;
use crate::tree_read::interface::TreeReadServicePort as _;
use crate::tree_read::types::{FileColumns, KindBits, Presence};
use instrumentation::Off;
use ryo_table::row_lookup::types::IndexSpare;
use ryo_table::table::interface::TableServicePort as _;
fn check(service: &impl TreesServicePort) {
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
    let lookup = ryo_table::factory::new(Off, IndexSpare::default()).row_lookup();
    let queries = crate::tree_lookup::factory::new(
        Off,
        lookup.clone(),
        crate::numbering::factory::new(Off),
        crate::tree_text::factory::new(Off),
    );
    check(&super::factory::new(
        Off,
        queries.clone(),
        move || {
            crate::tree_read::factory::new(
                Off,
                lookup.clone(),
                crate::numbering::factory::new(Off),
                queries.clone(),
                crate::tree_write::factory::new(Off),
            )
        },
        || crate::locate::factory::new(Off),
    ));
}
