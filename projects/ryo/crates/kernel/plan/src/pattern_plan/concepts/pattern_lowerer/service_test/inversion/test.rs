//! Unit tests verifying sound `Up-Then-Fan-Out` root inversion and edge cases.

use super::super as parent;
use crate::compare_plan::concepts::compare_lowerer;
use crate::pattern_lower;
use crate::pattern_plan::concepts::pattern_lowerer::factory;
use crate::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EmissionPolicy, MatchExtent, MatchPlan, MatchProperty,
    MatchValue, Navigation, PolicyScope, Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use crate::query_builder::concepts::builder as builder_core;
use crate::query_builder::errors::QueryBuildError;
use crate::query_builder::factory as qb_factory;
use crate::query_builder::interface::QueryBuilderServicePort as _;
use crate::query_builder::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, EmitExtent, QueryClause, QueryEdgeKeySpec, QuerySpec,
    RuleArm,
};
use crate::query_builder::types::{
    BranchCount, ContextAxis, ContextPath, FactCondition, FactExpr, FactProperty, NodeTest,
};
use crate::query_builder::types::{
    FactInlineTest, OrderComparison, SuppressionPolicy, SuppressionScope,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    FieldCode, FieldWord, GrammarClosure, KindBits, KindVocabulary, KindWord, LanguageName,
    MultiValuedFields, ProviderCapabilities, SyntaxProperty,
};
use ryo_relations::table::types::Count;

fn tree_vocab() -> (KindVocabulary, Count) {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: [
            "doc",
            "wrapper",
            "container",
            "entry",
            "leaf",
            "branch",
            "stop",
            "punct",
        ]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec(),
        fields: ["", "key", "value", "params", "single"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    };
    (vocabulary, Count(7))
}

fn named(kind: &str, bind: &str) -> AutoAnchor {
    let mut node = AutoAnchor::kind(kind);
    node.auto_bind = CaptureBinding::Named(bind.into());
    node
}

fn build_spec(
    spec: &QuerySpec,
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
) -> Result<MatchPlan, QueryBuildError> {
    let pat = pattern_lower::factory::new(factory::new(Off), Off);
    let cmp = compare_lowerer::factory::new(Off);
    let builder = qb_factory::new(builder_core::factory::new(pat, cmp, Off), Off);
    builder.build_match(spec, vocabulary, node_count, capabilities)
}

fn build_ok(
    spec: &QuerySpec,
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
    context: &str,
) -> MatchPlan {
    match build_spec(spec, vocabulary, node_count, capabilities) {
        Ok(plan) => plan,
        Err(err) => panic!("{context}: unexpected fault {err:?}"),
    }
}

fn after_edge_on<'a>(shape: &'a StructuralMatch, context: &str) -> &'a StructuralEdge {
    match shape
        .edges
        .iter()
        .find(|edge| edge.navigation == Navigation::After)
    {
        Some(edge) => edge,
        None => panic!("{context}: missing Navigation::After edge"),
    }
}

fn capture_for_kind(root: &StructuralMatch, wanted: KindBits) -> CaptureMode {
    let mut stack = vec![root];
    while let Some(cur) = stack.pop() {
        if cur.kinds == [wanted] {
            return cur.capture;
        }
        stack.extend(cur.edges.iter().rev().map(|edge| &edge.target));
    }
    CaptureMode::Local
}

fn static_name_eq(value: &str) -> NodeTest {
    NodeTest::Fact(FactInlineTest::Text {
        property: SyntaxProperty::StaticName,
        comparison: OrderComparison::Equal,
        value: value.into(),
    })
}

fn start_of(capture: &str) -> FactExpr {
    FactExpr::read(capture, FactProperty::Start)
}

