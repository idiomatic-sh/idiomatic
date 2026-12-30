use crate::table::types::{ByteSpan, Count, NameText, Offset, Position};

#[test]
fn scalar_primitives_preserve_their_values() {
    const COUNT: Count = Count(37_usize);
    const POSITION: Position = Position(23_u32);
    const OFFSET: Offset = Offset(99_u32);

    assert_eq!(usize::from(Count::ZERO), 0, "zero count");
    assert_eq!(usize::from(COUNT), 37, "count encoding");
    assert_eq!(Count::from(37_usize), COUNT, "count round-trip");
    assert_eq!(u32::from(POSITION), 23, "position encoding");
    assert_eq!(Position::from(23_u32), POSITION, "position round-trip");
    assert_eq!(u32::from(OFFSET), 99, "offset encoding");
    assert_eq!(Offset::from(99_u32), OFFSET, "offset round-trip");
    assert_eq!(
        (
            u32::from(ByteSpan::NO_SPAN.start),
            u32::from(ByteSpan::NO_SPAN.end)
        ),
        (u32::MAX, 0),
        "absent span"
    );
    let name = NameText::from("identifier");
    assert_eq!(<&str>::from(name), "identifier", "name round-trip");
}
