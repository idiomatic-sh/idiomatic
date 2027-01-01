//! Unit and contract proofs for `select::interface::SelectServicePort` and selector constructors.

use super::concepts::lower;
use super::errors::ArenaLowerError;
use super::factory;
use super::interface::SelectServicePort;
use super::types::{
    ArenaEdge, Arm, BoundBranch, BoundSelector, Branch, BranchRootKey, CountSelector,
    CrossSelector, Query, Selector, StepKey, SyntaxFact,
};
use super::types::{
    Cond, CountBound, CountInput, CountPred, DistinctBy, EmitValue, Expr, Flow, KeyPair, Kinds,
    MatchKey, MatchKeySide, NodeVar, PropRef, Property, SpanPoint, ValueMod, WrapperStep,
};
use crate::compare_plan::concepts::compare_lowerer;
use crate::pattern_lower;
use crate::pattern_plan::concepts::pattern_lowerer;
use crate::pattern_plan::types::{CaptureMode, MatchElement};
use crate::query_builder::concepts::builder;
use crate::query_builder::factory as qb_factory;
use crate::query_builder::interface::QueryBuilderServicePort as _;
use crate::query_builder::schema::LineEdgeAxis;
use crate::query_builder::schema::{
    CaptureBinding, CompareDistinctSpec, ComparePredSpec, CompareValueExpr, EmitExtent,
    ExtractCellExpr, MatchQueryStage, MultiQuerySpec, QueryClause, QueryEdgeKeySpec, QuerySpec,
    RuleArm, Shape,
};
use crate::query_builder::types::{
    BranchCount, ContextAxis, ContextPath, FactComparison, FactCondition, FactExpr, FactProperty,
    KindSelection, LexicalTest, NodeTest,
};
use crate::query_builder::types::{
    CaptureName, DirectiveArg, EmitBound, FileTest, LineScope, OrderComparison, SelectorLanguage,
    SuppressionPolicy, SuppressionScope,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldWord,
    FixedName, KindVocabulary, KindWord, LanguageName, MultiValuedFields, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxProperty, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;

fn make_service() -> impl SelectServicePort {
    factory::new(lower::factory::new(Off), Off)
}

fn lower_single_spec(service: &impl SelectServicePort, query: impl Into<Query>) -> QuerySpec {
    let multi = service.lower(query).expect("lower single query");
    let MatchQueryStage::Present(spec) = multi.match_query else {
        panic!("expected Present match_query");
    };
    spec
}

fn lower_first_clause(service: &impl SelectServicePort, selector: Selector) -> QueryClause {
    let spec = lower_single_spec(service, selector);
    match spec.arms.into_iter().next() {
        Some(RuleArm::Emit { clause, .. }) => clause,
        other => panic!("expected Emit arm, got {other:?}"),
    }
}

/// Shared contract checker exercising `SelectServicePort::lower` across all query kinds.
fn check(service: &impl SelectServicePort) {
    let clause = lower_first_clause(service, Selector::ast("ident"));
    assert_eq!(clause.conditions.len(), 0_usize);

    let qspec = lower_single_spec(service, Query::of(Selector::ast("ident")));
    assert_eq!(qspec.arms.len(), 1_usize);

    let qmulti = service
        .lower(Query::of(Selector::ast("ident")))
        .expect("lower query multi");
    assert!(matches!(qmulti.match_query, MatchQueryStage::Present(_)));

    let key = PropRef::text(NodeVar::root());
    let gmulti = service
        .lower(CountSelector::count_by(
            Selector::ast("export"),
            key,
            CountPred::gt(1_usize),
        ))
        .expect("lower count_by");
    assert_eq!(gmulti.extracts.len(), 1_usize);

    let cmulti = service
        .lower(CrossSelector::matching(
            Selector::ast("export"),
            Selector::ast("import"),
            MatchKey::pair(key, key),
        ))
        .expect("lower matching");
    assert_eq!(cmulti.extracts.len(), 2_usize);
}

#[test]
fn select_service_contract_covers_all_methods_and_constructors() {
    check(&make_service());

    assert_eq!(Kinds::from("ident"), Kinds::one("ident"));
    assert_eq!(
        Kinds::any_of(["a", "b"]).selection,
        KindSelection::Only(vec!["a".into(), "b".into()])
    );
    assert_eq!(Kinds::wildcard().selection, KindSelection::Any);
    assert_eq!(
        Kinds::not_("comment").selection,
        KindSelection::Except(vec!["comment".into()])
    );
    assert_eq!(
        Kinds::not_any(["comment"]).selection,
        KindSelection::Except(vec!["comment".into()])
    );
    assert_eq!(ValueMod::exact(1_usize), ValueMod::Exact(1_usize));
    assert_eq!(ValueMod::not_(1_usize), ValueMod::Not(1_usize));
    assert_eq!(ValueMod::gt(1_usize), ValueMod::Gt(1_usize));
    assert_eq!(ValueMod::ge(1_usize), ValueMod::Ge(1_usize));
    assert_eq!(ValueMod::lt(1_usize), ValueMod::Lt(1_usize));
    assert_eq!(ValueMod::le(1_usize), ValueMod::Le(1_usize));
    assert_eq!(CountBound::zero(), CountBound::Zero);
    assert_eq!(CountBound::at_least_one(), CountBound::AtLeastOne);
    assert_eq!(
        CountBound::exact(2_usize),
        CountBound::Exact(2_usize.into())
    );
    assert_eq!(
        CountBound::more_than(2_usize),
        CountBound::MoreThan(2_usize.into())
    );
    assert_eq!(CountPred::eq(1_usize), CountPred::Eq(1_usize.into()));
    assert_eq!(CountPred::not_(1_usize), CountPred::Not(1_usize.into()));
    assert_eq!(CountPred::gt(1_usize), CountPred::Gt(1_usize.into()));
    assert_eq!(CountPred::ge(1_usize), CountPred::Ge(1_usize.into()));
    assert_eq!(CountPred::lt(1_usize), CountPred::Lt(1_usize.into()));
    assert_eq!(CountPred::le(1_usize), CountPred::Le(1_usize.into()));
}

#[test]
fn lowered_selector_compiles_into_real_match_plan_with_local_unreferenced_nodes() {
    let svc = make_service();
    let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(Off);
    let qb = qb_factory::new(builder::factory::new(pat, cmp, Off), Off);

    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("module"))],
        language: LanguageName::from(String::from("unit")),
        kinds: vec![
            KindWord::from(String::from("module")),
            KindWord::from(String::from("binary_expr")),
            KindWord::from(String::from("ident")),
        ],
        fields: vec![
            FieldWord::from(String::from("left")),
            FieldWord::from(String::from("right")),
        ],
        fixed: vec![FixedName::from(String::from("=="))],
    };
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::ScopedAttributes,
        binding_root_axis: BindingRootSupport::Supported,
    };

    let BoundSelector {
        selector: root,
        var: lhs,
    } = BoundSelector::fresh_var(Selector::op(Selector::ast("binary_expr"), "=="));
    let root = Selector::has(
        Selector::has(
            root,
            Branch::field("left", Selector::bind(Selector::any(), lhs)),
        ),
        Branch::field(
            "right",
            Selector::prop_is(
                Selector::any(),
                Property::Fact(SyntaxFact::ExpressionKey),
                PropRef::fact(lhs, SyntaxFact::ExpressionKey),
            ),
        ),
    );
    let root = Selector::suppress(
        root,
        SuppressionPolicy::scoped("allow_self_cmp", SuppressionScope::Finding),
    );
    let query_spec = lower_single_spec(&svc, Query::of(root));
    let plan = qb
        .build_match(&query_spec, &vocab, Count(3_usize), caps)
        .expect("Selector compiles to MatchPlan");
    assert_eq!(plan.first.root.element, MatchElement::Node);
    assert_eq!(plan.first.root.capture, CaptureMode::Project);
    assert_eq!(plan.first.root.edges.len(), 2_usize);
    assert_eq!(plan.first.root.edges[1].target.capture, CaptureMode::Local);
}

