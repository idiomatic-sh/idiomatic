//! published columns preserve parent and slot order.
use crate::tree_read::types::*;
use ryo_table::table::types::ByteSpan;
fn check(service: &mut impl super::super::super::interface::TreeReadServicePort) {
    let _sink = service.writer(4.into());
    service.enter_node(1.into(), 0.into(), 0.into());
    service.token(2.into(), 1.into(), 0.into(), 1.into());
    service.leave_node(1.into());
    assert_eq!(service.finished().kind_codes(), [1, 2].map(KindBits::from));
    assert_eq!(service.kind_of(0.into()), 1.into());
    assert_eq!(service.kind_codes(), [1, 2].map(KindBits::from));
    assert_eq!(service.node_count(), 1.into());
    assert_eq!(service.subtree_end_of(0.into()), 1.into());
    assert_eq!(service.own_end(), 2.into());
    assert_eq!(service.form_of(1.into()), ElementForm::Token);
    assert_eq!(service.implied_of(0.into()), Implied::No);
    assert_eq!(service.parent_of(1.into()), 0.into());
    assert_eq!(service.ordinal_of(1.into()), 0.into());
    assert_eq!(
        service.span_of(1.into()),
        ByteSpan {
            start: 0.into(),
            end: 1.into()
        }
    );
    assert_eq!(service.ids_of_field(1.into()), [1.into()]);
    assert_eq!(service.ids_of_kind(1.into()), [0.into()]);
    assert_eq!(service.children_of(0.into()), [1.into()]);
    assert_eq!(service.child_rows(0.into()).collect::<Vec<_>>(), [1.into()]);
    assert_eq!(service.attached_roots(), &[]);
    assert_eq!(
        service.starting_at(0.into()).collect::<Vec<_>>(),
        [0.into(), 1.into()]
    );
    assert_eq!(
        service.ending_at(1.into()).collect::<Vec<_>>(),
        [0.into(), 1.into()]
    );
    assert_eq!(
        service.kinds().collect::<Vec<_>>(),
        [1, 2].map(KindBits::from)
    );
    let expected: KindsPresent = [1, 2].map(KindBits::from).into_iter().collect();
    assert_eq!(service.kinds_present(), &expected);
    assert_eq!(service.presence_of(3.into()), Presence::Absent);
    assert_eq!(service.intersects(&expected), Presence::Present);
    assert_eq!(service.has_embedded_segments(), Presence::Absent);
    assert_eq!(service.decoded_of(1.into()), TokenText::AsWritten);
}
#[test]
fn published_columns_preserve_parent_and_slot_order() {
    use ryo_table::table::interface::TableServicePort as _;
    check(&mut super::super::super::factory::new(
        instrumentation::Off,
        ryo_table::factory::new(
            instrumentation::Off,
            ryo_table::row_lookup::types::IndexSpare::default(),
        )
        .row_lookup(),
        crate::numbering::factory::new(instrumentation::Off),
        crate::tree_text::factory::new(instrumentation::Off),
        crate::tree_write::factory::new(instrumentation::Off),
    ));
}
