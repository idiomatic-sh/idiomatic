//! Verify semantic key cell ordering and symbol bounds checking.
use super::schema::Key;
use super::service::{checked_semantic_key, part};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::{
    column_read::interface::ColumnReadServicePort as ColumnRead,
    table::types::{CellKind, CellWord, RowNumber},
};

#[derive(Clone, Copy)]
struct SliceColumn<'a>(&'a [CellWord]);

impl ColumnRead for SliceColumn<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).unwrap_or_default()]
    }
    fn direct_slice(&self) -> ryo_table::table::types::DirectSlice<'_> {
        ryo_table::table::types::DirectSlice::Translated
    }
}

#[test]
fn orders_symbols_lexically_and_numbers_signed() {
    let fixture_words = ryo_symbols::factory::new(instrumentation::Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let zebra = CellWord::from(u64::from(u32::from(
        fixture_words.intern(&mut dict, b"zebra".as_slice().into()),
    )));
    let alpha = CellWord::from(u64::from(u32::from(
        fixture_words.intern(&mut dict, b"alpha".as_slice().into()),
    )));
    assert!(part(&dict, CellKind::Symbol, alpha) < part(&dict, CellKind::Symbol, zebra));

    let neg = CellWord::from((-5_i64).cast_unsigned());
    let pos = CellWord::from(3_u64);
    assert!(part(&dict, CellKind::Number, neg) < part(&dict, CellKind::Number, pos));

    let words = [zebra, alpha];
    let columns = [SliceColumn(&words)];
    let kinds = [CellKind::Symbol];
    let first = checked_semantic_key(
        Key {
            columns: &columns,
            row: 0.into(),
        },
        &dict,
        &kinds,
    )
    .expect("valid symbol");
    let second = checked_semantic_key(
        Key {
            columns: &columns,
            row: 1.into(),
        },
        &dict,
        &kinds,
    )
    .expect("valid symbol");
    assert!(second < first);

    let bad_words = [CellWord::from(999_u64)];
    let bad_cols = [SliceColumn(&bad_words)];
    assert_eq!(
        checked_semantic_key(
            Key {
                columns: &bad_cols,
                row: 0.into(),
            },
            &dict,
            &kinds,
        )
        .err(),
        Some(OperatorFault::ShapeMismatch)
    );
}

#[test]
fn merge_keys_rejects_duplicate_orders_before_emitting_from_either_input() {
    use super::interface::OrderedMatchKeysServicePort as _;
    use crate::operator_catalog::collections::operators::ordered_match::types::OrderedKey;
    let kit = instrumentation::recording::Recorder::default();
    let owner =
        crate::test_worker::kernels(ryo_symbols::factory::new(instrumentation::Off), kit.clone());
    let entry = |row: u32, order| OrderedKey {
        key: 7_i64,
        point: (order, row.into()),
    };
    let duplicate = [entry(0, 2), entry(1, 2)];
    let left = [entry(3, 1)];
    let right = [entry(4, 1), entry(5, 3)];
    let mut pairs = Vec::new();
    for (first, second) in [(&duplicate[..], &right[..]), (&left[..], &duplicate[..])] {
        assert_eq!(
            owner.merge_keys(first, second, |one, two| pairs.push((one, two))),
            Err(OperatorFault::DuplicateOrder)
        );
        assert_eq!(pairs, []);
    }
    owner
        .merge_keys(&left, &right, |one, two| pairs.push((one, two)))
        .unwrap();
    assert_eq!(pairs, [(3.into(), 5.into())]);
    let snapshot = kit.snapshot().expect("all three merges completed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::ordered_match_keys::service::merge_keys"];
    assert_eq!(point.calls, 3);
    assert_eq!(point.outcomes["Failed"], 2);
    assert_eq!(point.outcomes["Succeeded"], 1);
}