#[test]
fn is_first_negates_prev_and_is_last_negates_next() {
    let svc = make_service();
    let first_clause = lower_first_clause(&svc, Selector::is_first(Selector::ast("arg")));
    let Shape::Auto(first_root) = &first_clause.root else {
        panic!("expected AutoAnchor");
    };
    assert_eq!(first_root.auto_edges.len(), 1_usize);
    assert_eq!(first_root.auto_edges[0].axis, ContextAxis::Prev);
    assert_eq!(first_root.auto_edges[0].seal, BranchCount::Absent);

    let last_clause = lower_first_clause(&svc, Selector::is_last(Selector::ast("arg")));
    let Shape::Auto(last_root) = &last_clause.root else {
        panic!("expected AutoAnchor");
    };
    assert_eq!(last_root.auto_edges.len(), 1_usize);
    assert_eq!(last_root.auto_edges[0].axis, ContextAxis::Next);
    assert_eq!(last_root.auto_edges[0].seal, BranchCount::Absent);
}

#[test]
fn grafting_two_independent_after_same_branches_remaps_local_vars_without_aliasing() {
    let svc = make_service();
    let branch_a = Branch::child(Selector::after_same(
        Selector::ast("item"),
        Property::Text,
        "item",
    ));
    let branch_b = Branch::child(Selector::after_same(
        Selector::ast("item"),
        Property::Text,
        "item",
    ));
    let sel = Selector::has(Selector::has(Selector::ast("block"), branch_a), branch_b);
    let clause = lower_first_clause(&svc, sel);
    let Shape::Auto(root) = &clause.root else {
        panic!("expected AutoAnchor");
    };
    assert_eq!(root.auto_edges.len(), 2_usize);
    let Shape::Auto(first_child) = &root.auto_edges[0].target else {
        panic!("expected first branch AutoAnchor");
    };
    let Shape::Auto(second_child) = &root.auto_edges[1].target else {
        panic!("expected second branch AutoAnchor");
    };
    let QueryEdgeKeySpec::By {
        owner: owner_a,
        sibling: sib_a,
        ..
    } = &first_child.auto_edges[0].key
    else {
        panic!("expected keyed edge on first branch");
    };
    let QueryEdgeKeySpec::By {
        owner: owner_b,
        sibling: sib_b,
        ..
    } = &second_child.auto_edges[0].key
    else {
        panic!("expected keyed edge on second branch");
    };
    assert_ne!(owner_a, owner_b, "grafted branch owners must not alias");
    assert_ne!(sib_a, sib_b, "grafted branch siblings must not alias");
    assert_ne!(owner_a, sib_a);
    assert_ne!(owner_b, sib_b);
}

#[test]
fn count_bound_maps_exact_stage1_seals_without_loss() {
    let svc = make_service();
    let sel = Selector::count(
        Selector::count(
            Selector::count(
                Selector::count(
                    Selector::count(
                        Selector::ast("call"),
                        Branch::child(Selector::ast("arg")),
                        CountBound::zero(),
                    ),
                    Branch::child(Selector::ast("arg")),
                    CountBound::at_least_one(),
                ),
                Branch::child(Selector::ast("arg")),
                CountBound::exact(0_usize),
            ),
            Branch::child(Selector::ast("arg")),
            CountBound::exact(2_usize),
        ),
        Branch::child(Selector::ast("arg")),
        CountBound::more_than(3_usize),
    );
    let clause = lower_first_clause(&svc, sel);
    let Shape::Auto(root) = &clause.root else {
        panic!("expected AutoAnchor");
    };
    let seals: Vec<BranchCount> = root.auto_edges.iter().map(|edge| edge.seal).collect();
    assert_eq!(
        seals,
        vec![
            BranchCount::Absent,
            BranchCount::Exists,
            BranchCount::Absent,
            BranchCount::Count(2_usize.into()),
            BranchCount::MoreThan(3_usize.into()),
        ]
    );
}

#[test]
fn line_selector_lowers_prev_and_next_edges_natively() {
    let svc = make_service();
    let sel = Selector::has(
        Selector::no(
            Selector::line(),
            Branch::on(ContextAxis::Prev, Selector::text(Selector::line(), "hdr")),
        ),
        Branch::on(ContextAxis::Next, Selector::text(Selector::line(), "body")),
    );
    let clause = lower_first_clause(&svc, sel);
    let Shape::Line(root) = &clause.root else {
        panic!("expected LineAnchor");
    };
    assert_eq!(root.edges.len(), 2_usize);
    assert_eq!(root.edges[0].axis, LineEdgeAxis::Prev);
    assert_eq!(root.edges[0].seal, BranchCount::Absent);
    assert_eq!(root.edges[1].axis, LineEdgeAxis::Next);
    assert_eq!(root.edges[1].seal, BranchCount::Exists);
}

#[test]
fn same_root_prop_reads_root_capture_even_when_emitting_child() {
    let svc = make_service();
    let BoundSelector {
        selector: left,
        var: child_var,
    } = BoundSelector::bind_cursor(Selector::field(Selector::ast("export"), "name"));
    let left = Selector::emit(left, child_var);
    let right = Selector::ast("import");
    let multi = svc
        .lower(CrossSelector::matching(
            left,
            right,
            MatchKey::same_prop(Property::Text),
        ))
        .expect("lower SameRootProp with child emit");
    let left_ext = &multi.extracts[0];
    assert_eq!(left_ext.columns[0].expr, ExtractCellExpr::EmittedSpan);
    assert_eq!(left_ext.columns[1].expr, ExtractCellExpr::WitnessIdentity);
    let CaptureBinding::Named(span_cap) = &left_ext.primary else {
        panic!("expected Named primary on extract clause");
    };
    let ExtractCellExpr::Scalar(FactExpr::Read(key_cap, FactProperty::Text)) =
        &left_ext.columns[2].expr
    else {
        panic!("expected Scalar Read");
    };
    assert_ne!(
        span_cap, key_cap,
        "SameRootProp must read root capture, not emitted child capture"
    );
}

#[test]
fn pack_scoped_synthetic_relations_do_not_collide_across_rules() {
    let svc = make_service();
    let join_a = svc
        .lower(CrossSelector::matching(
            Selector::ast("export"),
            Selector::ast("import"),
            MatchKey::same_prop(Property::Text),
        ))
        .expect("lower join_a");
    let join_b = svc
        .lower(CrossSelector::matching(
            Selector::ast("def"),
            Selector::ast("call"),
            MatchKey::same_prop(Property::Text),
        ))
        .expect("lower join_b");
    assert_ne!(join_a.extracts[0].relation, join_b.extracts[0].relation);
    assert_ne!(join_a.extracts[1].relation, join_b.extracts[1].relation);

    let ord_0 = svc
        .lower_rule(
            CrossSelector::matching(
                Selector::ast("export"),
                Selector::ast("import"),
                MatchKey::same_prop(Property::Text),
            ),
            Count(0_usize),
        )
        .expect("lower ord_0");
    let ord_1 = svc
        .lower_rule(
            CrossSelector::matching(
                Selector::ast("export"),
                Selector::ast("import"),
                MatchKey::same_prop(Property::Text),
            ),
            Count(1_usize),
        )
        .expect("lower ord_1");
    assert_ne!(ord_0.extracts[0].relation, ord_1.extracts[0].relation);
}

#[test]
fn dir_companion_query_lowers_all_file_filters_and_routes_through_query_builder() {
    let svc = make_service();
    let dir_sel = Selector::glob("pkgs/*/")
        .path_glob("libs/*/")
        .exclude("vendor/**")
        .path_matches("^[a-z]")
        .path_excludes("tmp")
        .path_prefix("pkgs/")
        .path_suffix(".cfg")
        .has_file("manifest.cfg")
        .no_file("notes.txt");
    let multi = svc
        .lower(Query::of(dir_sel))
        .expect("lower dir companion via Query");
    assert!(matches!(multi.match_query, MatchQueryStage::Absent));
    assert_eq!(multi.compares.len(), 1_usize);

    let mut comparisons = Vec::new();
    let mut saw_text_set = false;
    let mut stack = vec![&multi.compares[0].compare_predicate];
    while let Some(pred) = stack.pop() {
        match pred {
            ComparePredSpec::And(left, right) => {
                stack.push(left);
                stack.push(right);
            }
            ComparePredSpec::Compare {
                comparison, right, ..
            } => {
                comparisons.push(*comparison);
                if matches!(right, CompareValueExpr::TextSet(items) if items.len() == 2_usize) {
                    saw_text_set = true;
                }
            }
            ComparePredSpec::NotExists { .. } => {}
            other @ (ComparePredSpec::True
            | ComparePredSpec::Or(..)
            | ComparePredSpec::Exists { .. }
            | ComparePredSpec::Count { .. }
            | ComparePredSpec::Cyclic { .. }
            | ComparePredSpec::ReachableCount { .. }) => {
                panic!("unexpected predicate in dir companion: {other:?}")
            }
        }
    }
    assert!(saw_text_set, "multiple dir globs must lower to TextSet");
    assert!(comparisons.contains(&FactComparison::Glob));
    assert!(comparisons.contains(&FactComparison::NotGlob));
    assert!(comparisons.contains(&FactComparison::Matches));
    assert!(comparisons.contains(&FactComparison::Excludes));
    assert!(comparisons.contains(&FactComparison::StartsWith));
    assert!(comparisons.contains(&FactComparison::EndsWith));
}

