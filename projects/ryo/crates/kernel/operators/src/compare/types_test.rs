//! Verify expression storage, text round trips and membership conversion.
use super::types::{
    AliasName, Comparator, FoldChain, Function, LiteralWord, Membership, MembershipList,
    PlanExpression, PlanNumber, PredicateChain, RegexReason, Scalar, SharedExpression,
};
use crate::compare::types::BuiltScalar;
use ryo_table::table::types::CellKind;

#[test]
fn alias_retains_its_non_ascii_bytes_and_expression_clones_share_the_backing() {
    let original = String::from("δ");
    let name = AliasName::from(original.clone());
    assert_eq!(name.as_ref(), original);
    assert_eq!(String::from(name), original);
    let expr = PlanExpression::Number(PlanNumber::Whole(7.into()));
    let shared = SharedExpression::from(expr.clone());
    let second = shared.clone();
    assert_eq!(second.as_ref(), &expr);
    assert!(std::ptr::eq(shared.as_ref(), second.as_ref()));
}

#[test]
fn round_trips_regex_reason() {
    let reason = RegexReason::from(String::from("bad"));
    assert_eq!(reason.as_ref(), "bad");
    assert_eq!(String::from(reason), "bad");
}

#[test]
fn numeric_membership_keeps_the_subject_and_deduplicates_literal_words() {
    let expression = BuiltScalar::from(MembershipList {
        subject: Scalar::Column(0.into(), 2.into(), CellKind::Number),
        items: [65_u64, 4, 65]
            .map(|word| Scalar::Value(CellKind::Number, word.into()))
            .into(),
        membership: Membership::Outside,
    })
    .0;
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
    let expression = BuiltScalar::from(MembershipList {
        subject: Scalar::Column(0.into(), 1.into(), CellKind::Symbol),
        items: vec![
            Scalar::Value(CellKind::Symbol, 4.into()),
            Scalar::Value(CellKind::Number, 7.into()),
        ],
        membership: Membership::Outside,
    })
    .0;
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
    let expression = BuiltScalar::from(PredicateChain {
        chain: FoldChain::Disjunction,
        leaves: vec![equals(0, 7), equals(1, 6), equals(0, 4)],
    })
    .0;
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
fn disjunction_folds_across_pure_calls_but_preserves_dynamic_regex_order() {
    let fold = |function| {
        let arguments =
            [1, 2].map(|column| Scalar::Column(0.into(), column.into(), CellKind::Symbol));
        BuiltScalar::from(PredicateChain {
            chain: FoldChain::Disjunction,
            leaves: vec![
                equals(0, 7),
                Scalar::Call(function, arguments.into()),
                equals(0, 4),
            ],
        })
        .0
    };
    let Scalar::Or(left, right) = fold(Function::EndsWith) else {
        panic!("expected the folded alternatives and the suffix test");
    };
    let Scalar::MemberSet(_, CellKind::Number, set, Membership::Inside) = *left else {
        panic!("the pure call permits folding");
    };
    assert_eq!(
        set.as_ref()
            .iter()
            .copied()
            .map(u64::from)
            .collect::<Vec<_>>(),
        [4, 7]
    );
    assert!(matches!(*right, Scalar::Call(Function::EndsWith, _)));

    let Scalar::Or(prefix, last) = fold(Function::Matches) else {
        panic!("expected the original disjunction");
    };
    assert!(
        matches!(*prefix, Scalar::Or(_, call) if matches!(*call, Scalar::Call(Function::Matches, _)))
    );
    assert!(matches!(*last, Scalar::Compare(..)));
}

#[test]
fn inequalities_on_one_column_require_a_present_value_outside_the_set() {
    let leaves = [12_u64, 5]
        .into_iter()
        .map(|word| {
            Scalar::Compare(
                Comparator::NotEqual,
                Box::new(Scalar::Column(1.into(), 3.into(), CellKind::Number)),
                Box::new(Scalar::Value(CellKind::Number, word.into())),
            )
        })
        .collect();
    let expression = BuiltScalar::from(PredicateChain {
        chain: FoldChain::Conjunction,
        leaves,
    })
    .0;
    let Scalar::MemberSet(subject, CellKind::Number, set, Membership::OutsidePresent) = expression
    else {
        panic!("a missing value must not satisfy either inequality");
    };
    let Scalar::Column(source, column, CellKind::Number) = *subject else {
        panic!("the subject stays numeric");
    };
    assert_eq!((usize::from(source), u32::from(column)), (1, 3));
    assert_eq!(set.words.as_ref(), &[LiteralWord(5), LiteralWord(12)]);
}

#[test]
fn empty_disjunction_is_false_and_empty_conjunction_is_true() {
    for (chain, expected) in [(FoldChain::Disjunction, 0), (FoldChain::Conjunction, 1)] {
        let expression = BuiltScalar::from(PredicateChain {
            chain,
            leaves: Vec::new(),
        })
        .0;
        let Scalar::Value(CellKind::Flag, word) = expression else {
            panic!("an empty chain has a constant truth value");
        };
        assert_eq!(u64::from(word), expected);
    }
}
