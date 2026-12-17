//! Verify semantic key cell ordering and symbol bounds checking.
use super::interface::OrderedMatchKeysServicePort;
use super::schema::{Key, KeyCell, KeyFields, OrderedKeyPart, SemanticKey};
use crate::operator_catalog::collections::operators::ordered_match::types::{
    OrderedKey, OrderedMatchRows, OrderedRow, SignedWord,
};
use crate::operator_catalog::errors::OperatorFault;
use instrumentation::Off;
use instrumentation::recording::Recorder;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::column_read::interface::ColumnReadServicePort as ColumnRead;
use ryo_table::table::types::{CellKind, CellWord, DirectSlice, RowNumber};

#[derive(Clone, Copy)]
struct SliceColumn<'a>(&'a [CellWord]);

impl ColumnRead for SliceColumn<'_> {
    fn at(&self, row: RowNumber) -> CellWord {
        self.0[usize::try_from(u32::from(row)).unwrap_or_default()]
    }
    fn direct_slice(&self) -> DirectSlice<'_> {
        DirectSlice::Translated
    }
}

#[test]
fn orders_symbols_lexically_and_numbers_signed() {
    let fixture_words = crate::kernel_fixture::symbols(Off);
    let mut dict = fixture_words.layer(&FrozenDictionary::default());
    let zebra = CellWord::from(u64::from(u32::from(
        fixture_words.intern(&mut dict, b"zebra".as_slice().into()),
    )));
    let alpha = CellWord::from(u64::from(u32::from(
        fixture_words.intern(&mut dict, b"alpha".as_slice().into()),
    )));
    let part = |kind, word| OrderedKeyPart::try_from(KeyCell(&dict, kind, word)).unwrap();
    assert!(part(CellKind::Symbol, alpha) < part(CellKind::Symbol, zebra));

    let neg = CellWord::from((-5_i64).cast_unsigned());
    let pos = CellWord::from(3_u64);
    assert!(part(CellKind::Number, neg) < part(CellKind::Number, pos));

    let words = [zebra, alpha];
    let columns = [SliceColumn(&words)];
    let kinds = [CellKind::Symbol];
    let first = SemanticKey::try_from(KeyFields {
        key: Key {
            columns: &columns,
            row: 0.into(),
        },
        symbols: &dict,
        kinds: &kinds,
    })
    .expect("valid symbol");
    let second = SemanticKey::try_from(KeyFields {
        key: Key {
            columns: &columns,
            row: 1.into(),
        },
        symbols: &dict,
        kinds: &kinds,
    })
    .expect("valid symbol");
    assert!(second < first);

    for mismatched in [&[][..], &[CellKind::Symbol, CellKind::Number][..]] {
        assert!(matches!(
            SemanticKey::try_from(KeyFields {
                key: Key {
                    columns: &columns,
                    row: 0.into(),
                },
                symbols: &dict,
                kinds: mismatched,
            }),
            Err(OperatorFault::ShapeMismatch)
        ));
    }

    let bad_words = [CellWord::from(999_u64)];
    assert!(matches!(
        OrderedKeyPart::try_from(KeyCell(&dict, CellKind::Symbol, bad_words[0])),
        Err(OperatorFault::ShapeMismatch)
    ));
    let bad_cols = [SliceColumn(&bad_words)];
    assert_eq!(
        SemanticKey::try_from(KeyFields {
            key: Key {
                columns: &bad_cols,
                row: 0.into(),
            },
            symbols: &dict,
            kinds: &kinds
        })
        .err(),
        Some(OperatorFault::ShapeMismatch)
    );
}

#[test]
fn merge_keys_rejects_duplicate_orders_before_emitting_from_either_input() {
    let kit = Recorder::default();
    check(&super::factory::new(kit.clone()));
    let snapshot = kit.snapshot().expect("all merges completed");
    let point = &snapshot.threads[&std::thread::current().id()].points["ryo_operators::operator_catalog::concepts::ordered_match_keys::service::merge_keys"];
    assert_eq!(point.calls, 4);
    assert_eq!(point.outcomes["Failed"], 2);
    assert_eq!(point.outcomes["Succeeded"], 2);
}

fn check(service: &impl OrderedMatchKeysServicePort) {
    let entry = |key: i64, row: u32, order| OrderedKey {
        key,
        point: OrderedRow {
            order: SignedWord(order),
            row: row.into(),
        },
    };
    let duplicate = [entry(7, 0, 2), entry(7, 1, 2)];
    let left = [entry(7, 3, 1), entry(7, 8, 2), entry(7, 2, 4)];
    let right = [entry(7, 4, 1), entry(7, 5, 3), entry(7, 9, 4)];
    assert_eq!(
        service
            .merge_keys(&duplicate, &right)
            .map(Iterator::collect::<Vec<_>>),
        Err(OperatorFault::DuplicateOrder)
    );
    assert_eq!(
        service
            .merge_keys(&left, &duplicate)
            .map(Iterator::collect::<Vec<_>>),
        Err(OperatorFault::DuplicateOrder)
    );
    assert_eq!(
        service
            .merge_keys(&left, &right)
            .map(Iterator::collect::<Vec<_>>),
        Ok(vec![
            OrderedMatchRows {
                left: 3.into(),
                right: 5.into()
            },
            OrderedMatchRows {
                left: 8.into(),
                right: 9.into()
            }
        ])
    );

    // Order numbers may restart across keys. A missing group cannot consume the next one.
    let sources = [entry(1, 6, -2), entry(2, 1, -2), entry(3, 8, -2)];
    let partners = [entry(1, 7, -1), entry(3, 4, -1)];
    assert_eq!(
        service
            .merge_keys(&sources, &partners)
            .map(Iterator::collect::<Vec<_>>),
        Ok(vec![
            OrderedMatchRows {
                left: 6.into(),
                right: 7.into()
            },
            OrderedMatchRows {
                left: 8.into(),
                right: 4.into()
            }
        ])
    );
}
