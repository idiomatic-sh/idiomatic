//! Independent source positions that share an offset retain their insertion order.
use super::schema::Topology;
use super::service::offsets;
use ryo_table::{ByteSpan, IndexBuilder, IndexKey, Position};

#[test]
fn equal_starts_keep_position_order_while_end_queries_use_the_other_column() {
    let mut topology = Topology::default();
    topology.span.extend([
        ByteSpan {
            start: 2.into(),
            end: 3.into(),
        },
        ByteSpan {
            start: 2.into(),
            end: 5.into(),
        },
    ]);
    let indexes = IndexBuilder::new(instrumentation::Off);
    assert!(
        offsets(&topology, &topology.by_start, 2.into(), |spare| {
            indexes.build(
                topology
                    .span
                    .iter()
                    .map(|span| IndexKey::from(u64::from(u32::from(span.start)))),
                spare,
            )
        })
        .eq([Position::from(0), Position::from(1)])
    );
    assert!(
        offsets(&topology, &topology.by_end, 5.into(), |spare| {
            indexes.build(
                topology
                    .span
                    .iter()
                    .map(|span| IndexKey::from(u64::from(u32::from(span.end)))),
                spare,
            )
        })
        .eq([Position::from(1)])
    );
}
