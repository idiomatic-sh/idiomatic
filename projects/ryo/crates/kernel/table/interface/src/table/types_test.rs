#[test]
fn scalar_constants_preserve_their_words() {
    use crate::{
        table::types::ByteSpan, table::types::CellWord, table::types::Count, table::types::Position,
    };
    const WORD: CellWord = CellWord(0x1234_5678_9abc_def0_u64);
    const COUNT: Count = Count(37_usize);
    const POSITION: Position = Position(23_u32);
    assert_eq!(u64::from(WORD), 0x1234_5678_9abc_def0, "cell encoding");
    assert_eq!(usize::from(COUNT), 37, "count encoding");
    assert_eq!(u32::from(POSITION), 23, "position encoding");
    assert_eq!(
        (
            u32::from(ByteSpan::NO_SPAN.start),
            u32::from(ByteSpan::NO_SPAN.end)
        ),
        (u32::MAX, 0),
        "absent span"
    );
}

#[test]
fn half_words_preserve_both_halves_when_widened_for_addressing() {
    for bits in [0_u32, 65_535, 65_536, 0xABCD_1234, u32::MAX] {
        assert_eq!(
            usize::from(super::types::Half::from(bits)),
            usize::try_from(bits).expect("native width holds a half word")
        );
    }
}
