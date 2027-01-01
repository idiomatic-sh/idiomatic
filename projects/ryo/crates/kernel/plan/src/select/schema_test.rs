//! Unit tests for `select::schema` leaf modifier conversion contracts.

use super::types::{
    CountBound, CountInput, CountPred, EmitValue, Expr, IntInput, Kinds, MatchKeySide, NodeVar,
    PropRef, RuleScope, TextInput, ValueMod,
};
use crate::query_builder::types::KindSelection;
use ryo_relations::table::types::Count;

#[test]
fn select_schema_from_conversions_preserve_exact_semantics() {
    assert_eq!(
        Kinds::from("ident").selection,
        KindSelection::Only(vec!["ident".into()])
    );
    assert_eq!(
        ValueMod::<TextInput>::from("abc"),
        ValueMod::Exact(TextInput(String::from("abc")))
    );
    assert_eq!(
        ValueMod::<TextInput>::from(ValueMod::not_("abc")),
        ValueMod::Not(TextInput(String::from("abc")))
    );
    assert_eq!(
        ValueMod::<IntInput>::from(7_i64),
        ValueMod::Exact(IntInput(7_i64))
    );
    let prop = PropRef::text(NodeVar::root());
    assert_eq!(ValueMod::from(prop), ValueMod::Exact(prop));
    assert_eq!(MatchKeySide::from(prop), MatchKeySide::Prop(prop));
    let expr = Expr::text("k");
    assert_eq!(
        MatchKeySide::from(expr.clone()),
        MatchKeySide::Expr(expr.clone())
    );
    assert_eq!(EmitValue::from(prop), EmitValue::Prop(prop));
    assert_eq!(EmitValue::from(expr.clone()), EmitValue::Expr(expr));
    assert_eq!(CountBound::from(0_usize), CountBound::Zero);
    assert_eq!(
        CountBound::from(3_usize),
        CountBound::Exact(CountInput(3_usize))
    );
    assert_eq!(CountPred::from(2_usize), CountPred::Eq(CountInput(2_usize)));
    assert_eq!(
        RuleScope::Ordinal(Count::ZERO),
        RuleScope::Ordinal(Count(0_usize))
    );
}
