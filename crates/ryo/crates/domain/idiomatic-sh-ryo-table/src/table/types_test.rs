use crate::{CellWord, InlineKey};
use rustc_hash::{FxHashMap, FxHasher};
use std::borrow::Borrow as _;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher as _};

/// Hash the full sequence with the same fresh hasher for every representation.
fn digest<T>(value: &T) -> u64
where
    T: Hash + ?Sized,
{
    let mut hash = DefaultHasher::new();
    value.hash(&mut hash);
    hash.finish()
}

#[test]
fn an_inline_key_compares_and_hashes_as_its_cells() {
    let raw = [11_u64, 22, 33, 44, 55, 66];
    let words = raw.map(CellWord::from);
    for size in 0..=words.len() {
        let cells = words.get(..size).expect("prefix in range");
        let key = InlineKey::of(cells);
        let fx_hash = |write: &dyn Fn(&mut FxHasher)| {
            let mut hash = FxHasher::default();
            write(&mut hash);
            hash.finish()
        };
        let raw_hash = fx_hash(&|hasher| raw[..size].hash(hasher));
        assert_eq!(
            fx_hash(&|hasher| cells.hash(hasher)),
            raw_hash,
            "borrowed words hash as their raw words"
        );
        assert_eq!(
            fx_hash(&|hasher| key.hash(hasher)),
            raw_hash,
            "owned key hashes as raw words"
        );
        assert_eq!(key, InlineKey::of(cells), "equal cells at width {size}");
        assert_eq!(
            digest(&key),
            digest(raw.get(..size).expect("raw prefix")),
            "slice hash at width {size}"
        );
        let borrowed: &[CellWord] = key.borrow();
        assert_eq!(borrowed, cells, "borrowed cells");
        assert_ne!(key, InlineKey::of(&[CellWord::from(7)]), "unequal key");
    }
    let group = words.get(..5).expect("wide group");
    let mut groups = FxHashMap::default();
    assert!(
        groups.insert(InlineKey::of(group), 17_u32).is_none(),
        "first group insertion"
    );
    for _ in 0_u32..3 {
        assert_eq!(groups.get(group), Some(&17), "borrowed group lookup");
    }
    let emitted: &[CellWord] = groups.keys().next().expect("group").borrow();
    assert_eq!(emitted, group, "emit original order");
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