#[test]
fn select_lower_error_variants_are_all_enforced_without_fallbacks() {
    let svc = make_service();
    // 1. InvalidArena: empty nodes or out-of-bounds target index.
    let mut empty = Selector::ast("ident");
    empty.arena.nodes.clear();
    assert_eq!(svc.lower(empty), Err(ArenaLowerError::InvalidArena));

    let mut oob = Selector::ast("ident");
    oob.arena.edges.push(ArenaEdge {
        owner: Count::ZERO,
        target: Count(99_usize),
        axis: ContextAxis::Child,
        path: ContextPath::Direct,
        seal: BranchCount::Exists,
        key: StepKey::Auto,
    });
    assert_eq!(svc.lower(oob), Err(ArenaLowerError::InvalidArena));

    // 2. CyclicArena: self-loop on root.
    let mut cyclic = Selector::ast("ident");
    cyclic.arena.edges.push(ArenaEdge {
        owner: Count::ZERO,
        target: Count::ZERO,
        axis: ContextAxis::Child,
        path: ContextPath::Direct,
        seal: BranchCount::Exists,
        key: StepKey::Auto,
    });
    assert_eq!(svc.lower(cyclic), Err(ArenaLowerError::CyclicArena));

    // 3. InvalidStagePredicate: AST predicate on GlobOnly, and unsupported file flag on dir companion.
    let bad_glob = Selector::glob("**/*.txt").into_selector().text("item");
    assert_eq!(
        svc.lower(bad_glob),
        Err(ArenaLowerError::InvalidStagePredicate)
    );
    let bad_dir = Selector::glob("pkgs/*/")
        .require_executable()
        .has_file("manifest.cfg");
    assert_eq!(
        svc.lower(bad_dir),
        Err(ArenaLowerError::InvalidStagePredicate)
    );

    // 4. InvalidLineEdge: Child edge on Selector::line().
    let bad_line = Selector::child(Selector::line(), "ident");
    assert_eq!(svc.lower(bad_line), Err(ArenaLowerError::InvalidLineEdge));

    // 5. EmptyJoinKeys: empty multi-key match or empty count_by key list.
    let empty_keys = CrossSelector::matching(
        Selector::ast("export"),
        Selector::ast("import"),
        MatchKey::many([]),
    );
    assert_eq!(svc.lower(empty_keys), Err(ArenaLowerError::EmptyJoinKeys));
    let empty_group = CountSelector::count_by_many(
        Selector::ast("export"),
        Vec::<PropRef>::new(),
        CountPred::gt(1_usize),
    );
    assert_eq!(svc.lower(empty_group), Err(ArenaLowerError::EmptyJoinKeys));

    // 6. Exclusion arms with LineStart/NextLine bounds now lower faithfully to RuleArm::ExcludeBounds.
    let root_var = NodeVar::of(1_usize);
    let bounded_excl = Selector::ast("stmt")
        .bind(root_var)
        .emit_line_range(root_var, root_var, root_var);
    let bounded_lowered = svc
        .lower(Query::unless(
            Query::of(Selector::ast("stmt")),
            bounded_excl,
        ))
        .expect("bounded unless arm must lower faithfully");
    let MatchQueryStage::Present(bounded_spec) = bounded_lowered.match_query else {
        panic!("expected single-file match query");
    };
    assert!(matches!(
        bounded_spec.arms.get(1),
        Some(RuleArm::ExcludeBounds { .. })
    ));

    // 7. BudgetExceeded: nesting depth exceeding MAX_ARENA_DEPTH (64).
    let mut deep = Selector::ast("block");
    for _ in 0_usize..66_usize {
        deep = Selector::child(deep, "block");
    }
    assert_eq!(svc.lower(deep), Err(ArenaLowerError::BudgetExceeded));
}

#[test]
fn reachable_count_single_file_fields_selector_language_and_query_spec_conversion() {
    let svc = make_service();
    let BoundSelector {
        selector: edges,
        var: from_v,
    } = BoundSelector::fresh_var(Selector::ast("edge"));
    let BoundSelector {
        selector: edges,
        var: to_v,
    } = BoundSelector::fresh_var(edges);
    let edges = Selector::has(
        Selector::has(
            edges,
            Branch::field("from", Selector::bind(Selector::any(), from_v)),
        ),
        Branch::field("to", Selector::bind(Selector::any(), to_v)),
    );
    let reach = CrossSelector::reachable_count(
        edges,
        PropRef::text(from_v),
        PropRef::text(to_v),
        CountPred::gt(3_usize),
    );
    let reach_multi = svc.lower(reach).expect("lower reachable_count");
    assert_eq!(reach_multi.extracts.len(), 1_usize);
    assert_eq!(reach_multi.compares.len(), 1_usize);
    assert!(matches!(
        &reach_multi.compares[0].compare_predicate,
        ComparePredSpec::ReachableCount {
            comparison: OrderComparison::Greater,
            rhs: CompareValueExpr::Number(num),
            ..
        } if i64::from(*num) == 3_i64
    ));

    // Single-file Selector with payload_fields lowers to 1-binding extract + ComparePredSpec::True.
    let single_with_fields = Selector::lang("alpha")
        .ast("item")
        .with_field("ident", PropRef::text(NodeVar::root()));
    let fields_multi = svc
        .lower(single_with_fields)
        .expect("lower single-file selector with fields");
    assert!(matches!(fields_multi.match_query, MatchQueryStage::Absent));
    assert_eq!(fields_multi.extracts.len(), 1_usize);
    assert_eq!(
        fields_multi.extracts[0].clause.language,
        SelectorLanguage::Named(LanguageName::from(String::from("alpha")))
    );
    assert_eq!(fields_multi.compares.len(), 1_usize);
    assert_eq!(
        fields_multi.compares[0].compare_predicate,
        ComparePredSpec::True
    );
    assert_eq!(fields_multi.compares[0].compare_fields.len(), 1_usize);

    // QuerySpec -> MultiQuerySpec conversion preserves single-file query cleanly.
    let qspec = lower_single_spec(&svc, Selector::lang("beta").glob("src/**/*.b").ast("ident"));
    let RuleArm::Emit { clause, .. } = &qspec.arms[0] else {
        panic!("expected Emit arm");
    };
    assert_eq!(
        clause.language,
        SelectorLanguage::Named(LanguageName::from(String::from("beta")))
    );
    let converted = MultiQuerySpec::from(qspec);
    assert!(matches!(converted.match_query, MatchQueryStage::Present(_)));
    assert_eq!(converted.extracts.len(), 0_usize);
    assert_eq!(converted.compares.len(), 0_usize);
}

