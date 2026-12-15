//! Bounds over the original scan's word order and restricted right-hand file scopes.
use super::super::interface::OperatorsItem as _;
use super::super::ordered_match::item_test;
use super::super::ordered_match::types::Pairing;
use crate::cases::Recipe;
use crate::{
    operands::types::AsOfBound, operator_catalog::types::AsOfArguments,
    operator_catalog::types::OperatorName,
};
use ryo_table::table::types::CellKind;

#[test]
fn scenario_as_of_pairs_each_probe_with_the_latest_event_before_it() {
    let words = [(1, 0), (2, 1), (1, 2), (2, 3), (1, 4)];
    let mut actual = item_test::outcomes(
        &words,
        &words,
        CellKind::Number,
        Pairing::Nearest(AsOfBound::Before),
        None,
    )
    .expect("word scan");
    actual.sort_unstable();
    assert_eq!(actual, [(2, 0), (3, 1), (4, 2)]);
}

#[test]
fn scenario_as_of_answers_every_right_row_tied_for_nearest() {
    // The scan joins each word to all words with the same text in the file "a a b".
    let words = [(1, 0), (1, 1), (1, 2)];
    let joined = [(1, 0), (1, 0), (1, 1), (1, 1), (1, 2)];
    assert_eq!(
        item_test::outcomes(
            &words,
            &joined,
            CellKind::Number,
            Pairing::Nearest(AsOfBound::Before),
            None
        ),
        Ok(vec![(1, 0), (1, 0), (2, 1), (2, 1)])
    );
}

#[test]
fn scenario_as_of_with_bound_after_pairs_each_probe_with_the_earliest_event_after_it() {
    assert_eq!(
        item_test::outcomes(
            &[(1, 0), (1, 1)],
            &[(1, 2)],
            CellKind::Number,
            Pairing::Nearest(AsOfBound::After),
            None
        ),
        Ok(vec![(0, 2), (1, 2)])
    );
}

#[test]
fn restricted_reads_require_a_file_key_and_ignore_absent_or_excluded_file_words() {
    let probes = [(4, 2), (-1, 2)];
    let events = [(4, 1), (-1, 1)];
    let bound = Pairing::Nearest(AsOfBound::Before);
    assert_eq!(
        item_test::outcomes(&probes, &events, CellKind::Number, bound, Some(&[])),
        Ok(vec![])
    );
    assert_eq!(
        item_test::outcomes(&probes, &events, CellKind::File, bound, Some(&[])),
        Ok(vec![(2, 1)])
    );
    assert_eq!(
        item_test::outcomes(&probes, &events, CellKind::File, bound, Some(&[4.into()])),
        Ok(vec![])
    );
    let node = (4_i64 << u32::BITS) | 7;
    assert_eq!(
        item_test::outcomes(
            &[(node, 2)],
            &[(node, 1)],
            CellKind::Node,
            bound,
            Some(&[4.into()])
        ),
        Ok(vec![])
    );
    assert_eq!(
        item_test::outcomes(
            &[(node, 2)],
            &[(node, 1)],
            CellKind::Node,
            bound,
            Some(&[7.into()])
        ),
        Ok(vec![(2, 1)])
    );
}

#[test]
fn operator_contract() {
    crate::cases::check_operator(
        &crate::cases::operator_calls(),
        crate::cases::sample!(AsOf, super::factory::new),
        OperatorName::AsOf,
        &[0, 1],
        crate::cases::projected(&[("origin", CellKind::Node), ("peer", CellKind::Node)]),
        Recipe::Read,
    );
}

#[test]
fn inputs_preserve_left_and_right_even_when_reversed() {
    let arguments = AsOfArguments {
        left: 2.into(),
        right: 1.into(),
        left_on: Vec::new(),
        right_on: Vec::new(),
        left_order: "time".to_owned().into(),
        right_order: "time".to_owned().into(),
        bound: AsOfBound::Before,
        output: Vec::new(),
    };
    assert_eq!(
        super::factory::new(&arguments).inputs(),
        crate::operands::types::StepInputs(vec![2.into(), 1.into()])
    );
}
