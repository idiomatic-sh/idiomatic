//! Historical queue answers and exclusive source/reader boundaries for the ordered kernels.
use super::types::Input;
use super::types::Pairing;
use crate::operator_catalog::concepts::ordered_match_groups::interface::OrderedPairing;
use crate::test_tables::{TestTable, TestWriter};
use crate::{OperatorFault, OutputColumn, Side};
use ryo_symbols::{Dictionaries as _, DictionaryFactory};
use ryo_table::{CellKind, CellWord, ColumnName, Shape, ShapeColumn, TableWrite as _};

/// Exercise the actual two-sided join over public column readers and a separate writer.
pub(crate) fn outcomes(
    left: &[(i64, i64)],
    right: &[(i64, i64)],
    kind: CellKind,
    pairing: Pairing<'_, instrumentation::Off>,
    excluded: Option<&[CellWord]>,
) -> Result<Vec<(i64, i64)>, OperatorFault> {
    paired(
        &crate::test_worker::kernels(instrumentation::Off),
        left,
        right,
        kind,
        pairing,
        excluded,
    )
}

/// Exercise the same fixture with a selected pairing owner.
fn paired(
    owner: &impl OrderedPairing,
    left: &[(i64, i64)],
    right: &[(i64, i64)],
    kind: CellKind,
    pairing: Pairing<'_, instrumentation::Off>,
    excluded: Option<&[CellWord]>,
) -> Result<Vec<(i64, i64)>, OperatorFault> {
    let key_name: ColumnName = "key".to_owned().into();
    let order_name: ColumnName = "order".to_owned().into();
    let shape: Shape = vec![
        ShapeColumn {
            name: key_name.clone(),
            kind,
        },
        ShapeColumn {
            name: order_name.clone(),
            kind: CellKind::Number,
        },
    ]
    .into();
    let materialize = |pairs: &[(i64, i64)]| {
        let words: Vec<_> = pairs
            .iter()
            .map(|&(key, order)| [key.cast_unsigned(), order.cast_unsigned()])
            .collect();
        TestTable::from_rows(
            &shape,
            &words.iter().map(<[u64; 2]>::as_slice).collect::<Vec<_>>(),
        )
    };
    let left_rows = materialize(left);
    let right_rows = materialize(right);
    let left_read = left_rows.reader();
    let right_read = right_rows.reader();
    let keys = std::slice::from_ref(&key_name);
    let left_input = Input {
        rows: &left_read,
        shape: &shape,
        keys,
        order: &order_name,
    };
    let right_input = Input {
        rows: &right_read,
        shape: &shape,
        keys,
        order: &order_name,
    };
    let output =
        [(Side::Left, "opened"), (Side::Right, "closed")].map(|(side, name)| OutputColumn {
            name: name.to_owned().into(),
            side,
            column: order_name.clone(),
        });
    let out_shape: Shape = output
        .iter()
        .map(|col| ShapeColumn {
            name: col.name.clone(),
            kind: CellKind::Number,
        })
        .collect::<Vec<_>>()
        .into();
    let mut writer = TestWriter::new(&out_shape);
    owner.pair_rows(
        &left_input,
        &right_input,
        &output,
        pairing,
        excluded,
        &mut writer,
    )?;
    writer
        .finish()
        .rows_as_words()
        .iter()
        .map(|row| match row.as_slice() {
            [first, second] => Ok((first.cast_signed(), second.cast_signed())),
            _ => Err(OperatorFault::ShapeMismatch),
        })
        .collect()
}

#[test]
fn ordered_match_succeeds() {
    signed_orders();
    grouped_orders();
}