#[test]
fn scoped_vars_preserve_identity_across_branch_grafts_and_format_deterministically() {
    let svc = make_service();
    let v_unscoped = NodeVar::of(5_usize);
    let v_scoped = NodeVar::scoped(2_usize.into(), 5_usize.into());
    assert_eq!(v_unscoped.capture_name().as_ref(), "_var_5");
    assert_eq!(v_scoped.capture_name().as_ref(), "_m2_v5");

    let BoundBranch {
        branch: inner,
        var: local_var,
    } = BoundBranch::bind_cursor(Branch::child(Selector::ast("ident")));
    let _explicit_branch = Branch::seal(
        Branch::check_any(
            Branch::check(
                Branch::prop_is(
                    Branch::text(
                        Branch::is_only(Branch::bind(
                            Branch::on_path_keyed(
                                ContextAxis::Child,
                                ContextPath::Direct,
                                BranchRootKey::Explicit {
                                    owner: v_scoped,
                                    sibling: local_var,
                                    property: FactProperty::Text,
                                },
                                Selector::ast("item"),
                            ),
                            v_scoped,
                        )),
                        "ok",
                    ),
                    Property::Text,
                    PropRef::text(v_scoped),
                ),
                Expr::text_of(v_scoped).eq(Expr::text("ok")),
            ),
            Cond::any_of([[Expr::text_of(v_scoped).eq(Expr::text("ok"))]]),
        ),
        BranchCount::First,
    );
    let _inner_touch = inner;

    let sel = Selector::emit(
        Selector::has(
            Selector::ast("block"),
            Branch::child(Selector::bind(Selector::ast("ident"), v_scoped)),
        ),
        v_scoped,
    );
    let spec = lower_single_spec(&svc, Query::of(sel));
    let RuleArm::Emit {
        clause, primary, ..
    } = &spec.arms[0]
    else {
        panic!("expected Emit arm");
    };
    assert_eq!(primary.as_ref(), "_m2_v5");
    let Shape::Auto(root) = &clause.root else {
        panic!("expected AutoAnchor");
    };
    let Shape::Auto(child) = &root.auto_edges[0].target else {
        panic!("expected child AutoAnchor");
    };
    assert_eq!(
        child.auto_bind,
        CaptureBinding::Named(CaptureName::from("_m2_v5"))
    );
}

#[test]
fn self_node_condition_folding_preserves_anonymous_nodes_and_respects_capture_and_collections() {
    let svc = make_service();
    let child_var = NodeVar::scoped(1_usize.into(), 1_usize.into());
    let child_cap = child_var.capture_name();

    // 1. Folded self-text condition keeps child node Anonymous (zero capture allocation).
    let folded_sel = Selector::has(
        Selector::ast("call"),
        Branch::field(
            "callee",
            Selector::cond(
                Selector::bind(Selector::ast("ident"), child_var),
                FactCondition {
                    lhs: FactExpr::Read(child_cap.clone(), FactProperty::Text),
                    op: FactComparison::Equal,
                    rhs: FactExpr::Text("eval".into()),
                },
            ),
        ),
    );
    let folded_clause = lower_first_clause(&svc, folded_sel);
    assert_eq!(folded_clause.conditions.len(), 0_usize);
    let Shape::Auto(root) = &folded_clause.root else {
        panic!("expected AutoAnchor");
    };
    let Shape::Auto(child) = &root.auto_edges[0].target else {
        panic!("expected child AutoAnchor");
    };
    assert_eq!(child.auto_bind, CaptureBinding::Anonymous);
    assert!(child.auto_tests.contains(&NodeTest::Text("eval".into())));

    // 2. Regex Capture prevents folding self Text condition -> stays residual and stays Named.
    let captured_sel = Selector::has(
        Selector::ast("call"),
        Branch::field(
            "callee",
            Selector::cond(
                Selector::ast("ident").bind(child_var).capture("^(.*)$"),
                FactCondition {
                    lhs: FactExpr::Read(child_cap.clone(), FactProperty::Text),
                    op: FactComparison::Equal,
                    rhs: FactExpr::Text("eval".into()),
                },
            ),
        ),
    );
    let captured_clause = lower_first_clause(&svc, captured_sel);
    assert_eq!(captured_clause.conditions.len(), 1_usize);
    let Shape::Auto(cap_root) = &captured_clause.root else {
        panic!("expected AutoAnchor");
    };
    let Shape::Auto(cap_child) = &cap_root.auto_edges[0].target else {
        panic!("expected child AutoAnchor");
    };
    assert_eq!(
        cap_child.auto_bind,
        CaptureBinding::Named(child_cap.clone())
    );

    // 3. Collection-class SyntaxProperty never folds inline -> stays residual and stays Named.
    let coll_sel = Selector::has(
        Selector::ast("item"),
        Branch::child(Selector::cond(
            Selector::bind(Selector::ast("attr"), child_var),
            FactCondition {
                lhs: FactExpr::Read(
                    child_cap.clone(),
                    FactProperty::Fact(SyntaxProperty::DecorationItem),
                ),
                op: FactComparison::Equal,
                rhs: FactExpr::Text("deprecated".into()),
            },
        )),
    );
    let coll_clause = lower_first_clause(&svc, coll_sel);
    assert_eq!(coll_clause.conditions.len(), 1_usize);
    let Shape::Auto(coll_root) = &coll_clause.root else {
        panic!("expected AutoAnchor");
    };
    let Shape::Auto(coll_child) = &coll_root.auto_edges[0].target else {
        panic!("expected child AutoAnchor");
    };
    assert_eq!(coll_child.auto_bind, CaptureBinding::Named(child_cap));
}

#[test]
fn line_scope_bounds_and_stage_promotions_lower_cleanly() {
    let svc = make_service();
    let line_var = NodeVar::of(1_usize);
    let line_cap = line_var.capture_name();
    let line_sel = Selector::glob("**/*.txt")
        .line_inside(["comment"])
        .bind(line_var)
        .has(Branch::on(ContextAxis::Next, Selector::any().text("next")))
        .emit_line_range(line_var, line_var, line_var);
    let spec = lower_single_spec(&svc, Query::of(line_sel));
    let RuleArm::Emit {
        clause,
        extent,
        primary,
        ..
    } = &spec.arms[0]
    else {
        panic!("expected Emit arm");
    };
    assert_eq!(primary, &line_cap);
    assert_eq!(
        extent,
        &EmitExtent::Bounds(
            EmitBound::LineStart(line_cap.clone()),
            EmitBound::NextLine(line_cap.clone()),
        )
    );
    let Shape::Line(anchor) = &clause.root else {
        panic!("expected LineAnchor");
    };
    assert_eq!(anchor.scope, LineScope::Inside(vec!["comment".into()]));
    assert_eq!(anchor.edges.len(), 1_usize);
    assert!(
        anchor.edges[0]
            .target
            .tests
            .contains(&LexicalTest::Text("next".into()))
    );

    let contents_sel = Selector::glob("**/*.txt").contents().starts_with("hdr");
    let contents_clause = lower_first_clause(&svc, contents_sel);
    assert_eq!(contents_clause.files.path_globs.len(), 1_usize);
    let Shape::File(file_anchor) = &contents_clause.root else {
        panic!("expected FileAnchor");
    };
    assert!(
        file_anchor
            .tests
            .contains(&FileTest::StartsWith("hdr".into()))
    );

    // Also verify emit_first_var and emit_line_var target non-root variables cleanly.
    let first_var_spec = lower_single_spec(
        &svc,
        Selector::emit_first_var(Selector::bind(Selector::ast("ident"), line_var), line_var),
    );
    assert!(matches!(
        &first_var_spec.arms[0],
        RuleArm::Emit {
            extent: EmitExtent::First,
            primary: first_primary,
            ..
        } if first_primary == &line_cap
    ));
    let line_var_spec = lower_single_spec(
        &svc,
        Selector::emit_line_var(Selector::bind(Selector::ast("ident"), line_var), line_var),
    );
    assert!(matches!(
        &line_var_spec.arms[0],
        RuleArm::Emit {
            extent: EmitExtent::Line,
            primary: line_primary,
            ..
        } if line_primary == &line_cap
    ));
    assert_eq!(DistinctBy::all_rows(), DistinctBy::AllRows);
    assert_eq!(
        DistinctBy::by(PropRef::text(NodeVar::root())),
        DistinctBy::By(MatchKeySide::prop(PropRef::text(NodeVar::root())))
    );
}

#[test]
fn dir_companion_disjoins_multiple_prefixes_and_suffixes_with_or() {
    let svc = make_service();
    let dir = Selector::glob("pkgs/*/")
        .path_prefix("pkgs/a")
        .path_prefix("pkgs/b")
        .path_suffix(".cfg")
        .path_suffix(".ini")
        .has_file("manifest.cfg");
    let multi = svc
        .lower(dir)
        .expect("lower dir companion with multiple prefixes/suffixes");
    let mut or_count = 0_usize;
    let mut stack = vec![&multi.compares[0].compare_predicate];
    while let Some(pred) = stack.pop() {
        match pred {
            ComparePredSpec::And(lhs, rhs) => {
                stack.push(lhs);
                stack.push(rhs);
            }
            ComparePredSpec::Or(lhs, rhs) => {
                or_count += 1_usize;
                stack.push(lhs);
                stack.push(rhs);
            }
            ComparePredSpec::Compare { .. }
            | ComparePredSpec::Exists { .. }
            | ComparePredSpec::NotExists { .. }
            | ComparePredSpec::True
            | ComparePredSpec::Count { .. }
            | ComparePredSpec::Cyclic { .. }
            | ComparePredSpec::ReachableCount { .. } => {}
        }
    }
    assert_eq!(
        or_count, 2_usize,
        "multiple prefixes and multiple suffixes must each form an Or disjunction"
    );
}