#[test]
fn inverts_parent_up_then_fan_out_and_preserves_slots_extent_and_policy() {
    let (vocabulary, node_count) = tree_vocab();
    let caps = parent::default_caps(MultiValuedFields::EMPTY);

    let mut sib = named("entry", "sib");
    sib.auto_tests = vec![static_name_eq("type")];
    let mut container = named("container", "c");
    container.auto_edges = vec![ContextEdge::direct(ContextAxis::Child, sib)];

    let mut entry = named("entry", "e");
    entry.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Field("key".into()), named("leaf", "k")),
        ContextEdge::direct(ContextAxis::Parent, container),
    ];

    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause {
            conditions: vec![
                FactCondition::ne(
                    FactExpr::fact("e", SyntaxProperty::StaticName),
                    FactExpr::literal("skip"),
                ),
                FactCondition::lt(start_of("c"), start_of("k")),
            ],
            ..QueryClause::matching(entry)
        },
        primary: "k".into(),
        extent: EmitExtent::Keyed("e".into()),
        suppression: SuppressionPolicy::Scoped {
            argument: "allow-item".into(),
            scope: SuppressionScope::Binding("c".into()),
        },
    });
    let plan = build_ok(&spec, &vocabulary, node_count, caps, "inverted plan");
    let clause = &plan.first;

    assert_eq!(clause.root.kinds, [KindBits::from(2_u16)]);
    assert_eq!(clause.root.edges.len(), 2);
    assert_eq!(clause.root.edges[0].navigation, Navigation::Child);
    assert_eq!(clause.root.edges[1].navigation, Navigation::Child);
    assert_eq!(clause.root.edges[1].seal, Seal::Exists);
    assert_eq!(clause.root.edges[1].target.kinds, [KindBits::from(3_u16)]);
    assert_eq!(
        capture_for_kind(&clause.root, KindBits::from(4_u16)),
        CaptureMode::Project
    );
    assert_eq!(
        clause.root.edges[1].target.capture,
        CaptureMode::Operand(Count(1))
    );
    assert!(
        clause.root.edges[1]
            .target
            .tests
            .iter()
            .any(|test| matches!(
                test,
                StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Unequal,
                    ..
                }
            )),
        "Exists-only single-slot StaticName predicate should be promoted onto entry.tests"
    );
    assert_eq!(clause.root.capture, CaptureMode::Operand(Count(2)));
    assert_eq!(clause.extent, MatchExtent::Keyed(Count(1)));
    assert_eq!(clause.conditions.len(), 1);
    assert!(matches!(
        (&clause.conditions[0].left, &clause.conditions[0].right),
        (
            MatchValue::Read(Count(2), MatchProperty::Start),
            MatchValue::Read(Count(0), MatchProperty::Start),
        )
    ));
    assert!(matches!(
        &clause.suppression,
        EmissionPolicy::Suppress(req) if req.owner == PolicyScope::Binding(Count(2))
    ));
}

#[test]
fn inverts_multi_hop_parent_chain_all_the_way_to_grammar_root() {
    let (vocabulary, node_count) = tree_vocab();
    let caps = parent::default_caps(MultiValuedFields::EMPTY);

    let mut wrapper = AutoAnchor::kind("wrapper");
    wrapper.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Parent,
        AutoAnchor::kind("doc"),
    )];
    let mut container = AutoAnchor::kind("container");
    container.auto_edges = vec![ContextEdge::direct(ContextAxis::Parent, wrapper)];
    let mut entry = named("entry", "e");
    entry.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Field("key".into()), named("leaf", "k")),
        ContextEdge::direct(ContextAxis::Parent, container),
    ];

    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause {
            conditions: vec![FactCondition::eq(
                FactExpr::fact("e", SyntaxProperty::StaticName),
                FactExpr::literal("info"),
            )],
            ..QueryClause::matching(entry)
        },
        primary: "k".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let plan = build_ok(
        &spec,
        &vocabulary,
        node_count,
        caps,
        "inverted parent chain",
    );
    let root = &plan.first.root;
    assert_eq!(root.kinds, [KindBits::from(0_u16)]);
    assert_eq!(root.edges.len(), 1);
    assert_eq!(root.edges[0].navigation, Navigation::Child);
    let wrapper_node = &root.edges[0].target;
    assert_eq!(wrapper_node.kinds, [KindBits::from(1_u16)]);
    let container_node = &wrapper_node.edges[0].target;
    assert_eq!(container_node.kinds, [KindBits::from(2_u16)]);
    let entry_node = &container_node.edges[0].target;
    assert_eq!(entry_node.kinds, [KindBits::from(3_u16)]);
    assert_eq!(
        entry_node.capture,
        CaptureMode::Local,
        "dead Operand capture must be demoted to Local after single-slot Fact promotion"
    );
    assert!(
        entry_node.tests.iter().any(|test| matches!(
            test,
            StructuralTest::Fact {
                property: SyntaxProperty::StaticName,
                comparison: Comparison::Equal,
                ..
            }
        )),
        "promoted StaticName predicate must reside on entry_node.tests"
    );
    assert!(plan.first.conditions.is_empty());
    assert_eq!(
        entry_node.edges[0].navigation,
        Navigation::Field(FieldCode(1))
    );
    assert_eq!(entry_node.edges[0].target.capture, CaptureMode::Project);
}