fn signed_orders() {
    let dictionary = DictionaryFactory::new(instrumentation::Off)
        .layer(&ryo_symbols::FrozenDictionary::default());

    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "signed_self_match_pairs_every_nonmaximum_with_its_successor",
        &Ok([(-9, -3), (-3, -1), (-7, 0)].to_vec()),
        &outcomes(
            &[(2, 0), (1, -1), (1, -9), (2, -7), (1, -3)],
            &[(2, 0), (1, -1), (1, -9), (2, -7), (1, -3)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "adjacent_large_integer_orders_remain_distinct",
        &Ok([
            (9_007_199_254_740_992, 9_007_199_254_740_993),
            (9_007_199_254_740_993, 9_007_199_254_740_994),
        ]
        .to_vec()),
        &outcomes(
            &[(1, 9_007_199_254_740_992), (1, 9_007_199_254_740_993)],
            &[(1, 9_007_199_254_740_993), (1, 9_007_199_254_740_994)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "full_signed_integer_order_domain",
        &Ok([(i64::MIN, i64::MAX)].to_vec()),
        &outcomes(
            &[(1, i64::MIN)],
            &[(1, i64::MAX)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "two_requests_two_replies",
        &Ok([(2, 4), (3, 5)].to_vec()),
        &outcomes(
            &[(1, 2), (1, 3)],
            &[(1, 4), (1, 5)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "reply_before_request_is_unmatched",
        &Ok([(2, 3)].to_vec()),
        &outcomes(
            &[(1, 2)],
            &[(1, 1), (1, 3)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "extra_reply_does_not_consume_future_request",
        &Ok([(2, 3), (6, 7)].to_vec()),
        &outcomes(
            &[(1, 2), (1, 6)],
            &[(1, 3), (1, 4), (1, 7)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
}

fn grouped_orders() {
    let dictionary = DictionaryFactory::new(instrumentation::Off)
        .layer(&ryo_symbols::FrozenDictionary::default());
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "input_permutation_has_no_effect",
        &Ok([(2, 4), (3, 5)].to_vec()),
        &outcomes(
            &[(1, 3), (1, 2)],
            &[(1, 5), (1, 4)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "key_groups_are_independent",
        &Ok([(2, 3), (1, 4)].to_vec()),
        &outcomes(
            &[(2, 1), (1, 2)],
            &[(1, 3), (2, 4)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "equal_orders_do_not_match",
        &Ok([(2, 3)].to_vec()),
        &outcomes(
            &[(1, 2)],
            &[(1, 2), (1, 3)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "unmatched_request_has_no_row",
        &Ok([].to_vec()),
        &outcomes(
            &[(1, 9)],
            &[(1, 2)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "empty_inputs",
        &Ok([].to_vec()),
        &outcomes(
            &[],
            &[],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "same_order_in_distinct_groups_valid",
        &Ok([(2, 3), (2, 3)].to_vec()),
        &outcomes(
            &[(1, 2), (2, 2)],
            &[(1, 3), (2, 3)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
}

#[test]
fn ordered_match_refuses() {
    let dictionary = DictionaryFactory::new(instrumentation::Off)
        .layer(&ryo_symbols::FrozenDictionary::default());

    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "duplicate_left_order_refused",
        &Err(OperatorFault::DuplicateOrder),
        &outcomes(
            &[(1, 2), (1, 2)],
            &[(1, 3), (1, 4)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
    crate::cases::check(
        "crates/ryo/crates/execution/src/inbound/use_cases/execution/use_case_test/ordered_match/test.rs",
        "duplicate_unmatched_right_group_refused",
        &Err(OperatorFault::DuplicateOrder),
        &outcomes(
            &[],
            &[(2, 3), (2, 3)],
            CellKind::Number,
            Pairing::Consume(&dictionary),
            None,
        ),
    );
}

const DERIVED_ORDER: &str = "crates/ryo/crates/derived/src/domain/ordered/service_test.rs";

/// Materialize the distinct left/right ordinal layouts that the archived lowering recorded.
fn distinct_ordinals(
    left_rows: &[&[u64]],
    order_kind: CellKind,
    project_order: bool,
) -> Result<Vec<Vec<u64>>, OperatorFault> {
    let columns = |fields: &[(&str, CellKind)]| {
        Shape::from(
            fields
                .iter()
                .map(|(name, kind)| ShapeColumn {
                    name: (*name).to_owned().into(),
                    kind: *kind,
                })
                .collect::<Vec<_>>(),
        )
    };
    let left = columns(&[
        ("left_key", CellKind::Number),
        ("left_order", order_kind),
        ("input_row", CellKind::Number),
    ]);
    let right = columns(&[
        ("other", CellKind::Number),
        ("unused", CellKind::Number),
        ("right_key", CellKind::Number),
        ("right_order", CellKind::Number),
    ]);
    let lhs = TestTable::from_rows(&left, left_rows);
    let rhs = TestTable::from_rows(&right, &[&[99, 98, 1, 10], &[99, 98, 1, 11]]);
    let left_key: ColumnName = "left_key".to_owned().into();
    let right_key: ColumnName = "right_key".to_owned().into();
    let left_order: ColumnName = "left_order".to_owned().into();
    let right_order: ColumnName = "right_order".to_owned().into();
    let output_name: ColumnName = "observed".to_owned().into();
    let picked = OutputColumn {
        name: output_name.clone(),
        side: Side::Left,
        column: if project_order {
            left_order.clone()
        } else {
            "input_row".to_owned().into()
        },
    };
    let mut writer = TestWriter::new(&columns(&[(output_name.as_ref(), CellKind::Number)]));
    let dictionary = DictionaryFactory::new(instrumentation::Off)
        .layer(&ryo_symbols::FrozenDictionary::default());
    crate::test_worker::kernels(instrumentation::Off).pair_rows(
        &Input {
            rows: &lhs.reader(),
            shape: &left,
            keys: std::slice::from_ref(&left_key),
            order: &left_order,
        },
        &Input {
            rows: &rhs.reader(),
            shape: &right,
            keys: std::slice::from_ref(&right_key),
            order: &right_order,
        },
        &[picked],
        Pairing::Consume(&dictionary),
        None,
        &mut writer,
    )?;
    Ok(writer.finish().rows_as_words())
}

#[test]
fn domain_ordered_service_test_succeeds() {
    crate::cases::check(
        DERIVED_ORDER,
        "each_side_sorts_by_key_then_order",
        &Ok(vec![vec![1], vec![0]]),
        &distinct_ordinals(&[&[1, 9, 0], &[1, 3, 1]], CellKind::Number, false),
    );
}

#[test]
fn domain_ordered_service_test_refuses() {
    crate::cases::check(
        DERIVED_ORDER,
        "two_rows_with_one_key_and_one_order_are_refused",
        &Err(OperatorFault::DuplicateOrder),
        &distinct_ordinals(&[&[1, 3, 0], &[1, 3, 1]], CellKind::Number, false),
    );
    crate::cases::check(
        DERIVED_ORDER,
        "an_order_column_that_is_not_a_number_is_refused",
        &Err(OperatorFault::ShapeMismatch),
        &distinct_ordinals(&[&[1, 3, 0]], CellKind::Flag, false),
    );
}

#[test]
fn domain_ordered_match_service_test_succeeds() {
    crate::cases::check(
        "crates/ryo/crates/operators/src/domain/ordered_match/service_test.rs",
        "an_ordered_match_keeps_both_sides",
        &Ok(vec![vec![3], vec![9]]),
        &distinct_ordinals(&[&[1, 9, 0], &[1, 3, 1]], CellKind::Number, true),
    );
}

mod dispatch;
#[test]
fn domain_physical_plan_collections_kernels_ordered_match_item_test_succeeds()
-> Result<(), OperatorFault> {
    dispatch::test::check()
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &super::item::OrderedMatch,
        crate::OperatorName::OrderedMatch,
        &[0, 1],
        crate::cases::projected(&[("origin", CellKind::Node), ("peer", CellKind::Node)]),
        crate::cases::Recipe::Read,
    );
}

/// Record the merge inputs while delegating comparisons to the worker chosen by the test.
struct ObservedMerge<Worker> {
    worker: Worker,
    lengths: std::cell::Cell<(usize, usize)>,
    kinds: std::cell::RefCell<Vec<CellKind>>,
}
use super::types::OrderedKey;
use crate::operator_catalog::concepts::observation::interface::OperationInstruments;
use crate::operator_catalog::concepts::ordered_match_keys::interface::OrderedMerge;
impl<Worker: OperationInstruments> OperationInstruments for ObservedMerge<Worker> {
    type Kit = Worker::Kit;
    fn operation_observer(&self) -> &Self::Kit {
        self.worker.operation_observer()
    }
}
use crate::operator_catalog::concepts::semantic_ordering::interface::{
    KeyOrdering, SemanticOrdering,
};
impl<Worker: SemanticOrdering> SemanticOrdering for ObservedMerge<Worker> {
    fn bind_ordering<'a>(
        &self,
        symbols: &'a impl ryo_symbols::Lookup,
        kinds: &'a [CellKind],
    ) -> impl KeyOrdering + 'a {
        self.kinds.borrow_mut().extend_from_slice(kinds);
        self.worker.bind_ordering(symbols, kinds)
    }
}
impl<Worker: OrderedMerge> OrderedMerge for ObservedMerge<Worker> {
    fn merge_keys<K>(
        &self,
        left: &[OrderedKey<K>],
        right: &[OrderedKey<K>],
        emit: impl FnMut(ryo_table::RowNumber, ryo_table::RowNumber),
    ) -> Result<(), OperatorFault>
    where
        K: Ord,
    {
        self.lengths.set((left.len(), right.len()));
        self.worker.merge_keys(left, right, emit)
    }
}
#[test]
fn pairing_uses_the_selected_merge_with_both_ordered_inputs() {
    let kit = instrumentation::recording::Recorder::default();
    let owner = ObservedMerge {
        worker: crate::test_worker::kernels(kit),
        lengths: std::cell::Cell::new((0, 0)),
        kinds: std::cell::RefCell::new(Vec::new()),
    };
    let words = DictionaryFactory::new(instrumentation::Off)
        .layer(&ryo_symbols::FrozenDictionary::default());
    let pairs = paired(
        &owner,
        &[(4, 8), (4, 2)],
        &[(4, 10), (4, 1), (4, 7)],
        CellKind::Number,
        Pairing::Consume(&words),
        None,
    )
    .expect("matched numbers");
    assert_eq!(pairs, [(2, 7), (8, 10)]);
    assert_eq!(owner.lengths.get(), (2, 3));
    assert_eq!(owner.kinds.into_inner(), [CellKind::Number]);
}