#[test]
fn mixed_multi_query_builder_supports_multi_key_distinct_payloads_file_anchors_and_scoped_suppression()
 {
    let svc = make_service();
    let scope_var = NodeVar::scoped(3_usize.into(), 1_usize.into());
    let scope_cap = scope_var.capture_name();
    let single_arm = Selector::suppress(
        Selector::has(
            Selector::ast("call"),
            Branch::on(
                ContextAxis::Parent,
                Selector::bind(Selector::ast("func"), scope_var),
            ),
        ),
        SuppressionPolicy::scoped("allow_call", SuppressionScope::Binding(scope_cap.clone())),
    );

    let file_left = Selector::glob("**/*.txt").into_selector();
    let file_right = Selector::contents();
    let match_arm = CrossSelector::with_field(
        CrossSelector::matching(
            file_left,
            file_right,
            MatchKey::many([
                KeyPair::of(
                    PropRef::of(NodeVar::root(), Property::File),
                    PropRef::of(NodeVar::root(), Property::File),
                ),
                KeyPair::of(
                    MatchKeySide::expr(Expr::prop(NodeVar::of(1_usize), Property::File).lower()),
                    MatchKeySide::expr(Expr::prop(NodeVar::of(1_usize), Property::File).lower()),
                ),
            ]),
        ),
        "file_path",
        EmitValue::expr(Expr::prop(NodeVar::of(1_usize), Property::File).lower()),
    );

    let group_arm = CountSelector::count_by_many(
        Selector::ast("export"),
        [PropRef::text(NodeVar::root())],
        CountPred::gt(1_usize),
    )
    .distinct(PropRef::of(NodeVar::root(), Property::File))
    .count(CountPred::gt(1_usize));

    let mixed = Query::all([
        Arm::from(single_arm),
        Arm::from(group_arm),
        Arm::from(match_arm),
    ]);
    let multi = svc
        .lower_rule(mixed, Count(7_usize))
        .expect("lower mixed single + group + cross Query");
    assert!(matches!(multi.match_query, MatchQueryStage::Absent));
    assert_eq!(multi.compares.len(), 3_usize);
    assert_eq!(multi.extracts.len(), 4_usize);
    assert_ne!(multi.extracts[0].relation, multi.extracts[1].relation);
    assert_ne!(multi.extracts[1].relation, multi.extracts[2].relation);
    assert_ne!(multi.extracts[2].relation, multi.extracts[3].relation);

    // Scoped suppression capture stays Named even when unified into Stage-2 extract.
    let Shape::Auto(root) = &multi.extracts[0].clause.root else {
        panic!("expected AutoAnchor");
    };
    let Shape::Auto(parent_node) = &root.auto_edges[0].target else {
        panic!("expected parent AutoAnchor");
    };
    assert_eq!(parent_node.auto_bind, CaptureBinding::Named(scope_cap));

    // Group distinct lowers to DistinctColumn("_distinct").
    let ComparePredSpec::Count { distinct, .. } = &multi.compares[1].compare_predicate else {
        panic!("expected Count predicate on group arm");
    };
    assert_eq!(
        distinct,
        &CompareDistinctSpec::DistinctColumn("_distinct".into())
    );

    // GlobOnly and Contents root anchor cells preserve EmittedSpan + WitnessIdentity (1:1 parity with Stage-1).
    let file_extract = &multi.extracts[2];
    assert_eq!(file_extract.columns[0].expr, ExtractCellExpr::EmittedSpan);
    assert_eq!(
        file_extract.columns[1].expr,
        ExtractCellExpr::WitnessIdentity
    );
    let contents_extract = &multi.extracts[3];
    assert_eq!(
        contents_extract.columns[0].expr,
        ExtractCellExpr::EmittedSpan
    );
    assert_eq!(
        contents_extract.columns[1].expr,
        ExtractCellExpr::WitnessIdentity
    );
    assert_eq!(multi.compares[2].compare_fields.len(), 1_usize);
}

#[test]
fn fluent_selector_predicates_filters_suppression_emit_range_and_flow_lower_cleanly() {
    let svc = make_service();
    let v1 = NodeVar::of(1_usize);
    let v2 = NodeVar::of(2_usize);

    let ast_sel = Selector::lang("alpha")
        .glob("src/**/*.a")
        .path_glob("lib/**/*.a")
        .exclude("**/gen/**")
        .path_matches("^src/")
        .path_excludes("legacy")
        .path_prefix("src")
        .path_suffix(".a")
        .module_glob("app::*")
        .forbid_executable()
        .require_readable()
        .ast("call")
        .bind(v1)
        .text_in(["foo", "bar"])
        .text_not_in(["baz"])
        .capture("^(foo)")
        .line_num(1_usize)
        .line_head()
        .tag(["t1"])
        .op_in(["+"])
        .exclude_op(["-"])
        .fact_text(SyntaxFact::StaticName, ValueMod::not_("bad"))
        .fact_in(SyntaxFact::StaticName, ["ok"])
        .fact_not_in(SyntaxFact::StaticName, ["no"])
        .fact_num(SyntaxFact::NumericValue, ValueMod::gt(0_i64))
        .fact_matches(SyntaxFact::StringDecoded, ValueMod::not_("^tmp"))
        .field_kind("callee", "ident")
        .with_through_any([WrapperStep::kind("paren")])
        .after_matching(v1, v2, Property::Text, "ident")
        .with_outside(["fn_def"])
        .prior("stmt")
        .leading("comment")
        .declaration("def")
        .shadowed("def")
        .contains_outside(["fn_def"], "ident")
        .ancestor_outside(["mod"], "block")
        .nearest_outside(["mod"], "block")
        .through("paren", "inner", "ident")
        .flow(v1, Flow::void())
        .flow_void(v1)
        .check(Expr::text_of(v1).eq(Expr::text("foo")))
        .check_any(Cond::any_of([[Expr::text_of(v1).matches("^f")]]))
        .emit_range(v1, SpanPoint::LineStart(v1), SpanPoint::NextLine(v2))
        .emit_span(v1, v1, v2)
        .emit_line_range(v1, v1, v2)
        .suppress_scoped("allow_x")
        .suppress_scoped_on("allow_y", v1)
        .suppress_comments(["R1"], "^# ignore", "R1")
        .suppress_audit_comments(["R1"], "^# ignore", "R1");
    let ast_multi = svc
        .lower(Query::of(ast_sel).suppress_scoped("allow_q"))
        .expect("lower fluent ast selector");
    assert!(matches!(ast_multi.match_query, MatchQueryStage::Present(_)));

    let line_out = Selector::lang("alpha")
        .line_outside(["string"])
        .text_in(["a"])
        .text_not_in(["b"])
        .capture("^(a)")
        .line_num(2_usize)
        .line_head()
        .fact_text(SyntaxFact::StaticName, "x")
        .fact_in(SyntaxFact::StaticName, ["x"])
        .fact_not_in(SyntaxFact::StaticName, ["y"])
        .fact_num(SyntaxFact::NumericValue, 1_i64)
        .fact_matches(SyntaxFact::StaticName, "^x");
    let line_out_multi = svc.lower(line_out).expect("lower line_outside selector");
    assert!(matches!(
        line_out_multi.match_query,
        MatchQueryStage::Present(_)
    ));

    let line_in = Selector::glob("*.txt")
        .require_executable()
        .forbid_readable()
        .line_inside(["comment"])
        .matches("TODO");
    let line_in_multi = svc.lower(line_in).expect("lower line_inside selector");
    assert!(matches!(
        line_in_multi.match_query,
        MatchQueryStage::Present(_)
    ));

    let contents = Selector::contents()
        .text_in(["abc"])
        .text_not_in(["def"])
        .capture("^(abc)");
    let contents_multi = svc.lower(contents).expect("lower contents selector");
    assert!(matches!(
        contents_multi.match_query,
        MatchQueryStage::Present(_)
    ));

    let cross_q = Query::all([
        Arm::from(
            CountSelector::count_by(
                Selector::ast("ident"),
                PropRef::text(NodeVar::root()),
                1_usize,
            )
            .suppress_scoped("a")
            .suppress_scoped_on("b", v1)
            .suppress_comments(["R1"], "^# d", "R1")
            .suppress_audit_comments(["R1"], "^# d", "R1"),
        ),
        Arm::from(
            CrossSelector::matching(
                Selector::ast("ident"),
                Selector::ast("ident"),
                MatchKey::same_prop(Property::Text),
            )
            .suppress_scoped("a")
            .suppress_scoped_on("b", v1)
            .suppress_comments(["R1"], "^# d", "R1")
            .suppress_audit_comments(["R1"], "^# d", "R1"),
        ),
    ])
    .suppress_scoped_on("q", v1)
    .suppress_comments(["R1"], "^# d", "R1")
    .suppress_audit_comments(["R1"], "^# d", "R1");
    let cross_multi = svc.lower(cross_q).expect("lower suppressed cross query");
    assert_eq!(cross_multi.compares.len(), 2_usize);
}

