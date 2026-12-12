use crate::CellWord;
use crate::row_key::service as row_key;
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
        let key = row_key::from_cells(cells);
        assert_eq!(
            key,
            row_key::from_cells(cells),
            "equal cells at width {size}"
        );
        assert_eq!(
            digest(&key),
            digest(raw.get(..size).expect("raw prefix")),
            "slice hash at width {size}"
        );
        let borrowed: &[CellWord] = key.borrow();
        assert_eq!(borrowed, cells, "borrowed cells");
        assert_ne!(
            key,
            row_key::from_cells(&[CellWord::from(7)]),
            "unequal key"
        );
    }
    let group = words.get(..5).expect("wide group");
    let mut groups = FxHashMap::default();
    assert!(
        groups.insert(row_key::from_cells(group), 17_u32).is_none(),
        "first group insertion"
    );
    for _ in 0_u32..3 {
        assert_eq!(groups.get(group), Some(&17), "borrowed group lookup");
    }
    let emitted: &[CellWord] = groups.keys().next().expect("group").borrow();
    assert_eq!(emitted, group, "emit original order");
}

#[test]
fn owned_and_borrowed_keys_match_the_raw_fx_hash() {
    let raw = [11_u64, 22, 33, 44, 55, 66];
    let words = raw.map(CellWord::from);
    for size in 0..=words.len() {
        let cells = words.get(..size).expect("prefix in range");
        let key = row_key::from_cells(cells);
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
    }
}

#[test]
fn grouping_keeps_the_first_equal_key_and_resets_both_buffers() {
    use crate::{ColumnNumber, RowNumber};
    let recorder = instrumentation::recording::Recorder::default();
    let grouping = row_key::RowGrouping::new(recorder.clone());
    let mut order = vec![RowNumber::from(99)];
    let mut kept = order.clone();
    let cell = |column: ColumnNumber, row: RowNumber| {
        let value = match (u32::from(column), u32::from(row)) {
            (0, 1) => 1_u64,
            (0, _) => 2,
            (1, 3) => 7,
            _ => 4,
        };
        CellWord::from(value)
    };
    grouping.first_rows(2.into(), 5.into(), cell, &mut order, &mut kept);
    assert_eq!(kept, [0_u32, 1, 3].map(RowNumber::from));
    grouping.first_rows(2.into(), 0.into(), cell, &mut order, &mut kept);
    assert_eq!(kept, Vec::<RowNumber>::new());
    assert_eq!(order, Vec::<RowNumber>::new());
    let snapshot = recorder.snapshot().expect("closed spans");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["table.row_key.first_rows"].calls,
        1
    );
}

#[test]
fn keys_beyond_the_inline_length_range_retain_the_entire_tail() {
    let cells = (0_u64..=256).map(CellWord::from).collect::<Vec<_>>();
    let key = row_key::from_cells(&cells);
    let actual: &[CellWord] = key.borrow();
    assert_eq!(actual, cells);
    assert_ne!(key, row_key::from_cells(&[0_u64.into()]));
}
