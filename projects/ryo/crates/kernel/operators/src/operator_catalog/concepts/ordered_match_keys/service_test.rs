//! Verify semantic key cell ordering and symbol bounds checking.
use super::schema::Key;
use super::service::{checked_semantic_key, part};
use crate::operator_catalog::errors::OperatorFault;
use ryo_symbols::{FrozenDictionary, Intern as _, intern::service::layer};
use ryo_table::{CellKind, CellWord, ColumnRead, RowNumber};

#[derive(Clone, Copy)]
struct SliceColumn<'a>(&'a [CellWord]);

impl ColumnRead for SliceColumn<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).unwrap_or_default()]
    }
    fn direct_slice(&self) -> ryo_table::DirectSlice<'_> {
        ryo_table::DirectSlice::Translated
    }
}

#[test]
fn orders_symbols_lexically_and_numbers_signed() {
    let mut dict = layer(&FrozenDictionary::default());
    let zebra = CellWord::from(u64::from(u32::from(
        dict.intern(b"zebra".as_slice().into()),
    )));
    let alpha = CellWord::from(u64::from(u32::from(
        dict.intern(b"alpha".as_slice().into()),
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