#[test]
fn bound_branch_var_survives_grafting_and_lowers_deterministically() {
    let svc = make_service();
    let build = || {
        let BoundSelector {
            selector: parent, ..
        } = BoundSelector::bind_root(Selector::ast("block"));
        let BoundBranch { branch, var } =
            BoundBranch::bind_cursor(Branch::child(Selector::ast("ident")));
        parent.has(branch).emit(var)
    };
    let first = svc.lower(build()).expect("first lower");
    let second = svc.lower(build()).expect("second lower");
    assert_eq!(
        first, second,
        "BoundBranch auto-bound captures must canonicalize deterministically across runs"
    );
    let MatchQueryStage::Present(spec) = first.match_query else {
        panic!("expected single-file match query");
    };
    let Some(RuleArm::Emit { primary, .. }) = spec.arms.first() else {
        panic!("expected Emit arm");
    };
    assert!(
        primary.0.starts_with("_b"),
        "emitting BoundBranch.var must emit the auto-bound grafted child capture, not root: {primary:?}"
    );
}

#[test]
fn ordered_text_modifiers_rejected_across_stages_and_nested_branches() {
    let svc = make_service();
    let bad_selectors = [
        Selector::line().text(ValueMod::gt("m")),
        Selector::line().starts_with(ValueMod::ge("a")),
        Selector::line().ends_with(ValueMod::lt("z")),
        Selector::line().matches(ValueMod::le("a")),
        Selector::contents().text(ValueMod::gt("m")),
        Selector::contents().starts_with(ValueMod::lt("z")),
        Selector::contents().ends_with(ValueMod::ge("a")),
        Selector::contents().matches(ValueMod::le("a")),
        Selector::ast("ident").text(ValueMod::gt("m")),
        Selector::ast("ident").starts_with(ValueMod::ge("a")),
        Selector::ast("ident").ends_with(ValueMod::lt("z")),
        Selector::ast("ident").matches(ValueMod::le("a")),
        Selector::ast("binary_expr").op(ValueMod::gt("+")),
        Selector::ast("ident").fact_matches(SyntaxFact::StaticName, ValueMod::gt("a")),
        Selector::ast("block").has(Branch::child(
            Selector::ast("ident").text(ValueMod::gt("m")),
        )),
    ];
    for sel in bad_selectors {
        assert_eq!(
            svc.lower(sel),
            Err(ArenaLowerError::OrderedTextModifierForbidden),
            "ordered modifier on text/affix/regex/op must fail with OrderedTextModifierForbidden"
        );
    }
}

#[test]
fn dir_companion_supports_files_payload_and_rejects_invalid_fields_and_suppression() {
    let svc = make_service();
    let valid = Selector::glob("pkgs/*/")
        .has_file("manifest.cfg")
        .with_field("path", PropRef::of(NodeVar::root(), Property::File))
        .with_field("tag", Expr::text("pkg"));
    let lowered = svc
        .lower(valid)
        .expect("dir_companion should lower file-level payload fields");
    assert_eq!(lowered.compares.len(), 1_usize);
    assert_eq!(lowered.compares[0].compare_fields.len(), 2_usize);

    let bad_field = Selector::glob("pkgs/*/")
        .has_file("manifest.cfg")
        .with_field("raw", PropRef::text(NodeVar::root()));
    assert_eq!(
        svc.lower(bad_field),
        Err(ArenaLowerError::InvalidStagePredicate),
        "dir_companion must reject non-files AST payload fields"
    );

    let bad_suppress = Selector::glob("pkgs/*/")
        .has_file("manifest.cfg")
        .suppress_scoped("allow");
    assert_eq!(
        svc.lower(bad_suppress),
        Err(ArenaLowerError::UnsupportedDirectorySuppression),
        "dir_companion must fail loudly when suppression is attached"
    );

    let bad_lang = Selector::lang("alpha")
        .glob("pkgs/*/")
        .has_file("manifest.cfg");
    assert!(
        matches!(
            svc.lower(bad_lang),
            Err(ArenaLowerError::UnsupportedDirectoryLanguage)
        ),
        "dir_companion must reject explicit language scope"
    );

    let bad_emit = Selector::glob("pkgs/*/")
        .has_file("manifest.cfg")
        .into_selector()
        .emit_line();
    assert!(
        matches!(
            svc.lower(bad_emit),
            Err(ArenaLowerError::UnsupportedDirectoryEmitTarget)
        ),
        "dir_companion must reject non-root emission targets"
    );
}

#[test]
fn bound_branch_handles_prebound_child_and_identical_unbound_branches_deterministically() {
    let svc = make_service();

    // 1. Pre-bound parent + pre-bound child wrapped in BoundBranch::bind_root:
    //    b.var must stay bound to the child and never alias p.var!
    let build_prebound = || {
        let BoundSelector {
            selector: parent,
            var: p_var,
        } = BoundSelector::bind_root(Selector::ast("block"));
        let BoundSelector {
            selector: child,
            var: c_var,
        } = BoundSelector::bind_root(Selector::ast("ident"));
        let BoundBranch { branch, var: b_var } = BoundBranch::bind_root(Branch::child(child));
        assert_ne!(p_var, c_var, "distinct bind_root calls must not collide");
        assert_eq!(
            b_var, c_var,
            "bind_root on pre-bound child preserves handle"
        );
        parent.has(branch).emit(b_var)
    };
    let pre_a = svc
        .lower(build_prebound())
        .expect("lower pre-bound child A");
    let pre_b = svc
        .lower(build_prebound())
        .expect("lower pre-bound child B");
    assert_eq!(
        pre_a, pre_b,
        "pre-bound child lowering must be deterministic"
    );
    let MatchQueryStage::Present(pre_spec) = pre_a.match_query else {
        panic!("expected single-file match query");
    };
    let RuleArm::Emit {
        clause, primary, ..
    } = &pre_spec.arms[0]
    else {
        panic!("expected Emit arm");
    };
    let Shape::Auto(root) = &clause.root else {
        panic!("expected AutoAnchor root");
    };
    let Shape::Auto(child_shape) = &root.auto_edges[0].target else {
        panic!("expected child AutoAnchor");
    };
    assert_eq!(
        child_shape.auto_bind,
        CaptureBinding::Named(primary.clone()),
        "primary emit capture must match the grafted child, not parent"
    );
    assert_ne!(
        root.auto_bind,
        CaptureBinding::Named(primary.clone()),
        "parent capture must not alias child primary capture"
    );

    // 2. Two identical unbound BoundBranch::bind_cursor handles grafted onto one parent:
    //    must get distinct handles, zero DuplicateCapture, and deterministic plans.
    let build_twin = || {
        let BoundBranch {
            branch: br_a,
            var: var_a,
        } = BoundBranch::bind_cursor(Branch::child(Selector::ast("ident")));
        let BoundBranch {
            branch: br_b,
            var: var_b,
        } = BoundBranch::bind_cursor(Branch::child(Selector::ast("ident")));
        assert_ne!(
            var_a, var_b,
            "identical BoundBranch::bind_cursor calls must allocate distinct NodeVars"
        );
        Selector::ast("pair")
            .has(br_a.text("first"))
            .has(br_b.text("second"))
            .check(Expr::prop(var_a, Property::Text).ne(Expr::prop(var_b, Property::Text)))
            .emit(var_b)
    };
    let twin_1 = svc.lower(build_twin()).expect("lower twin branches 1");
    let twin_2 = svc.lower(build_twin()).expect("lower twin branches 2");
    assert_eq!(
        twin_1, twin_2,
        "twin identical branches must canonicalize deterministically across independent runs"
    );
    let MatchQueryStage::Present(twin_spec) = twin_1.match_query else {
        panic!("expected single-file match query");
    };
    let RuleArm::Emit {
        clause: twin_clause,
        primary: twin_primary,
        ..
    } = &twin_spec.arms[0]
    else {
        panic!("expected Emit arm");
    };
    let Shape::Auto(twin_root) = &twin_clause.root else {
        panic!("expected AutoAnchor root");
    };
    let Shape::Auto(first_child) = &twin_root.auto_edges[0].target else {
        panic!("expected first child");
    };
    let Shape::Auto(second_child) = &twin_root.auto_edges[1].target else {
        panic!("expected second child");
    };
    assert_ne!(
        first_child.auto_bind, second_child.auto_bind,
        "two identical BoundBranch handles must have distinct canonical captures"
    );
    assert_eq!(
        second_child.auto_bind,
        CaptureBinding::Named(twin_primary.clone())
    );
}

