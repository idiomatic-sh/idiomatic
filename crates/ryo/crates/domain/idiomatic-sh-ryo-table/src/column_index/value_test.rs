use crate::{CellWord, ColumnIndex, IndexKey, IndexSpare, RowNumber};

#[test]
fn an_index_answers_each_keys_rows_in_row_order() {
    for base in [0, 1_u64 << 40_u32] {
        let keys = [base + 1, base, base + 1, base + 2, base + 1].map(IndexKey::from);
        let mut spare = IndexSpare::default();
        let mut seen = std::cell::Cell::new(0_usize);
        let built = ColumnIndex::build(
            keys.len().into(),
            |row| {
                seen.set(seen.get() + 1);
                *keys
                    .get(usize::try_from(u32::from(row)).expect("fixture ordinal"))
                    .expect("valid row")
            },
            &mut spare,
        );
        assert_eq!(*seen.get_mut(), keys.len(), "visits each input once");
        let provided = ColumnIndex::from_keys(keys.len().into(), keys.to_vec(), &mut spare);
        for index in [&built, &provided] {
            assert_eq!(
                index.get((base + 1).into()).0,
                [0, 2, 4].map(RowNumber::from),
                "postings retain order"
            );
            assert_eq!(index.get(base.into()).0, [RowNumber::from(1)], "second key");
            assert!(index.get(u64::MAX.into()).0.is_empty(), "missing key");
        }
    }
    let word = u64::MAX;
    assert_eq!(
        u64::from(ColumnIndex::key_of([CellWord::from(word)].into_iter())),
        word,
        "one-cell key is unchanged"
    );
    assert_eq!(
        u64::from(ColumnIndex::key_of([].into_iter())),
        0,
        "empty key"
    );
}

#[test]
fn a_given_back_index_lends_its_buffers_to_the_next() {
    for base in [0, 1_u64 << 40_u32] {
        let mut spare = IndexSpare::default();
        let mut keys = Vec::with_capacity(128);
        keys.extend((0_u64..64).map(|ordinal| IndexKey::from(base + ordinal % 3)));
        let address = keys.as_ptr();
        let index = ColumnIndex::from_keys(keys.len().into(), keys, &mut spare);
        let postings = index.get(base.into()).0.as_ptr();
        index.give_back(&mut spare);
        let mut next = spare.keys();
        assert_eq!(next.as_ptr(), address, "fitting keys reused");
        next.clear();
        next.extend((0_u64..64).map(|ordinal| IndexKey::from(base + ordinal % 3)));
        let reused = ColumnIndex::from_keys(next.len().into(), next, &mut spare);
        if base != 0 {
            assert_eq!(
                reused.get(base.into()).0.as_ptr(),
                postings,
                "sparse row buffer reused"
            );
        }
    }
    let mut spare = IndexSpare::default();
    let keys = vec![IndexKey::from(0); 65_537];
    ColumnIndex::from_keys(keys.len().into(), keys, &mut spare).give_back(&mut spare);
    assert_eq!(spare.keys().capacity(), 0, "oversized scratch is released");
}
