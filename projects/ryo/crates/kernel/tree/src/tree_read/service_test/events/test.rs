//! unlocated and implied nodes retain distinct spans.
use crate::tree_read::types::*;
use ryo_table::table::types::ByteSpan;
fn check(service: &mut impl super::super::super::interface::TreeReadServicePort) {
    let _sink = service.writer(8.into());
    let root = ryo_table::table::types::Position::from(0);
    let token = ryo_table::table::types::Position::from(1);
    service.enter_node(1.into(), 0.into(), 0.into());
    let implied = Implied::Yes;
    assert_ne!(service.implied_of(token), implied);
    service.enter_implied_node(2.into(), 0.into());
    assert_eq!(service.implied_of(token), implied);
    service.leave_node(0.into());
    let unlocated = ryo_table::table::types::Position::from(2);
    let absent = ByteSpan::NO_SPAN;
    assert_ne!(service.span_of(unlocated), absent);
    service.enter_unlocated_node(3.into(), 0.into());
    assert_eq!(service.span_of(unlocated), absent);
    service.leave_node(0.into());
    let four = ryo_table::table::types::Count::from(4);
    assert_ne!(service.element_count(), four);
    service.decoded_token(4.into(), 0.into(), 0.into(), 1.into(), "a".into());
    service.leave_node(1.into());
    assert_eq!(service.element_count(), four);
    assert_eq!(
        service.embed(
            root,
            EmbeddedText {
                text: "a".into(),
                mapping: EmbeddedMapping::Exact(0.into())
            }
        ),
        EmbeddedRoot(4.into())
    );
    service.enter_node(5.into(), 0.into(), 0.into());
    let embedded = ryo_table::table::types::Position::from(4);
    let span = ByteSpan {
        start: 0.into(),
        end: 1.into(),
    };
    assert_ne!(service.span_of(embedded), span);
    service.leave_node(1.into());
    assert_eq!(service.span_of(embedded), span);
    assert_eq!(service.finished().own_end(), 4.into());
    assert_eq!(service.decoded_of(3.into()), TokenText::Decoded("a".into()));
    assert_eq!(
        service.embedded_segments().collect::<Vec<_>>(),
        [EmbeddedSpan {
            host: root,
            root: 4.into(),
            end: 5.into()
        }]
    );
}
#[test]
fn unlocated_and_implied_nodes_retain_distinct_spans() {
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
