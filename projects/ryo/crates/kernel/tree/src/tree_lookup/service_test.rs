//! Published columns are independent of the service that reads them.
use crate::tree_read::types::{ElementForm, KindBits, Presence, PropertyText, TokenText};
use crate::{
    tree_events::interface::TreeEventsServicePort as _,
    tree_read::interface::TreeReadServicePort as _, trees::interface::TreesServicePort as _,
};
fn check(service: &impl super::interface::TreeLookupServicePort) {
    let mut file = crate::tree_write::service_test::trees(instrumentation::Off).empty();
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
    use ryo_table::table::interface::TableServicePort as _;
    check(&super::factory::new(
        instrumentation::Off,
        ryo_table::factory::new(
            instrumentation::Off,
            ryo_table::row_lookup::types::IndexSpare::default(),
        )
        .row_lookup(),
        crate::numbering::factory::new(instrumentation::Off),
        crate::tree_text::factory::new(instrumentation::Off),
    ));
}
