//! Preserve the short-circuit order of fallible predicates.
use super::types::FoldedPredicate;
use crate::compare::types::{Comparator, Function, Scalar};
use ryo_table::table::types::CellKind;

fn equals(column: u32, value: u64) -> Scalar {
    Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), column.into(), CellKind::Number)),
        Box::new(Scalar::Value(CellKind::Number, value.into())),
    )
}

#[test]
fn a_dynamic_pattern_between_equalities_prevents_folding() {
    let dynamic = Scalar::Call(
        Function::Matches,
        vec![
            Scalar::Column(0.into(), 1.into(), CellKind::Symbol),
            Scalar::Column(0.into(), 2.into(), CellKind::Symbol),
        ],
    );
    let FoldedPredicate(expression) = FoldedPredicate::from(Scalar::Or(
        Box::new(equals(0, 7)),
        Box::new(Scalar::Or(Box::new(dynamic), Box::new(equals(0, 4)))),
    ));
    let Scalar::Or(prefix, last) = expression else {
        panic!("the final equality must not short-circuit a pattern error");
    };
    let Scalar::Or(first, middle) = *prefix else {
        panic!("the first equality must still guard the pattern");
    };
    assert!(matches!(*middle, Scalar::Call(Function::Matches, _)));
    for (term, expected) in [(first, 7), (last, 4)] {
        let Scalar::Compare(Comparator::Equal, _, value) = *term else {
            panic!("the original equality must stay in place");
        };
        assert!(
            matches!(*value, Scalar::Value(CellKind::Number, word) if u64::from(word) == expected)
        );
    }
}
