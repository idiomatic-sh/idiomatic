//! The evaluator must see a row-dependent expression and preserve all bound literal identities.
use super::types::{AnswerScope, BoundComparison, BoundPredicate, Scalar};
use crate::compare::schema::WorkerFork;
use crate::compare::types::BuiltScalar;
use regex::bytes::Regex;
use ryo_table::table::types::CellKind;

#[test]
fn finds_a_nested_literal_without_claiming_a_plain_column() {
    let column = Scalar::Column(1.into(), 3.into(), CellKind::Symbol);
    assert!(Option::<&BoundComparison>::from(&column).is_none());
    let regex = Regex::new("α+").unwrap();
    let test = Scalar::Test(
        BoundComparison(BoundPredicate::Regex(regex)),
        Box::new(column),
        AnswerScope::Shared,
    );
    let condition = Scalar::And(
        Box::new(Scalar::Value(CellKind::Flag, 1.into())),
        Box::new(test),
    );
    for expr in [&condition, &BuiltScalar::from(WorkerFork(&condition)).0] {
        let BoundPredicate::Regex(pattern) = &Option::<&BoundComparison>::from(expr).unwrap().0
        else {
            panic!("expected an actual regex")
        };
        assert!(pattern.is_match("αα".as_bytes()));
        assert!(!pattern.is_match("z".as_bytes()));
    }
}
