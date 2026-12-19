//! A witness retains both its register and the requested polarity.
use super::types::NodeCheck;
use super::types::{CheckPolarity, ExistentialCheck, FieldCondition, FieldConstraint, PrefixReg};
use crate::compare::types::LiteralWord;
use ryo_tree::tree_read::types::Presence;

#[test]
fn witness_projection_preserves_the_register_and_each_polarity() {
    for polarity in [CheckPolarity::Exists, CheckPolarity::NotExists] {
        let check = ExistentialCheck {
            host: PrefixReg(1),
            polarity,
            host_cond: NodeCheck::default(),
            steps: Box::new([]),
        };
        assert_eq!(
            <(PrefixReg, CheckPolarity)>::from(&check),
            (PrefixReg(1), polarity)
        );
    }
}

#[test]
fn field_intersection_and_union_include_the_absent_field() {
    let except_first = FieldCondition::Negative {
        words: Box::new([LiteralWord(1)]),
        matches_empty: Presence::Present,
    };
    let except_second = FieldCondition::Negative {
        words: Box::new([LiteralWord(2)]),
        matches_empty: Presence::Absent,
    };
    let both = except_first.clone() & except_second.clone();
    let either = except_first.clone() | except_second;
    assert_eq!(
        both,
        FieldCondition::Negative {
            words: Box::new([LiteralWord(1), LiteralWord(2)]),
            matches_empty: Presence::Absent
        }
    );
    assert_eq!(either, FieldCondition::default());
    assert_eq!(FieldConstraint::from(&either), FieldConstraint::Always);
    assert_eq!(FieldConstraint::from(&both), FieldConstraint::Conditional);
    assert_eq!(FieldConstraint::from(&!either), FieldConstraint::Never);
    let only_first = !except_first.clone();
    assert_eq!(
        only_first,
        FieldCondition::Positive {
            words: Box::new([LiteralWord(1)]),
            matches_empty: Presence::Absent
        }
    );
    assert_eq!(
        only_first.clone() & except_first.clone(),
        !FieldCondition::default()
    );
    assert_eq!(!only_first, except_first);
}

#[test]
fn absent_only_and_any_named_field_still_require_an_inspection() {
    let absent = FieldCondition::Positive {
        words: Box::new([]),
        matches_empty: Presence::Present,
    };
    assert_eq!(FieldConstraint::from(&absent), FieldConstraint::Conditional);
    assert_eq!(
        FieldConstraint::from(&!absent),
        FieldConstraint::Conditional
    );
}