#[test]
fn inverts_two_hop_parent_chain_to_selective_non_root_container() {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("program"))],
        language: LanguageName::from(String::from("unit")),
        kinds: [
            "program",
            "assignment-expression",
            "array-expression",
            "identifier",
        ]
        .map(|word| KindWord::from(word.to_owned()))
        .to_vec(),
        fields: ["", "left", "right"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    };
    let node_count = Count(4);
    let caps = parent::default_caps(MultiValuedFields::EMPTY);

    // Shape mimicking eslint.no-self-assign:
    // identifier -> parent(array-expression) -> parent(assignment-expression) -> field(left, ...)
    let mut assign = AutoAnchor::kind("assignment-expression");
    assign.auto_edges = vec![
        ContextEdge::direct(
            ContextAxis::Field("left".into()),
            AutoAnchor::kind("array-expression"),
        ),
        ContextEdge::direct(
            ContextAxis::Field("right".into()),
            AutoAnchor::kind("array-expression"),
        ),
    ];
    let mut arr = AutoAnchor::kind("array-expression");
    arr.auto_edges = vec![ContextEdge::direct(ContextAxis::Parent, assign)];
    let mut ident = named("identifier", "id");
    ident.auto_edges = vec![ContextEdge::direct(ContextAxis::Parent, arr)];

    let spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(ident),
        primary: "id".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let plan = build_ok(
        &spec,
        &vocabulary,
        node_count,
        caps,
        "2-hop non-root parent chain inversion",
    );
    let root = &plan.first.root;
    // Root inverted all 2 hops to assignment-expression (kind 1), NOT array-expression (2) or identifier (3)!
    assert_eq!(root.kinds, [KindBits::from(1_u16)]);
    assert_eq!(root.edges.len(), 3);
    assert_eq!(root.edges[0].navigation, Navigation::Field(FieldCode(1)));
    assert_eq!(root.edges[1].navigation, Navigation::Field(FieldCode(2)));
    assert_eq!(root.edges[2].navigation, Navigation::Child);
    let arr_node = &root.edges[2].target;
    assert_eq!(arr_node.kinds, [KindBits::from(2_u16)]);
    assert_eq!(arr_node.edges.len(), 1);
    assert_eq!(arr_node.edges[0].navigation, Navigation::Child);
    let id_node = &arr_node.edges[0].target;
    assert_eq!(id_node.kinds, [KindBits::from(3_u16)]);
    assert_eq!(id_node.capture, CaptureMode::Project);
}

