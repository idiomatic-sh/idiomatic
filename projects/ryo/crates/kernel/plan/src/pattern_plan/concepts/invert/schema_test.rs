//! Unit tests verifying sound `Up-Then-Fan-Out` root inversion and edge cases.

use crate::pattern_plan::interface::PatternPlanServicePort;
use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EmissionPolicy, MatchExtent, MatchPlan, MatchProperty, MatchValue,
    Navigation, PatternFault, PolicyScope, Seal, StructuralEdge, StructuralMatch,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldWord,
    GrammarClosure, KindVocabulary, KindWord, LanguageName, MultiValuedFields,
    ProviderCapabilities, RawNameNormalization, StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::description::types::{FieldCode, KindBits};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_table::table::types::Count;

/// Construct a pattern planner backed by the standard RyoQL parser.
fn planner() -> impl PatternPlanServicePort {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    crate::factory::new(
        ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off),
        Off,
    )
}

/// Construct default capabilities with all properties enabled.
fn caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Build a generic hierarchical vocabulary with node kinds, a file root, fields, and tokens.
fn tree_vocab() -> (KindVocabulary, Count) {
    let vocabulary = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from(String::from("doc"))],
        language: LanguageName::from(String::from("unit")),
        kinds: [
            "doc",       // 0 (grammar root)
            "wrapper",   // 1
            "container", // 2
            "entry",     // 3
            "leaf",      // 4
            "branch",    // 5
            "stop",      // 6
            "punct",     // 7 (token)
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

/// Lower a query fixture or fail the test with diagnostic context.
fn lower_ok(
    plan_svc: &impl PatternPlanServicePort,
    query: &str,
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
    context: &str,
) -> MatchPlan {
    match plan_svc.lower_with_capabilities(query.into(), vocabulary, node_count, capabilities) {
        Ok(plan) => plan,
        Err(err) => panic!("{context}: unexpected fault {err:?}"),
    }
}

/// Find the first `Navigation::After` edge on `shape` or fail the test.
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

/// Find the capture mode of the first shape in `root` whose kinds equal `[wanted]`.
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

#[test]
fn inverts_parent_up_then_fan_out_and_preserves_slots_extent_and_policy() {
    let plan_svc = planner();
    let (vocabulary, node_count) = tree_vocab();
    let query = r#"
        match e: entry {
            key: k: leaf,
            parent c: container {
                exists has sib: entry where sib.static_name = "type"
            }
        } where e.static_name != "skip" and c.start < k.start;
        emit keyed(k, e) suppress attributes("allow-item", c);
    "#;
    let plan = lower_ok(
        &plan_svc,
        query,
        &vocabulary,
        node_count,
        caps(),
        "inverted plan",
    );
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
    assert_eq!(clause.root.capture, CaptureMode::Operand(Count(2)));

    assert_eq!(clause.extent, MatchExtent::Keyed(Count(1)));
    assert_eq!(clause.conditions.len(), 2);
    assert!(matches!(
        &clause.conditions[0].left,
        MatchValue::Read(Count(1), MatchProperty::Fact(_))
    ));
    assert!(matches!(
        (&clause.conditions[1].left, &clause.conditions[1].right),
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
    let plan_svc = planner();
    let (vocabulary, node_count) = tree_vocab();
    let query = r#"
        match e: entry {
            key: k: leaf,
            parent container {
                parent wrapper {
                    parent doc
                }
            }
        } where e.static_name = "info";
        emit k;
    "#;
    let plan = lower_ok(
        &plan_svc,
        query,
        &vocabulary,
        node_count,
        caps(),
        "inverted parent chain",
    );
    let root = &plan.first.root;

    assert_eq!(root.kinds, [KindBits::from(0_u16)]);
    assert_eq!(root.edges.len(), 1);
    assert_eq!(root.edges[0].navigation, Navigation::Child);
    let wrapper = &root.edges[0].target;
    assert_eq!(wrapper.kinds, [KindBits::from(1_u16)]);
    assert_eq!(wrapper.edges[0].navigation, Navigation::Child);
    let container = &wrapper.edges[0].target;
    assert_eq!(container.kinds, [KindBits::from(2_u16)]);
    assert_eq!(container.edges[0].navigation, Navigation::Child);
    let entry = &container.edges[0].target;
    assert_eq!(entry.kinds, [KindBits::from(3_u16)]);
    assert_eq!(entry.capture, CaptureMode::Operand(Count(1)));
    assert_eq!(entry.edges.len(), 1);
    assert_eq!(entry.edges[0].navigation, Navigation::Field(FieldCode(1)));
    assert_eq!(entry.edges[0].target.capture, CaptureMode::Project);
}

#[test]
fn inverts_sibling_range_container_and_preserves_inferred_and_explicit_edge_keys() {
    let plan_svc = planner();
    let (vocabulary, node_count) = tree_vocab();
    let query = r#"
        match p2: entry {
            parent container,
            last after p1: entry { key: n: leaf } by static_name,
            key: b: leaf
        } where p1.static_name != "skip";
        emit keyed(n, b);
    "#;
    let plan = lower_ok(
        &plan_svc,
        query,
        &vocabulary,
        node_count,
        caps(),
        "inverted sibling container",
    );
    let root = &plan.first.root;

    assert_eq!(root.kinds, [KindBits::from(2_u16)]);
    assert_eq!(root.edges.len(), 1);
    assert_eq!(root.edges[0].navigation, Navigation::Child);
    let p2 = &root.edges[0].target;
    assert_eq!(p2.kinds, [KindBits::from(3_u16)]);
    let after_edge = after_edge_on(p2, "after edge preserved");
    assert_eq!(after_edge.seal, Seal::Last);
    assert!(matches!(after_edge.key, EdgeKey::Equal { .. }));
    assert_eq!(
        after_edge.target.edges[0].target.capture,
        CaptureMode::Project
    );
    assert_eq!(plan.first.extent, MatchExtent::Keyed(Count(1)));

    let inferred_query = "
        match p2: entry {
            parent container,
            after p1: entry { key: n: leaf },
            key: b: leaf
        } where n.static_name = b.static_name;
        emit n;
    ";
    let inferred_plan = lower_ok(
        &plan_svc,
        inferred_query,
        &vocabulary,
        node_count,
        caps(),
        "inverted inferred key",
    );
    assert_eq!(inferred_plan.first.root.kinds, [KindBits::from(2_u16)]);
    let p2_inf = &inferred_plan.first.root.edges[0].target;
    let after_inf = after_edge_on(p2_inf, "after edge");
    assert!(matches!(after_inf.key, EdgeKey::Equal { .. }));
}

#[test]
fn inverts_self_acyclic_ancestor_and_zero_capture_first_ancestor() {
    let plan_svc = planner();
    let (mut vocabulary, node_count) = tree_vocab();
    let anc_query = r#"
        match e: entry {
            value: v: leaf,
            ancestor doc {
                has container {
                    exists has flag: entry where flag.static_name = "spec"
                }
            }
        } where e.static_name != "skip";
        emit v;
    "#;
    let anc_plan = lower_ok(
        &plan_svc,
        anc_query,
        &vocabulary,
        node_count,
        caps(),
        "inverted root ancestor",
    );
    assert_eq!(anc_plan.first.root.kinds, [KindBits::from(0_u16)]);
    assert_eq!(anc_plan.first.root.edges.len(), 2);
    assert_eq!(
        anc_plan.first.root.edges[1].navigation,
        Navigation::Descendant
    );
    assert_eq!(
        anc_plan.first.root.edges[1].target.kinds,
        [KindBits::from(3_u16)]
    );
    assert_eq!(
        capture_for_kind(&anc_plan.first.root, KindBits::from(4_u16)),
        CaptureMode::Project
    );

    let first_zero_cap = r#"
        match e: entry {
            first ancestor doc {
                has container {
                    exists has flag: entry where flag.static_name = "spec"
                }
            }
        };
        emit e;
    "#;
    let first_plan = lower_ok(
        &plan_svc,
        first_zero_cap,
        &vocabulary,
        node_count,
        caps(),
        "first zero-cap root ancestor",
    );
    assert_eq!(first_plan.first.root.kinds, [KindBits::from(0_u16)]);
    assert_eq!(
        first_plan.first.root.edges[1].navigation,
        Navigation::Descendant
    );

    vocabulary.grammar = vec![GrammarClosure {
        root: 5,
        children: vec![3, 4],
        descendants: vec![3, 4],
    }];
    let acyclic_non_root = r#"
        match e: entry {
            ancestor branch {
                has sib: entry where sib.static_name = "flag"
            }
        };
        emit e;
    "#;
    let acyclic_plan = lower_ok(
        &plan_svc,
        acyclic_non_root,
        &vocabulary,
        node_count,
        caps(),
        "grammar-proven acyclic ancestor inverts",
    );
    assert_eq!(acyclic_plan.first.root.kinds, [KindBits::from(5_u16)]);
    assert_eq!(
        acyclic_plan.first.root.edges[1].navigation,
        Navigation::Descendant
    );
}

#[test]
fn blocks_unsafe_nearest_first_capture_outside_cyclic_and_banned_ancestors() {
    let plan_svc = planner();
    let (vocabulary, node_count) = tree_vocab();

    let first_with_cap = "
        match e: entry {
            first ancestor doc {
                has c: container
            }
        } where c.start < e.start;
        emit e;
    ";
    let first_cap_plan = lower_ok(
        &plan_svc,
        first_with_cap,
        &vocabulary,
        node_count,
        caps(),
        "first with capture stays uninverted",
    );
    assert_eq!(first_cap_plan.first.root.kinds, [KindBits::from(3_u16)]);
    assert_eq!(
        first_cap_plan.first.root.edges[0].navigation,
        Navigation::Ancestor
    );

    let nearest_query = "
        match e: entry {
            nearest doc {
                has container
            }
        };
        emit e;
    ";
    let nearest_plan = lower_ok(
        &plan_svc,
        nearest_query,
        &vocabulary,
        node_count,
        caps(),
        "nearest stays uninverted",
    );
    assert_eq!(nearest_plan.first.root.kinds, [KindBits::from(3_u16)]);
    assert_eq!(
        nearest_plan.first.root.edges[0].navigation,
        Navigation::Nearest
    );

    let outside_query = "
        match e: entry {
            ancestor outside(stop) doc {
                has container
            }
        };
        emit e;
    ";
    let outside_plan = lower_ok(
        &plan_svc,
        outside_query,
        &vocabulary,
        node_count,
        caps(),
        "outside ancestor stays uninverted",
    );
    assert_eq!(outside_plan.first.root.kinds, [KindBits::from(3_u16)]);
    assert_eq!(
        outside_plan.first.root.edges[0].navigation,
        Navigation::Ancestor
    );

    let cyclic_query = r#"
        match e: entry {
            ancestor container {
                has sib: entry where sib.static_name = "type"
            }
        };
        emit e;
    "#;
    let cyclic_plan = lower_ok(
        &plan_svc,
        cyclic_query,
        &vocabulary,
        node_count,
        caps(),
        "cyclic ancestor stays uninverted",
    );
    assert_eq!(cyclic_plan.first.root.kinds, [KindBits::from(3_u16)]);

    let banned = "match e: entry { ancestor doc { contains leaf } }; emit e;";
    assert!(matches!(
        plan_svc.lower_with_capabilities(banned.into(), &vocabulary, node_count, caps()),
        Err(PatternFault::Element)
    ));
}

#[test]
fn preserves_soundness_for_cross_subtree_joins_and_export_axes() {
    let plan_svc = planner();
    let (vocabulary, node_count) = tree_vocab();

    let upper_join = "
        match e: entry {
            value: req: leaf,
            parent container {
                has sib: entry {
                    not exists has prop: entry where prop.static_name = req.string_decoded
                }
            }
        };
        emit req;
    ";
    let upper_join_plan = lower_ok(
        &plan_svc,
        upper_join,
        &vocabulary,
        node_count,
        caps(),
        "upper join stays uninverted",
    );
    assert_eq!(upper_join_plan.first.root.kinds, [KindBits::from(3_u16)]);

    let root_join = r#"
        match e: entry {
            parent c: container {
                exists has sib: entry where sib.static_name = "flag"
            },
            value: v: leaf where v.start = c.start
        };
        emit e;
    "#;
    let root_join_plan = lower_ok(
        &plan_svc,
        root_join,
        &vocabulary,
        node_count,
        caps(),
        "join on parent root capture inverts safely",
    );
    assert_eq!(root_join_plan.first.root.kinds, [KindBits::from(2_u16)]);

    let mut multi_caps = caps();
    multi_caps.multi_valued_fields = MultiValuedFields::EMPTY.with(FieldCode::from(3_u16));
    let multi_export = "
        match e: entry {
            parent container {
                params: n: leaf
            }
        } where n.start < e.start;
        emit n;
    ";
    let multi_plan = lower_ok(
        &plan_svc,
        multi_export,
        &vocabulary,
        node_count,
        multi_caps,
        "multi-valued exporting axis blocks inversion cleanly",
    );
    assert_eq!(multi_plan.first.root.kinds, [KindBits::from(3_u16)]);

    let single_export = "
        match e: entry {
            parent container {
                single: n: leaf
            }
        } where n.start < e.start;
        emit n;
    ";
    let single_plan = lower_ok(
        &plan_svc,
        single_export,
        &vocabulary,
        node_count,
        multi_caps,
        "single-valued exporting field inverts cleanly",
    );
    assert_eq!(single_plan.first.root.kinds, [KindBits::from(2_u16)]);
}

#[test]
fn blocks_narrow_leaves_wrappers_and_absent_parents() {
    let plan_svc = planner();
    let (vocabulary, node_count) = tree_vocab();

    let narrow_leaf = r#"
        match e: entry {
            has tok: token punct where tok.text = "...",
            parent container {
                count(params: _) = 1
            }
        };
        emit e;
    "#;
    let narrow_plan = lower_ok(
        &plan_svc,
        narrow_leaf,
        &vocabulary,
        node_count,
        caps(),
        "narrow leaf with wildcard count stays uninverted",
    );
    assert_eq!(narrow_plan.first.root.kinds, [KindBits::from(3_u16)]);

    let through_parent = r#"
        step wrap = wrapper.value;
        match e: entry {
            parent through(wrap)* container {
                exists has sib: entry where sib.static_name = "type"
            }
        };
        emit e;
    "#;
    let through_plan = lower_ok(
        &plan_svc,
        through_parent,
        &vocabulary,
        node_count,
        caps(),
        "wrapper parent stays uninverted",
    );
    assert_eq!(through_plan.first.root.kinds, [KindBits::from(3_u16)]);

    let absent_parent = r#"
        match e: entry {
            not exists parent container {
                exists has sib: entry where sib.static_name = "type"
            }
        };
        emit e;
    "#;
    let absent_plan = lower_ok(
        &plan_svc,
        absent_parent,
        &vocabulary,
        node_count,
        caps(),
        "absent parent stays uninverted",
    );
    assert_eq!(absent_plan.first.root.kinds, [KindBits::from(3_u16)]);
}

#[test]
fn blocks_selective_root_and_direct_field_or_child_filters_against_unfiltered_parent() {
    let plan_svc = planner();
    let (vocabulary, node_count) = tree_vocab();

    for (label, query) in [
        (
            "direct field literal stays on entry",
            r#"
                match e: entry {
                    key: k: leaf where k.text = "example",
                    parent container { exists has sib: entry where sib.static_name = "type" }
                };
                emit k;
            "#,
        ),
        (
            "clause-level root static_name stays on entry",
            r#"
                match e: entry {
                    key: k: leaf,
                    parent container { exists has sib: entry where sib.static_name = "type" }
                } where e.static_name = "example";
                emit k;
            "#,
        ),
        (
            "clause-level direct field in-set stays on entry",
            r#"
                match e: entry {
                    key: k: leaf,
                    parent container { exists has sib: entry where sib.static_name = "type" }
                } where k.static_name in ["example", "examples"];
                emit k;
            "#,
        ),
        (
            "depth-2 direct field literal stays on entry",
            r#"
                match e: entry {
                    value: wrapper { key: k: leaf where k.text = "example" },
                    parent container { exists has sib: entry where sib.static_name = "type" }
                };
                emit e;
            "#,
        ),
        (
            "direct child literal stays on entry",
            r#"
                match e: entry {
                    has k: leaf where k.text = "example",
                    parent container { exists has sib: entry where sib.static_name = "type" }
                };
                emit k;
            "#,
        ),
        (
            "selective root ancestor stays on entry",
            r#"
                match e: entry {
                    value: v: leaf,
                    ancestor doc { has container { exists has flag: entry where flag.static_name = "spec" } }
                } where e.static_name = "allOf";
                emit v;
            "#,
        ),
    ] {
        let plan = lower_ok(&plan_svc, query, &vocabulary, node_count, caps(), label);
        assert_eq!(plan.first.root.kinds, [KindBits::from(3_u16)], "{label}");
    }
}

#[test]
fn inverts_unfiltered_leaf_and_selectively_filtered_parent_with_fan_out() {
    let plan_svc = planner();
    let (vocabulary, node_count) = tree_vocab();

    let unfiltered_leaf = r#"
        match e: entry {
            key: k: leaf,
            parent container {
                exists has sib: entry where sib.static_name = "type"
            }
        };
        emit k;
    "#;
    let plan_unfiltered = lower_ok(
        &plan_svc,
        unfiltered_leaf,
        &vocabulary,
        node_count,
        caps(),
        "unfiltered leaf inverts into container",
    );
    assert_eq!(plan_unfiltered.first.root.kinds, [KindBits::from(2_u16)]);

    let both_selective = r#"
        match e: entry {
            key: k: leaf where k.text = "example",
            parent c: container {
                exists has sib: entry where sib.static_name = "type"
            }
        } where c.static_name = "special";
        emit k;
    "#;
    let plan_both = lower_ok(
        &plan_svc,
        both_selective,
        &vocabulary,
        node_count,
        caps(),
        "selectively filtered parent with fan-out inverts",
    );
    assert_eq!(plan_both.first.root.kinds, [KindBits::from(2_u16)]);
}
