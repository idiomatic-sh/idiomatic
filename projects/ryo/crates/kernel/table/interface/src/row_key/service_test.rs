use super::interface::RowKeyServicePort;
use super::types::{GroupingBuffers, InlineKey};
use crate::table::schema::ColumnNumber;
use crate::table::types::RowBuffer;
use crate::table::types::{CellWord, RowNumber};
use instrumentation::Off;
use instrumentation::recording::Recorder;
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
        let key = InlineKey::from(cells);
        assert_eq!(key, InlineKey::from(cells), "equal cells at width {size}");
        assert_eq!(
            digest(&key),
            digest(raw.get(..size).expect("raw prefix")),
            "slice hash at width {size}"
        );
        let borrowed: &[CellWord] = key.borrow();
        assert_eq!(borrowed, cells, "borrowed cells");
        assert_ne!(
            key,
            InlineKey::from([CellWord::from(7)].as_slice()),
            "unequal key"
        );
    }
    let group = words.get(..5).expect("wide group");
    let mut groups = FxHashMap::default();
    assert!(
        groups.insert(InlineKey::from(group), 17_u32).is_none(),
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
    fn fx_hash<T>(value: &T) -> u64
    where
        T: Hash + ?Sized,
    {
        let mut hash = FxHasher::default();
        value.hash(&mut hash);
        hash.finish()
    }

    let raw = [11_u64, 22, 33, 44, 55, 66];
    let words = raw.map(CellWord::from);
    for size in 0..=words.len() {
        let cells = words.get(..size).expect("prefix in range");
        let key = InlineKey::from(cells);
        let raw_hash = fx_hash(&raw[..size]);
        assert_eq!(
            fx_hash(cells),
            raw_hash,
            "borrowed words hash as their raw words"
        );
        assert_eq!(fx_hash(&key), raw_hash, "owned key hashes as raw words");
    }
}

#[test]
fn grouping_keeps_the_first_equal_key_and_resets_both_buffers() {
    let recorder = Recorder::default();
    let grouping = super::factory::new(recorder.clone());
    let mut buffers = GroupingBuffers {
        order: RowBuffer(vec![RowNumber::from(99)]),
        kept: RowBuffer(vec![RowNumber::from(99)]),
    };
    let cell = |column: ColumnNumber, row: RowNumber| {
        let value = match (u32::from(column), u32::from(row)) {
            (0, 1) => 1_u64,
            (0, _) => 2,
            (1, 3) => 7,
            _ => 4,
        };
        CellWord::from(value)
    };
    let columns =
        (0_u32..2).map(|column| (0_u32..5).map(move |row| cell(column.into(), row.into())));
    assert_eq!(
        grouping.first_rows(columns.clone(), 5.into(), &mut buffers),
        3.into()
    );
    assert_eq!(buffers.kept.0, [0_u32, 1, 3].map(RowNumber::from));
    assert_eq!(
        grouping.first_rows(columns, 0.into(), &mut buffers),
        0.into()
    );
    assert_eq!(buffers.kept.0, Vec::<RowNumber>::new());
    assert_eq!(buffers.order.0, Vec::<RowNumber>::new());
    let snapshot = recorder.snapshot().expect("closed spans");
    assert_eq!(
        snapshot.threads[&std::thread::current().id()].points["table.row_key.first_rows"].calls,
        1
    );
}

#[test]
fn keys_beyond_the_inline_length_range_retain_the_entire_tail() {
    let cells = (0_u64..=256).map(CellWord::from).collect::<Vec<_>>();
    let key = InlineKey::from(cells.as_slice());
    let actual: &[CellWord] = key.borrow();
    assert_eq!(actual, cells);
    assert_ne!(key, InlineKey::from([0_u64.into()].as_slice()));
}

fn check(service: &impl RowKeyServicePort) {
    let mut buffers = GroupingBuffers::empty();
    let columns = [[5, 2, 5], [1, 1, 1]]
        .into_iter()
        .map(|values| values.into_iter().map(CellWord::from));
    assert_eq!(
        service.first_rows(columns, 3.into(), &mut buffers),
        2.into()
    );
    assert_eq!(buffers.kept.0, [0, 1].map(RowNumber::from));
    assert_eq!(buffers.order.0, [1, 0, 2].map(RowNumber::from));
}

#[test]
fn ordered_keys_keep_source_positions() {
    check(&super::factory::new(Off));
}
