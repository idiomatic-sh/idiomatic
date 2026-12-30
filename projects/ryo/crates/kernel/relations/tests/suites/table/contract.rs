//! External contract checks for `ryo_relations::table::factory::new`.

use instrumentation::Off;
use ryo_relations::table::interface::TableServicePort as _;
use ryo_relations::table::types::{ByteSpan, Offset};

#[test]
fn public_table_factory_constructs_byte_span() {
    let service = ryo_relations::table::factory::new(Off);
    let start = Offset::from(4_u32);
    let end = Offset::from(10_u32);
    assert_eq!(service.byte_span(start, end), ByteSpan { start, end });
}
