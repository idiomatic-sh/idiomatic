//! The evaluator must see a row-dependent expression and preserve all bound literal identities.
use super::service;
use super::types::{AnswerScope, BoundComparison, BoundPredicate, Scalar};
use regex::bytes::Regex;
use ryo_table::table::types::CellKind;

#[test]
fn finds_a_nested_literal_without_claiming_a_plain_column() {
    let column = Scalar::Column(1.into(), 3.into(), CellKind::Symbol);
    assert!(service::matcher(&column).is_none());
    let regex = Regex::new("α+").unwrap();
    let test = Scalar::Test(
        BoundComparison::from(BoundPredicate::Regex(regex)),
        Box::new(column),
        AnswerScope::Shared,
    );
    let condition = Scalar::And(
        Box::new(Scalar::Value(CellKind::Flag, 1.into())),
        Box::new(test),
    );
    for expr in [&condition, &service::fork(&condition)] {
        let BoundPredicate::Regex(pattern) = service::matcher(expr).unwrap().as_ref() else {
            panic!("expected an actual regex")
        };
        assert!(pattern.is_match("αα".as_bytes()));
        assert!(!pattern.is_match("z".as_bytes()));
    }
}