#[test]
fn rejects_exclusions_on_directory_companion_queries() {
    let svc = make_service();
    let dir_with_unless = Query::of(Selector::glob("pkgs/*/").has_file("manifest.cfg"))
        .unless(Selector::glob("pkgs/skip/manifest.cfg").into_selector());
    assert_eq!(
        svc.lower(dir_with_unless),
        Err(ArenaLowerError::UnsupportedDirectoryExclusion),
        "directory companion queries must explicitly reject .unless(...) exclusions"
    );
}

#[test]
fn post_extract_root_binding_and_root_expr_lower_deterministically() {
    let svc = make_service();
    let build_root_fields = || {
        Query::of(
            Selector::ast("ident")
                .with_field("prop_root", EmitValue::prop(PropRef::text(NodeVar::root())))
                .with_field("expr_root", Expr::text_of(NodeVar::root())),
        )
    };
    let plan_1 = svc.lower(build_root_fields()).expect("lower root fields 1");
    let plan_2 = svc.lower(build_root_fields()).expect("lower root fields 2");
    assert_eq!(
        plan_1, plan_2,
        "unbound selector with PropRef::text(NodeVar::root()) and Expr::text_of(NodeVar::root()) must lower deterministically"
    );
    let build_join = || {
        Query::of(CrossSelector::matching(
            Selector::ast("ident"),
            Selector::ast("ident"),
            MatchKey::same_prop(Property::Text),
        ))
    };
    let join_1 = svc.lower(build_join()).expect("lower same-prop join 1");
    let join_2 = svc.lower(build_join()).expect("lower same-prop join 2");
    assert_eq!(
        join_1, join_2,
        "SameRootProp cross-file join must bind roots deterministically across independent runs"
    );
}

#[test]
fn emit_span_bounds_never_collapse_to_hull_on_positive_or_exclude_arms() {
    let svc = make_service();
    let root = NodeVar::of(1_usize);
    let child = NodeVar::of(2_usize);
    let pos = Selector::ast("pair")
        .bind(root)
        .has(Branch::child(Selector::ast("ident").bind(child)))
        .emit_span(root, root, child);
    let excl = Selector::ast("pair")
        .bind(root)
        .has(Branch::child(Selector::ast("ident").bind(child)))
        .emit_span(root, root, child);
    let spec = lower_single_spec(&svc, Query::of(pos).unless(excl));
    assert_eq!(spec.arms.len(), 2_usize);
    assert!(
        matches!(
            &spec.arms[0],
            RuleArm::Emit {
                extent: EmitExtent::Bounds(EmitBound::Start(s), EmitBound::End(e)),
                ..
            } if s.as_ref() == "_var_1" && e.as_ref() == "_var_2"
        ),
        "EmitTarget::Bounds must preserve EmitExtent::Bounds even when start == primary, got {:?}",
        spec.arms[0]
    );
    assert!(
        matches!(
            &spec.arms[1],
            RuleArm::ExcludeBounds {
                start: EmitBound::Start(s),
                end: EmitBound::End(e),
                ..
            } if s.as_ref() == "_var_1" && e.as_ref() == "_var_2"
        ),
        "EmitTarget::Bounds on .unless(...) must preserve RuleArm::ExcludeBounds even when start == primary, got {:?}",
        spec.arms[1]
    );
}

#[test]
fn expr_only_root_field_binds_root_capture_and_lowers_cleanly() {
    let svc = make_service();
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("root"))],
        language: LanguageName::from("alpha"),
        kinds: vec![
            KindWord::from(String::from("root")),
            KindWord::from(String::from("ident")),
        ],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let query =
        Query::of(Selector::ast("ident").with_field("text", Expr::text_of(NodeVar::root())));
    let lowered_1 = svc
        .lower(query.clone())
        .expect("lower expr-only root field 1");
    let lowered_2 = svc.lower(query).expect("lower expr-only root field 2");
    assert_eq!(lowered_1, lowered_2);
    assert_eq!(lowered_1.extracts.len(), 1_usize);
    let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(Off);
    let qb = qb_factory::new(builder::factory::new(pat, cmp, Off), Off);
    let compiled = qb
        .build_query(&lowered_1, &vocab, Count(2_usize), &[], caps)
        .expect("expr-only NodeVar::root() field must bind _var_0 and compile without unbound-capture rejection");
    assert_eq!(compiled.extract_plan.clauses.len(), 1_usize);
}

#[test]
fn nested_branch_rejects_lang_and_file_glob_constraints() {
    let svc = make_service();
    let nested_lang = Selector::ast("root").has(Branch::child(Selector::lang("missing").any()));
    assert_eq!(
        svc.lower(nested_lang),
        Err(ArenaLowerError::NestedBranchLanguageForbidden)
    );
    let nested_glob = Selector::ast("root").has(Branch::child(Selector::glob("*.rs").ast("ident")));
    assert_eq!(
        svc.lower(nested_glob),
        Err(ArenaLowerError::NestedBranchFileFilterForbidden)
    );
    let overflow_var = Selector::ast("root").bind(NodeVar::of(usize::MAX));
    assert_eq!(
        svc.lower(overflow_var),
        Err(ArenaLowerError::BudgetExceeded)
    );
    let nested_line_inside = Selector::line().has(Branch::prev(Selector::line_inside(["comment"])));
    assert_eq!(
        svc.lower(nested_line_inside),
        Err(ArenaLowerError::NestedBranchLineScopeForbidden)
    );
    let nested_line_outside =
        Selector::line().has(Branch::next(Selector::line_outside(["comment"])));
    assert_eq!(
        svc.lower(nested_line_outside),
        Err(ArenaLowerError::NestedBranchLineScopeForbidden)
    );
}

