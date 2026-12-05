use crate::{CellWord, Half, ReservedWords, WordMap, WordRenumbering};

#[test]
fn a_word_map_answers_base_own_reserved_and_absent_words() {
    let absent = CellWord::from(999);
    let mut reserved = ReservedWords::new(absent);
    reserved.reserve(0xffff_0017.into(), 401.into());
    reserved.reserve(0.into(), 400.into());
    let mut map = WordMap::new(WordRenumbering(&[1, 7, 11].map(Half::from)), reserved);
    map.own(3.into(), 27.into());
    let earlier = map.clone();
    map.own(4.into(), 29.into());
    for snapshot in [&map, &map.clone()] {
        for (raw, expected) in [
            (0, 1),
            (1, 7),
            (2, 11),
            (3, 27),
            (4, 29),
            (0xffff_0017, 401),
            (u64::from(u32::MAX), 999),
            (5, 999),
            (1_u64 << 32_u32, 999),
        ] {
            assert_eq!(
                snapshot.run_word(raw.into()),
                expected.into(),
                "translation of {raw}"
            );
        }
    }
    assert_eq!(
        earlier.run_word(4.into()),
        absent,
        "previous slot retained its own prefix"
    );
}
