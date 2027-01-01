//! Unit tests for `BranchServicePort`, `Branch`, and `WrapperStep`.

use super::factory;
use super::interface::BranchServicePort;
use crate::query_builder::types::{BranchCount, ContextAxis, ContextPath, NodeTest, WrapperField};
use crate::select::types::{
    Branch, BranchRootKey, Expr, NodeVar, Property, Selector, SyntaxFact, ValueMod, WrapperStep,
};
use instrumentation::Off;

/// Shared contract checker exercising `BranchServicePort::graft`.
fn check(svc: &impl BranchServicePort) {
    let owner = NodeVar::of(1_usize);
    let sib = NodeVar::of(2_usize);

    let wrapped = Branch::field("value", Selector::ast("ident"))
        .with_through_any([
            WrapperStep::kind("paren").text("(").op_in(["("]),
            WrapperStep::field("cast", "inner")
                .text_in(["as", "into"])
                .tag(["cast_tag"]),
        ])
        .text("alpha")
        .text_in(["alpha", "beta"])
        .text_not_in(["gamma"])
        .starts_with(ValueMod::not_("_"))
        .ends_with("a")
        .matches("^a")
        .capture("^(a)")
        .line_num(3_usize)
        .line_head()
        .tag(["t1"])
        .op("==")
        .op_in(["=="])
        .exclude_op(["!="])
        .fact_text(SyntaxFact::StaticName, ValueMod::not_("bad"))
        .fact_in(SyntaxFact::StaticName, ["ok"])
        .fact_not_in(SyntaxFact::StaticName, ["no"])
        .fact_num(SyntaxFact::NumericValue, ValueMod::gt(0_i64))
        .fact_matches(SyntaxFact::StringDecoded, ValueMod::not_("^tmp"))
        .check(Expr::text_of(owner).eq(Expr::text("x")));

    assert_eq!(wrapped.root_axis, ContextAxis::Field("value".into()));
    let ContextPath::ThroughAny(branches) = &wrapped.root_path else {
        panic!("expected ThroughAny path");
    };
    assert_eq!(branches.len(), 2_usize);
    assert_eq!(branches[0].wrapper_field, WrapperField::Any);
    assert!(matches!(branches[0].wrapper_tests[0], NodeTest::Text(_)));
    assert_eq!(
        branches[1].wrapper_field,
        WrapperField::Field("inner".into())
    );

    let keyed = Branch::after_matching(owner, sib, Property::Text, Selector::ast("ident"))
        .with_outside(["fn_def"])
        .key_by(owner, sib, Property::Text);
    assert!(matches!(keyed.root_key, BranchRootKey::Explicit { .. }));
    assert!(matches!(keyed.root_path, ContextPath::Outside(_)));

    let grafted = svc.graft(Selector::ast("block"), wrapped, BranchCount::Exists);
    assert_eq!(grafted.arena.edges.len(), 1_usize);
    let counted = svc.graft(
        Selector::ast("block"),
        Branch::contains_outside(["fn_def"], Selector::ast("ident")),
        BranchCount::MoreThan(1_usize.into()),
    );
    assert_eq!(
        counted.arena.edges[0].seal,
        BranchCount::MoreThan(1_usize.into())
    );

    let axes = [
        Branch::child(Selector::any()).root_axis,
        Branch::contains(Selector::any()).root_axis,
        Branch::parent(Selector::any()).root_axis,
        Branch::nearest(Selector::any()).root_axis,
        Branch::ancestor(Selector::any()).root_axis,
        Branch::after(Selector::any()).root_axis,
        Branch::before(Selector::any()).root_axis,
        Branch::prev(Selector::any()).root_axis,
        Branch::next(Selector::any()).root_axis,
        Branch::prior(Selector::any()).root_axis,
        Branch::leading(Selector::any()).root_axis,
        Branch::declaration(Selector::any()).root_axis,
        Branch::shadowed(Selector::any()).root_axis,
    ];
    assert_eq!(axes.len(), 13_usize);
}

#[test]
fn branch_graft_and_fluent_starters_build_expected_edges() {
    let svc = factory::new(Off);
    check(&svc);
}
