//! Exercise the library's traits with the same private implementer as the isolated allocation target.
#[path = "../tests/fixtures.rs"]
mod fixtures;

#[test]
fn table_ports_compose_on_one_worker() {
    fixtures::support::reads::run(None);
}

#[test]
fn scalar_constants_preserve_their_words() {
    use crate::{CellWord, Count, NO_SPAN, Position};
    const WORD: CellWord = CellWord::from_le_bytes(0x1234_5678_9abc_def0_u64.to_le_bytes());
    const COUNT: Count = Count::from_le_bytes(37_usize.to_le_bytes());
    const POSITION: Position = Position::from_le_bytes(23_u32.to_le_bytes());
    assert_eq!(u64::from(WORD), 0x1234_5678_9abc_def0, "cell encoding");
    assert_eq!(usize::from(COUNT), 37, "count encoding");
    assert_eq!(u32::from(POSITION), 23, "position encoding");
    assert_eq!(
        (u32::from(NO_SPAN.start), u32::from(NO_SPAN.end)),
        (u32::MAX, 0),
        "absent span"
    );
}
