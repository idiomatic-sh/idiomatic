//! Published columns are independent of the service that reads them.
use super::interface::TreeLookupServicePort;
use crate::tree_events::interface::TreeEventsServicePort as _;
use crate::tree_read::interface::TreeReadServicePort as _;
use crate::tree_read::types::{ElementForm, KindBits, Presence, PropertyText, TokenText};
use crate::trees::interface::TreesServicePort as _;
use instrumentation::Off;
use ryo_table::row_lookup::interface::RowLookupServicePort as _;
use ryo_table::row_lookup::types::{IndexKey, IndexSpare};
fn check(service: &mut impl TreeLookupServicePort) {
    let mut file = crate::tree_write::service_test::trees(Off).empty();
    let writer = file.writer(4.into());
    writer.enter_node(1.into(), 0.into(), 0.into());
    writer.node_property(7.into(), "root".into());
    writer.decoded_token(2.into(), 1.into(), 1.into(), 2.into(), "x".into());
    writer.leave_node(3.into());
    let columns = writer.finished().as_ref();
    assert_eq!(
        service.kinds(columns).collect::<Vec<_>>(),
        [1, 2].map(KindBits::from)
    );
    assert_eq!(service.presence_of(columns, 1.into()), Presence::Present);
    assert_eq!(service.presence_of(columns, 3.into()), Presence::Absent);
    let included = [2, 3].map(KindBits::from).into_iter().collect();
    let absent = [0, 3].map(KindBits::from).into_iter().collect();
    assert_eq!(service.intersects(columns, &included), Presence::Present);
    assert_eq!(service.intersects(columns, &absent), Presence::Absent);
    assert_eq!(service.form_of(columns, 1.into()), ElementForm::Token);
    assert_eq!(
        service.child_rows(columns, 0.into()).collect::<Vec<_>>(),
        [1.into()]
    );
    assert_eq!(
        service.starting_at(columns, 1.into()).collect::<Vec<_>>(),
        [1.into()]
    );
    assert_eq!(
        service.ending_at(columns, 3.into()).collect::<Vec<_>>(),
        [0.into()]
    );
    assert_eq!(
        service.decoded_of(columns, 1.into()),
        TokenText::Decoded("x".into())
    );
    assert_eq!(
        service.property_of(columns, 0.into(), 7.into()),
        PropertyText::Recorded("root".into())
    );
    let mut builder = ryo_table::row_lookup::factory::new(Off, IndexSpare::default());
    let detached = builder.build([IndexKey::from(1), IndexKey::from(2)].into_iter());
    service.recycle(detached);
    service.release_postings();
    file.clear();
    assert!(
        service
            .starting_at(file.as_ref(), 1.into())
            .next()
            .is_none()
    );
}
#[test]
fn another_worker_reads_and_releases_the_published_file() {
    check(&mut super::factory::new(
        Off,
        ryo_table::row_lookup::factory::new(Off, IndexSpare::default()),
        crate::numbering::factory::new(Off),
        crate::tree_text::factory::new(Off),
    ));
}