#[test]
fn root_var_resolves_in_check_predicates_and_disjunctions_for_unbound_and_bound_roots() {
    let svc = make_service();
    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("root"))],
        language: LanguageName::from("alpha"),
        kinds: vec![
            KindWord::from(String::from("root")),
            KindWord::from(String::from("ident")),
        ],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let pat = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(Off);
    let qb = qb_factory::new(builder::factory::new(pat, cmp, Off), Off);
    let compile_match = |query: Query| {
        let expected_alts = query.exclusions.len();
        let spec = lower_single_spec(&svc, query);
        let plan = qb
            .build_match(&spec, &vocab, Count(2_usize), caps)
            .expect("root check query must compile cleanly");
        assert_eq!(plan.alternatives.len(), expected_alts);
    };

    // 1. Unbound root + foldable `.check(Expr::text_of(NodeVar::root()).eq(...))`
    compile_match(Query::of(
        Selector::ast("ident").check(Expr::text_of(NodeVar::root()).eq(Expr::text("alpha"))),
    ));

    // 2. Unbound root + residual `.check(Expr::text_of(NodeVar::root()).lower().eq(...))`
    compile_match(Query::of(
        Selector::ast("ident").check(
            Expr::text_of(NodeVar::root())
                .lower()
                .eq(Expr::text("alpha")),
        ),
    ));

    // 3. Unbound root + `.check_any(...)` disjunction referencing `NodeVar::root()`
    compile_match(Query::of(Selector::ast("ident").check_any(Cond::any_of([
        vec![
            Expr::text_of(NodeVar::root())
                .lower()
                .eq(Expr::text("alpha")),
        ],
        vec![
            Expr::text_of(NodeVar::root())
                .lower()
                .eq(Expr::text("beta")),
        ],
    ]))));

    // 4. Explicitly bound root (auto var) + `.check(Expr::text_of(NodeVar::root()).lower().eq(...))`
    let BoundSelector {
        selector: bound_sel,
        var: bound_var,
    } = BoundSelector::bind_cursor(Selector::ast("ident"));
    compile_match(Query::of(
        bound_sel
            .check(
                Expr::text_of(NodeVar::root())
                    .lower()
                    .eq(Expr::text("alpha")),
            )
            .emit(bound_var),
    ));

    // 5. Bound root + `emit_span(v, NodeVar::root(), v)` across positive, `.unless`, and `.with_field`
    let explicit = NodeVar::of(7_usize);
    let pos_bounds =
        Selector::ast("ident")
            .bind(explicit)
            .emit_span(explicit, NodeVar::root(), explicit);
    compile_match(Query::of(pos_bounds.clone()));
    compile_match(
        Query::of(Selector::ast("ident")).unless(Selector::ast("ident").bind(explicit).emit_span(
            explicit,
            NodeVar::root(),
            explicit,
        )),
    );
    let proj_multi = svc
        .lower(Query::of(
            pos_bounds.with_field("k", Expr::text_of(NodeVar::root())),
        ))
        .expect("projected bound-root emit_span must lower cleanly");
    assert_eq!(proj_multi.extracts.len(), 1_usize);
    assert_eq!(
        proj_multi.extracts[0].extent,
        EmitExtent::Bounds(
            EmitBound::Start(explicit.capture_name()),
            EmitBound::End(explicit.capture_name()),
        )
    );

    // 6. Bound root + `SuppressionPolicy::Scoped` referencing `NodeVar::root()` rewrites scope binding
    let scoped_plain = lower_single_spec(
        &svc,
        Query::of(
            Selector::ast("ident")
                .bind(explicit)
                .suppress_scoped_on("rule-a", NodeVar::root()),
        ),
    );
    let RuleArm::Emit { suppression, .. } = &scoped_plain.arms[0] else {
        panic!("expected emit arm");
    };
    assert_eq!(
        suppression,
        &SuppressionPolicy::Scoped {
            argument: DirectiveArg::from("rule-a"),
            scope: SuppressionScope::Binding(explicit.capture_name()),
        }
    );
    let scoped_proj = svc
        .lower(Query::of(
            Selector::ast("ident")
                .bind(explicit)
                .suppress_scoped_on("rule-a", NodeVar::root())
                .with_field("k", Expr::text("v")),
        ))
        .expect("projected scoped suppression on bound root must lower cleanly");
    assert_eq!(
        scoped_proj.extracts[0].suppression,
        SuppressionPolicy::Scoped {
            argument: DirectiveArg::from("rule-a"),
            scope: SuppressionScope::Binding(explicit.capture_name()),
        }
    );

    // 7. Non-root node binding `NodeVar::root()` fails consistently across plain, exclusion, and projected queries
    let bad_child =
        Selector::ast("root").has(Branch::child(Selector::ast("ident").bind(NodeVar::root())));
    assert_eq!(
        svc.lower(Query::of(bad_child.clone())),
        Err(ArenaLowerError::NonRootNodeRootBindingForbidden)
    );
    assert_eq!(
        svc.lower(Query::of(Selector::ast("root")).unless(bad_child.clone())),
        Err(ArenaLowerError::NonRootNodeRootBindingForbidden)
    );
    assert_eq!(
        svc.lower(Query::of(bad_child.with_field("k", Expr::text("v")))),
        Err(ArenaLowerError::NonRootNodeRootBindingForbidden)
    );
}

#[test]
fn scoped_node_var_with_max_scope_never_collides_with_auto_vars_and_syntax_fact_all_matches_catalog()
 {
    let v1 = NodeVar::scoped(CountInput(usize::MAX), CountInput(1_usize));
    let v2 = NodeVar::scoped(CountInput(usize::MAX), CountInput(2_usize));
    assert_ne!(v1, v2);
    assert_ne!(v1.capture_name(), v2.capture_name());
    assert!(v1.capture_name().as_ref().starts_with("_m"));
    assert!(v2.capture_name().as_ref().starts_with("_m"));

    let svc = make_service();
    let sel = Selector::ast("root")
        .bind(v1)
        .has(Branch::child(Selector::ast("ident").bind(v2)))
        .check(Expr::text_of(v1).lower().eq(Expr::text_of(v2).lower()))
        .emit(v1);
    let spec = lower_single_spec(&svc, sel);
    let RuleArm::Emit {
        clause, primary, ..
    } = &spec.arms[0]
    else {
        panic!("expected emit arm");
    };
    assert_eq!(primary, &v1.capture_name());
    assert_eq!(clause.conditions.len(), 1_usize);
    assert_ne!(clause.conditions[0].lhs, clause.conditions[0].rhs);

    let all: [SyntaxFact; 41] = SyntaxFact::ALL;
    assert_eq!(all.len(), SyntaxProperty::ALL.len());
    for (&fact, &expected) in all.iter().zip(SyntaxProperty::ALL.iter()) {
        assert_eq!(SyntaxProperty::from(fact), expected);
    }
}

#[test]
fn stage_two_deduplicates_identical_arms_and_enforces_exclusion_expansion_budget() {
    let svc = make_service();
    let s = Selector::contents();
    let mut matches: Vec<Arm> = (0_usize..200_usize).map(|_| Arm::from(s.clone())).collect();
    matches.push(Arm::from(CountSelector::count_by(
        s.clone(),
        PropRef::of(NodeVar::root(), Property::File),
        CountPred::gt(0_usize),
    )));
    let mut query = Query::all(matches);
    for _ in 0_usize..200_usize {
        query = query.unless(s.clone());
    }
    let lowered = svc
        .lower(query)
        .expect("200x identical positives and exclusions must collapse before Stage-2 expansion");
    assert!(matches!(lowered.match_query, MatchQueryStage::Absent));
    assert_eq!(lowered.compares.len(), 2_usize);
    assert_eq!(lowered.extracts.len(), 3_usize);

    let count_not_exists = |root: &ComparePredSpec| -> usize {
        let mut stack = vec![root];
        let mut count = 0_usize;
        while let Some(pred) = stack.pop() {
            match pred {
                ComparePredSpec::NotExists { .. } => count += 1_usize,
                ComparePredSpec::And(lhs, rhs) | ComparePredSpec::Or(lhs, rhs) => {
                    stack.push(lhs);
                    stack.push(rhs);
                }
                ComparePredSpec::True
                | ComparePredSpec::Compare { .. }
                | ComparePredSpec::Count { .. }
                | ComparePredSpec::Exists { .. }
                | ComparePredSpec::Cyclic { .. }
                | ComparePredSpec::ReachableCount { .. } => {}
            }
        }
        count
    };
    let total_not_exists: usize = lowered
        .compares
        .iter()
        .map(|cmp| count_not_exists(&cmp.compare_predicate))
        .sum();
    assert_eq!(total_not_exists, 2_usize);

    // 65 distinct positives * 65 distinct exclusions = 4,225 > MAX_STAGE2_EXCLUSION_PAIRS (4,096) -> BudgetExceeded!
    let mut distinct_matches: Vec<Arm> = (0_usize..64_usize)
        .map(|i| Arm::from(Selector::contents().text(format!("pos_{i}"))))
        .collect();
    distinct_matches.push(Arm::from(CountSelector::count_by(
        Selector::contents().text("pos_group"),
        PropRef::of(NodeVar::root(), Property::File),
        CountPred::gt(0_usize),
    )));
    let mut huge = Query::all(distinct_matches);
    for i in 0_usize..65_usize {
        huge = huge.unless(Selector::contents().text(format!("excl_{i}")));
    }
    assert_eq!(svc.lower(huge), Err(ArenaLowerError::BudgetExceeded));
}
