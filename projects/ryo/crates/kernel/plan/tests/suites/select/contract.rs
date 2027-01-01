//! Public contract proof for `ryo_plan::select::factory::new` and `SelectServicePort`.

use instrumentation::Off;
use ryo_plan::query_builder::schema::{ComparePredSpec, CompareValueExpr, MatchQueryStage};
use ryo_plan::query_builder::types::FactComparison;
use ryo_plan::select::concepts::lower;
use ryo_plan::select::errors::ArenaLowerError;
use ryo_plan::select::factory;
use ryo_plan::select::interface::SelectServicePort as _;
use ryo_plan::select::types::{
    Arm, BoundBranch, BoundSelector, Branch, BranchRootKey, CountBound, CountPred, CountSelector,
    CrossSelector, DistinctBy, EmitField, EmitTarget, EmitValue, FlowOp, KeyPair, Kinds, MatchKey,
    MatchKeySide, NodeVar, PropRef, Property, Query, RuleScope, Selector, Stage, StepKey,
    SyntaxFact, ValueMod, VarBinding,
};
use ryo_relations::table::types::Count;

#[test]
fn select_contract() {
    let svc = factory::new(lower::factory::new(Off), Off);
    let _kinds = (
        Kinds::any_of(["a"]),
        Kinds::not_("b"),
        Kinds::not_any(["c"]),
        Kinds::wildcard(),
        Kinds::one("a"),
    );
    let _mods = (
        ValueMod::exact(1_usize),
        ValueMod::not_(1_usize),
        ValueMod::gt(1_usize),
        ValueMod::ge(1_usize),
        ValueMod::lt(1_usize),
        ValueMod::le(1_usize),
    );
    let _bounds = (
        CountBound::zero(),
        CountBound::at_least_one(),
        CountBound::exact(2_usize),
        CountBound::more_than(2_usize),
        CountBound::from(0_usize),
        CountBound::from(2_usize),
    );
    let _counts = (
        CountPred::eq(1_usize),
        CountPred::not_(1_usize),
        CountPred::gt(1_usize),
        CountPred::ge(1_usize),
        CountPred::lt(1_usize),
        CountPred::le(1_usize),
    );
    let _types_touch = (
        FlowOp::Equal,
        SyntaxFact::StaticName,
        StepKey::Auto,
        Option::<EmitField>::None,
        Option::<BoundSelector>::None,
        Option::<BoundBranch>::None,
        Option::<Branch>::None,
        BranchRootKey::Auto,
        DistinctBy::all_rows(),
        Option::<KeyPair>::None,
        Option::<EmitValue>::None,
        Option::<Arm>::None,
        Stage::Ast,
        VarBinding::Unbound,
        EmitTarget::First,
        RuleScope::Ordinal(Count::ZERO),
        Option::<ArenaLowerError>::None,
        MatchKeySide::prop(PropRef::text(NodeVar::root())),
    );

    let single = svc
        .lower(Query::unless(
            Query::of(Selector::ast("ident")),
            Selector::ast("comment"),
        ))
        .expect("lower single with exclusion");
    let MatchQueryStage::Present(spec) = single.match_query else {
        panic!("expected Present match_query");
    };
    assert_eq!(spec.arms.len(), 2_usize);

    let sel_multi = svc.lower(Selector::ast("ident")).expect("lower selector");
    assert_eq!(sel_multi.extracts.len(), 0_usize);

    let key = PropRef::text(NodeVar::root());
    let grouped = svc
        .lower_rule(
            CountSelector::count_by(Selector::ast("export"), key, CountPred::gt(1_usize)),
            Count(1_usize),
        )
        .expect("lower count_by");
    assert_eq!(grouped.extracts.len(), 1_usize);

    let matched = svc
        .lower_rule(
            CrossSelector::matching(
                Selector::ast("export"),
                Selector::ast("import"),
                MatchKey::pair(key, key),
            ),
            Count(2_usize),
        )
        .expect("lower matching");
    assert_eq!(matched.extracts.len(), 2_usize);
    let _same = MatchKey::same_prop(Property::Text);
    let _sides = MatchKey::sides(MatchKeySide::prop(key), MatchKeySide::prop(key));
    let _emit_first = Selector::ast("item").emit_first();
    let _child_branch = Branch::child(Selector::any());
    let _empty_err = svc.lower(CrossSelector::matching(
        Selector::ast("export"),
        Selector::ast("import"),
        MatchKey::many([]),
    ));
    assert_eq!(_empty_err, Err(ArenaLowerError::EmptyJoinKeys));

    assert_eq!(
        svc.lower(
            Selector::glob("**/rules/*/")
                .forbid_executable()
                .require_readable()
                .module_glob("pkg/**")
                .has_file("rule.cfg"),
        ),
        Err(ArenaLowerError::InvalidStagePredicate)
    );

    let dir_multi = svc
        .lower(
            Selector::glob("**/rules/*/")
                .path_glob("**/packs/*/")
                .path_matches("^[a-z]")
                .path_excludes("tmp")
                .path_prefix("packs/")
                .path_suffix(".cfg")
                .exclude("vendor/**")
                .has_file("rule.cfg")
                .no_file("cases.cfg"),
        )
        .expect("lower directory companion query");
    assert_eq!(dir_multi.compares.len(), 1_usize);
    assert!(matches!(dir_multi.match_query, MatchQueryStage::Absent));
    let mut lowered_ops = Vec::new();
    let mut saw_glob_set = false;
    let mut walk = vec![&dir_multi.compares[0].compare_predicate];
    while let Some(pred) = walk.pop() {
        match pred {
            ComparePredSpec::And(lhs, rhs) => {
                walk.push(lhs);
                walk.push(rhs);
            }
            ComparePredSpec::Compare {
                comparison, right, ..
            } => {
                lowered_ops.push(*comparison);
                if matches!(right, CompareValueExpr::TextSet(set) if set.len() == 2_usize) {
                    saw_glob_set = true;
                }
            }
            ComparePredSpec::NotExists { .. } => {}
            other @ (ComparePredSpec::True
            | ComparePredSpec::Or(..)
            | ComparePredSpec::Exists { .. }
            | ComparePredSpec::Count { .. }
            | ComparePredSpec::Cyclic { .. }
            | ComparePredSpec::ReachableCount { .. }) => {
                panic!("unexpected dir companion predicate: {other:?}")
            }
        }
    }
    assert!(saw_glob_set);
    assert!(lowered_ops.contains(&FactComparison::Glob));
    assert!(lowered_ops.contains(&FactComparison::NotGlob));
    assert!(lowered_ops.contains(&FactComparison::Matches));
    assert!(lowered_ops.contains(&FactComparison::Excludes));
    assert!(lowered_ops.contains(&FactComparison::StartsWith));
    assert!(lowered_ops.contains(&FactComparison::EndsWith));
}
