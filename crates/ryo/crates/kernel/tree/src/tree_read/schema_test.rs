//! Independent source positions that share an offset retain their insertion order.
use super::schema::{Topology, offsets};
use ryo_table::{ByteSpan, IndexBuilder, Position};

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
        offsets(&topology, &indexes, &topology.by_start, 2.into(), |span| {
            span.start
        })
        .eq([Position::from(0), Position::from(1)])
    );
    assert!(
        offsets(&topology, &indexes, &topology.by_end, 5.into(), |span| span
            .end)
        .eq([Position::from(1)])
    );
}
