//! Verify semantic key cell ordering and symbol bounds checking.
use super::interface::{KeyOrdering as _, SemanticOrdering as _};
use crate::operator_catalog::concepts::ordered_match_keys::schema::Key;
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::{Dictionaries as _, DictionaryFactory};
use ryo_symbols::{FrozenDictionary, Intern as _};
use ryo_table::{CellKind, CellWord, ColumnRead, RowNumber};

#[derive(Clone, Copy)]
struct SliceColumn<'a>(&'a [CellWord]);

impl ColumnRead for SliceColumn<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).expect("test row fits")]
    }
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
    }
}

#[test]
fn orders_symbols_lexically_and_numbers_signed() {
    let mut dict = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let zebra = CellWord::from(u64::from(u32::from(
        dict.intern(b"zebra".as_slice().into()),
    )));
    let alpha = CellWord::from(u64::from(u32::from(
        dict.intern(b"alpha".as_slice().into()),
    )));
    let owner = crate::test_worker::kernels(instrumentation::Off);
    let kinds = [CellKind::Symbol];
    let order = owner.bind_ordering(&dict, &kinds);
    assert!(order.part(CellKind::Symbol, alpha) < order.part(CellKind::Symbol, zebra));

    let neg = CellWord::from((-5_i64).cast_unsigned());
    let pos = CellWord::from(3_u64);
    let numeric = owner.bind_ordering(&dict, &[CellKind::Number]);
    assert!(numeric.part(CellKind::Number, neg) < numeric.part(CellKind::Number, pos));

    let words = [zebra, alpha];
    let columns = [SliceColumn(&words)];
    let first = order
        .checked_semantic_key(Key {
            columns: &columns,
            row: 0.into(),
        })
        .expect("valid symbol");
    let second = order
        .checked_semantic_key(Key {
            columns: &columns,
            row: 1.into(),
        })
        .expect("valid symbol");
    assert!(second < first);

    let bad_words = [CellWord::from(999_u64)];
    let bad_cols = [SliceColumn(&bad_words)];
    assert_eq!(
        order
            .checked_semantic_key(Key {
                columns: &bad_cols,
                row: 0.into(),
            })
            .err(),
        Some(OperatorFault::ShapeMismatch)
    );
}

#[test]
fn semantic_keys_reject_missing_and_surplus_kinds_before_reading_cells() {
    let dict = DictionaryFactory::new(instrumentation::Off).layer(&FrozenDictionary::default());
    let owner = crate::test_worker::kernels(instrumentation::Off);
    let columns = [SliceColumn(&[])];
    for kinds in [&[][..], &[CellKind::Symbol, CellKind::Number][..]] {
        let order = owner.bind_ordering(&dict, kinds);
        assert!(matches!(
            order.checked_semantic_key(Key {
                columns: &columns,
                row: 0.into()
            },),
            Err(OperatorFault::ShapeMismatch)
        ));
    }
}
