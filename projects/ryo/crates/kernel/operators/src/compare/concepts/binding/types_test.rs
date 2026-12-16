//! Check membership alternatives, column identity and short-circuit order.
use super::types::{FoldChain, MembershipList, PredicateChain};
use crate::compare::types::{Comparator, Function, LiteralWord, Membership, Scalar};
use ryo_table::table::types::CellKind;

#[test]
fn numeric_membership_keeps_the_subject_and_deduplicates_literal_words() {
    let expression = Scalar::from(MembershipList {
        subject: Scalar::Column(0.into(), 2.into(), CellKind::Number),
        items: [65_u64, 4, 65]
            .map(|word| Scalar::Value(CellKind::Number, word.into()))
            .into(),
        membership: Membership::Outside,
    });
    let Scalar::MemberSet(subject, CellKind::Number, set, Membership::Outside) = expression else {
        panic!("numeric alternatives form a membership set");
    };
    let Scalar::Column(source, column, CellKind::Number) = *subject else {
        panic!("the subject stays numeric");
    };
    assert_eq!((usize::from(source), u32::from(column)), (0, 2));
    assert_eq!(set.words.as_ref(), &[LiteralWord(4), LiteralWord(65)]);
}

#[test]
fn mixed_membership_preserves_the_original_subject_and_operands() {
    let expression = Scalar::from(MembershipList {
        subject: Scalar::Column(0.into(), 1.into(), CellKind::Symbol),
        items: vec![
            Scalar::Value(CellKind::Symbol, 4.into()),
            Scalar::Value(CellKind::Number, 7.into()),
        ],
        membership: Membership::Outside,
    });
    let Scalar::Member(subject, items, Membership::Outside) = expression else {
        panic!("heterogeneous operands need ordinary comparisons");
    };
    let Scalar::Column(source, column, CellKind::Symbol) = *subject else {
        panic!("the subject stays symbolic");
    };
    assert_eq!((usize::from(source), u32::from(column)), (0, 1));
    let [
        Scalar::Value(CellKind::Symbol, first),
        Scalar::Value(CellKind::Number, second),
    ] = items.as_slice()
    else {
        panic!("preserve both operands in the original order");
    };
    assert_eq!((u64::from(*first), u64::from(*second)), (4, 7));
}

fn equals(column: u32, value: u64) -> Scalar {
    Scalar::Compare(
        Comparator::Equal,
        Box::new(Scalar::Column(0.into(), column.into(), CellKind::Number)),
        Box::new(Scalar::Value(CellKind::Number, value.into())),
    )
}

#[test]
fn equalities_for_one_column_fold_without_absorbing_another_column() {
    let expression = Scalar::from(PredicateChain {
        chain: FoldChain::Disjunction,
        leaves: vec![equals(0, 7), equals(1, 6), equals(0, 4)],
    });
    let Scalar::Or(left, right) = expression else {
        panic!("two columns remain");
    };
    let Scalar::MemberSet(subject, CellKind::Number, set, Membership::Inside) = *left else {
        panic!("the first column folds at its original position");
    };
    assert!(
        matches!(*subject, Scalar::Column(_, column, CellKind::Number) if u32::from(column) == 0)
    );
    assert_eq!(set.words.as_ref(), &[LiteralWord(4), LiteralWord(7)]);
    let Scalar::Compare(Comparator::Equal, other, value) = *right else {
        panic!("a single comparison remains independent");
    };
    assert!(
        matches!(*other, Scalar::Column(_, column, CellKind::Number) if u32::from(column) == 1)
    );
    assert!(matches!(*value, Scalar::Value(CellKind::Number, word) if u64::from(word) == 6));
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
    let expression = Scalar::from(PredicateChain {
        chain: FoldChain::Disjunction,
        leaves: vec![equals(0, 7), dynamic, equals(0, 4)],
    });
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