#[test]
fn inverts_sibling_range_container_and_preserves_inferred_and_explicit_edge_keys() {
    let (vocabulary, node_count) = tree_vocab();
    let caps = parent::default_caps(MultiValuedFields::EMPTY);

    let mut p1 = named("entry", "p1");
    p1.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Field("key".into()),
        named("leaf", "n"),
    )];
    let mut after_explicit = ContextEdge::direct(ContextAxis::After, p1.clone());
    after_explicit.seal = BranchCount::Last;
    after_explicit.key = QueryEdgeKeySpec::By {
        sibling: "p1".into(),
        owner: "p2".into(),
        property: FactProperty::Fact(SyntaxProperty::StaticName),
    };
    let mut p2 = named("entry", "p2");
    p2.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Parent, AutoAnchor::kind("container")),
        after_explicit,
        ContextEdge::direct(ContextAxis::Field("key".into()), named("leaf", "b")),
    ];
    let explicit_spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause {
            conditions: vec![FactCondition::ne(
                FactExpr::fact("p1", SyntaxProperty::StaticName),
                FactExpr::literal("skip"),
            )],
            ..QueryClause::matching(p2)
        },
        primary: "n".into(),
        extent: EmitExtent::Keyed("b".into()),
        suppression: SuppressionPolicy::None,
    });
    let plan = build_ok(
        &explicit_spec,
        &vocabulary,
        node_count,
        caps,
        "inverted sibling container",
    );
    let root = &plan.first.root;
    assert_eq!(root.kinds, [KindBits::from(2_u16)]);
    let p2_node = &root.edges[0].target;
    let after_edge = after_edge_on(p2_node, "after edge preserved");
    assert_eq!(after_edge.seal, Seal::Last);
    assert!(matches!(after_edge.key, EdgeKey::Equal { .. }));
    assert_eq!(plan.first.extent, MatchExtent::Keyed(Count(1)));

    let mut p2_inf = named("entry", "p2");
    p2_inf.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Parent, AutoAnchor::kind("container")),
        ContextEdge::direct(ContextAxis::After, p1),
        ContextEdge::direct(ContextAxis::Field("key".into()), named("leaf", "b")),
    ];
    let inferred_spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause {
            conditions: vec![FactCondition::eq(
                FactExpr::fact("n", SyntaxProperty::StaticName),
                FactExpr::fact("b", SyntaxProperty::StaticName),
            )],
            ..QueryClause::matching(p2_inf)
        },
        primary: "n".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let inferred_plan = build_ok(
        &inferred_spec,
        &vocabulary,
        node_count,
        caps,
        "inverted inferred key",
    );
    assert_eq!(inferred_plan.first.root.kinds, [KindBits::from(2_u16)]);
    let after_inf = after_edge_on(&inferred_plan.first.root.edges[0].target, "after edge");
    assert!(matches!(after_inf.key, EdgeKey::Equal { .. }));
}

