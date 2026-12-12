use crate::table::service as table;
#[test]
fn scalar_constants_preserve_their_words() {
    use crate::{CellWord, Count, NO_SPAN, Position};
    const WORD: CellWord = table::cell_word_from_le_bytes(0x1234_5678_9abc_def0_u64.to_le_bytes());
    const COUNT: Count = table::count_from_le_bytes(37_usize.to_le_bytes());
    const POSITION: Position = table::position_from_le_bytes(23_u32.to_le_bytes());
    assert_eq!(u64::from(WORD), 0x1234_5678_9abc_def0, "cell encoding");
    assert_eq!(usize::from(COUNT), 37, "count encoding");
    assert_eq!(u32::from(POSITION), 23, "position encoding");
    assert_eq!(
        (u32::from(NO_SPAN.start), u32::from(NO_SPAN.end)),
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