#[test]
fn inverts_self_acyclic_ancestor_and_blocks_unsafe_ancestors_and_joins() {
    let (mut vocabulary, node_count) = tree_vocab();
    let caps = parent::default_caps(MultiValuedFields::EMPTY);

    let mut flag = named("entry", "flag");
    flag.auto_tests = vec![static_name_eq("spec")];
    let mut anc_container = AutoAnchor::kind("container");
    anc_container.auto_edges = vec![ContextEdge::direct(ContextAxis::Child, flag)];
    let mut anc_doc = AutoAnchor::kind("doc");
    anc_doc.auto_edges = vec![ContextEdge::direct(ContextAxis::Child, anc_container)];
    let mut e_anc = named("entry", "e");
    e_anc.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Field("value".into()), named("leaf", "v")),
        ContextEdge::direct(ContextAxis::Ancestor, anc_doc.clone()),
    ];
    let anc_spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause {
            conditions: vec![FactCondition::ne(
                FactExpr::fact("e", SyntaxProperty::StaticName),
                FactExpr::literal("skip"),
            )],
            ..QueryClause::matching(e_anc.clone())
        },
        primary: "v".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let anc_plan = build_ok(
        &anc_spec,
        &vocabulary,
        node_count,
        caps,
        "inverted root ancestor",
    );
    assert_eq!(anc_plan.first.root.kinds, [KindBits::from(0_u16)]);
    assert_eq!(
        anc_plan.first.root.edges[1].navigation,
        Navigation::Descendant
    );

    vocabulary.grammar = vec![GrammarClosure {
        root: 5,
        children: vec![3, 4],
        descendants: vec![3, 4],
    }];
    let mut branch_sib = named("entry", "sib");
    branch_sib.auto_tests = vec![static_name_eq("flag")];
    let mut branch = AutoAnchor::kind("branch");
    branch.auto_edges = vec![ContextEdge::direct(ContextAxis::Child, branch_sib)];
    let mut e_branch = named("entry", "e");
    e_branch.auto_edges = vec![ContextEdge::direct(ContextAxis::Ancestor, branch)];
    let acyclic_spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(e_branch),
        primary: "e".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let acyclic_plan = build_ok(
        &acyclic_spec,
        &vocabulary,
        node_count,
        caps,
        "grammar-proven acyclic ancestor",
    );
    assert_eq!(acyclic_plan.first.root.kinds, [KindBits::from(5_u16)]);

    let mut doc_with_c = AutoAnchor::kind("doc");
    doc_with_c.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Child,
        named("container", "c"),
    )];
    let mut first_anc_edge = ContextEdge::direct(ContextAxis::Ancestor, doc_with_c);
    first_anc_edge.seal = BranchCount::First;
    let mut e_first = named("entry", "e");
    e_first.auto_edges = vec![first_anc_edge];

    let mut doc_plain = AutoAnchor::kind("doc");
    doc_plain.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Child,
        AutoAnchor::kind("container"),
    )];
    let mut e_nearest = named("entry", "e");
    e_nearest.auto_edges = vec![ContextEdge::direct(ContextAxis::Nearest, doc_plain.clone())];

    let mut outside_edge = ContextEdge::direct(ContextAxis::Ancestor, doc_plain);
    outside_edge.path = ContextPath::Outside(vec!["stop".into()]);
    let mut e_outside = named("entry", "e");
    e_outside.auto_edges = vec![outside_edge];

    let mut cyclic_sib = named("entry", "sib");
    cyclic_sib.auto_tests = vec![static_name_eq("type")];
    let mut cyclic_container = AutoAnchor::kind("container");
    cyclic_container.auto_edges = vec![ContextEdge::direct(ContextAxis::Child, cyclic_sib.clone())];
    let mut e_cyclic = named("entry", "e");
    e_cyclic.auto_edges = vec![ContextEdge::direct(ContextAxis::Ancestor, cyclic_container)];

    let mut prop = named("entry", "prop");
    prop.auto_tests = vec![NodeTest::Join {
        other: "req".into(),
        other_prop: FactProperty::Fact(SyntaxProperty::StringDecoded),
        self_prop: FactProperty::Fact(SyntaxProperty::StaticName),
        comparison: OrderComparison::Equal,
    }];
    let mut absent_prop = ContextEdge::direct(ContextAxis::Child, prop);
    absent_prop.seal = BranchCount::Absent;
    let mut join_sib = named("entry", "sib");
    join_sib.auto_edges = vec![absent_prop];
    let mut join_container = AutoAnchor::kind("container");
    join_container.auto_edges = vec![ContextEdge::direct(ContextAxis::Child, join_sib)];
    let mut e_join = named("entry", "e");
    e_join.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Field("value".into()), named("leaf", "req")),
        ContextEdge::direct(ContextAxis::Parent, join_container),
    ];

    let mut lit_leaf = named("leaf", "k");
    lit_leaf.auto_tests = vec![NodeTest::Text("example".into())];
    let mut lit_container = AutoAnchor::kind("container");
    lit_container.auto_edges = vec![ContextEdge::direct(ContextAxis::Child, cyclic_sib)];
    let mut e_lit = named("entry", "e");
    e_lit.auto_edges = vec![
        ContextEdge::direct(ContextAxis::Field("key".into()), lit_leaf),
        ContextEdge::direct(ContextAxis::Parent, lit_container),
    ];

    let rejected_uninverted = [
        (
            "first with capture stays uninverted and triggers UpThenFanOutForbidden",
            QuerySpec::of(RuleArm::Emit {
                clause: QueryClause {
                    conditions: vec![FactCondition::lt(start_of("c"), start_of("e"))],
                    ..QueryClause::matching(e_first)
                },
                primary: "e".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        ),
        (
            "nearest stays uninverted and triggers UpThenFanOutForbidden",
            QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(e_nearest),
                primary: "e".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        ),
        (
            "outside ancestor stays uninverted and triggers UpThenFanOutForbidden",
            QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(e_outside),
                primary: "e".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        ),
        (
            "cyclic ancestor stays uninverted and triggers UpThenFanOutForbidden",
            QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(e_cyclic),
                primary: "e".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        ),
        (
            "upper join stays uninverted and triggers UpThenFanOutForbidden",
            QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(e_join),
                primary: "req".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        ),
    ];
    for (label, spec) in &rejected_uninverted {
        assert_eq!(
            build_spec(spec, &vocabulary, node_count, caps),
            Err(QueryBuildError::UpThenFanOutForbidden),
            "{label}"
        );
    }

    let allowed_uninverted = [
        (
            "direct field literal stays on entry",
            QuerySpec::of(RuleArm::Emit {
                clause: QueryClause::matching(e_lit),
                primary: "k".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        ),
        (
            "selective root ancestor stays on entry",
            QuerySpec::of(RuleArm::Emit {
                clause: QueryClause {
                    conditions: vec![FactCondition::eq(
                        FactExpr::fact("e", SyntaxProperty::StaticName),
                        FactExpr::literal("allOf"),
                    )],
                    ..QueryClause::matching(e_anc)
                },
                primary: "v".into(),
                extent: EmitExtent::Primary,
                suppression: SuppressionPolicy::None,
            }),
        ),
    ];
    for (label, spec) in &allowed_uninverted {
        let plan = build_ok(spec, &vocabulary, node_count, caps, label);
        assert_eq!(plan.first.root.kinds, [KindBits::from(3_u16)], "{label}");
    }

    let mut bad_doc = AutoAnchor::kind("doc");
    bad_doc.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Contains,
        AutoAnchor::kind("leaf"),
    )];
    let mut e_bad = named("entry", "e");
    e_bad.auto_edges = vec![ContextEdge::direct(ContextAxis::Ancestor, bad_doc)];
    let bad_spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause::matching(e_bad),
        primary: "e".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    assert!(matches!(
        build_spec(&bad_spec, &vocabulary, node_count, caps),
        Err(QueryBuildError::Pattern(_))
    ));

    let multi_caps = parent::default_caps(MultiValuedFields::EMPTY | FieldCode::from(3_u16));
    let mut multi_container = AutoAnchor::kind("container");
    multi_container.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Field("params".into()),
        named("leaf", "n"),
    )];
    let mut e_multi = named("entry", "e");
    e_multi.auto_edges = vec![ContextEdge::direct(ContextAxis::Parent, multi_container)];
    let multi_spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause {
            conditions: vec![FactCondition::lt(start_of("n"), start_of("e"))],
            ..QueryClause::matching(e_multi)
        },
        primary: "n".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    assert_eq!(
        build_spec(&multi_spec, &vocabulary, node_count, multi_caps),
        Err(QueryBuildError::UpThenFanOutForbidden),
        "multi-valued exporting axis blocks inversion and triggers UpThenFanOutForbidden"
    );

    let mut single_container = AutoAnchor::kind("container");
    single_container.auto_edges = vec![ContextEdge::direct(
        ContextAxis::Field("single".into()),
        named("leaf", "n"),
    )];
    let mut e_single = named("entry", "e");
    e_single.auto_edges = vec![ContextEdge::direct(ContextAxis::Parent, single_container)];
    let single_spec = QuerySpec::of(RuleArm::Emit {
        clause: QueryClause {
            conditions: vec![FactCondition::lt(start_of("n"), start_of("e"))],
            ..QueryClause::matching(e_single)
        },
        primary: "n".into(),
        extent: EmitExtent::Primary,
        suppression: SuppressionPolicy::None,
    });
    let single_plan = build_ok(
        &single_spec,
        &vocabulary,
        node_count,
        multi_caps,
        "single-valued exporting field inverts",
    );
    assert_eq!(single_plan.first.root.kinds, [KindBits::from(2_u16)]);
}

#[test]
fn build_vocab_index_preserves_duplicate_node_root_spellings_and_excludes_tokens() {
    let mut vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: ["doc", "container", "entry", "doc", "doc"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: vec![FieldWord::from(String::new())],
        fixed: Vec::new(),
    };
    let node_count = Count(4);
    let idx =
        crate::pattern_plan::concepts::pattern_lowerer::service::invert_facts_root_kinds_for_test(
            &vocabulary,
            node_count,
        );
    assert!(idx.contains(&KindBits::from(0_u16)));
    assert!(idx.contains(&KindBits::from(3_u16)));
    assert!(
        !idx.contains(&KindBits::from(4_u16)),
        "token kind at index >= node_count must not be treated as a grammar root"
    );
    vocabulary.roots.clear();
    let empty =
        crate::pattern_plan::concepts::pattern_lowerer::service::invert_facts_root_kinds_for_test(
            &vocabulary,
            node_count,
        );
    assert!(empty.is_empty());
}
