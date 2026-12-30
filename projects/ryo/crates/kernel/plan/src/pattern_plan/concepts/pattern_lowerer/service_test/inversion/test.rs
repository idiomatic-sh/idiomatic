//! Unit tests verifying sound `Up-Then-Fan-Out` root inversion and edge cases.

use super::super as parent;
use crate::pattern_plan::concepts::pattern_lowerer::factory;
use crate::pattern_plan::concepts::pattern_lowerer::interface::PatternLowererServicePort;
use crate::pattern_plan::types::{
    CaptureMode, EdgeKey, EmissionPolicy, MatchExtent, MatchPlan, MatchProperty, MatchValue,
    Navigation, PatternFault, PolicyScope, Seal, StructuralEdge, StructuralMatch,
};
use instrumentation::Off;
use ryo_relations::description::types::{
    FieldCode, FieldWord, GrammarClosure, KindBits, KindVocabulary, KindWord, LanguageName,
    MultiValuedFields, ProviderCapabilities,
};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;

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

fn lower_query(
    query: &str,
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
) -> Result<MatchPlan, PatternFault> {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let rule = parser.parse(query.into()).map_err(PatternFault::Syntax)?;
    let lowerer = factory::new(Off);
    lowerer.lower_rule(&rule, vocabulary, node_count, capabilities)
}

fn lower_ok(
    query: &str,
    vocabulary: &KindVocabulary,
    node_count: Count,
    capabilities: ProviderCapabilities,
    context: &str,
) -> MatchPlan {
    match lower_query(query, vocabulary, node_count, capabilities) {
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

#[test]
fn inverts_parent_up_then_fan_out_and_preserves_slots_extent_and_policy() {
    let (vocabulary, node_count) = tree_vocab();
    let caps = parent::default_caps(MultiValuedFields::EMPTY);
    let query = r#"
        match e: entry {
            key: k: leaf,
            parent c: container {
                exists has sib: entry where sib.static_name = "type"
            }
        } where e.static_name != "skip" and c.start < k.start;
        emit keyed(k, e) suppress attributes("allow-item", c);
    "#;
    let plan = lower_ok(query, &vocabulary, node_count, caps, "inverted plan");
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
    let (vocabulary, node_count) = tree_vocab();
    let caps = parent::default_caps(MultiValuedFields::EMPTY);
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
        query,
        &vocabulary,
        node_count,
        caps,
        "inverted parent chain",
    );
    let root = &plan.first.root;
    assert_eq!(root.kinds, [KindBits::from(0_u16)]);
    assert_eq!(root.edges.len(), 1);
    assert_eq!(root.edges[0].navigation, Navigation::Child);
    let wrapper = &root.edges[0].target;
    assert_eq!(wrapper.kinds, [KindBits::from(1_u16)]);
    let container = &wrapper.edges[0].target;
    assert_eq!(container.kinds, [KindBits::from(2_u16)]);
    let entry = &container.edges[0].target;
    assert_eq!(entry.kinds, [KindBits::from(3_u16)]);
    assert_eq!(entry.capture, CaptureMode::Operand(Count(1)));
    assert_eq!(entry.edges[0].navigation, Navigation::Field(FieldCode(1)));
    assert_eq!(entry.edges[0].target.capture, CaptureMode::Project);
}

#[test]
fn inverts_sibling_range_container_and_preserves_inferred_and_explicit_edge_keys() {
    let (vocabulary, node_count) = tree_vocab();
    let caps = parent::default_caps(MultiValuedFields::EMPTY);
    let query = r#"
        match p2: entry {
            parent container,
            last after p1: entry { key: n: leaf } by static_name,
            key: b: leaf
        } where p1.static_name != "skip";
        emit keyed(n, b);
    "#;
    let plan = lower_ok(
        query,
        &vocabulary,
        node_count,
        caps,
        "inverted sibling container",
    );
    let root = &plan.first.root;
    assert_eq!(root.kinds, [KindBits::from(2_u16)]);
    let p2 = &root.edges[0].target;
    let after_edge = after_edge_on(p2, "after edge preserved");
    assert_eq!(after_edge.seal, Seal::Last);
    assert!(matches!(after_edge.key, EdgeKey::Equal { .. }));
    assert_eq!(plan.first.extent, MatchExtent::Keyed(Count(1)));

    let inferred_plan = lower_ok(
        "match p2: entry { parent container, after p1: entry { key: n: leaf }, key: b: leaf } where n.static_name = b.static_name; emit n;",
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
    let anc_plan = lower_ok(
        r#"match e: entry { value: v: leaf, ancestor doc { has container { exists has flag: entry where flag.static_name = "spec" } } } where e.static_name != "skip"; emit v;"#,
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
    let acyclic_plan = lower_ok(
        r#"match e: entry { ancestor branch { has sib: entry where sib.static_name = "flag" } }; emit e;"#,
        &vocabulary,
        node_count,
        caps,
        "grammar-proven acyclic ancestor",
    );
    assert_eq!(acyclic_plan.first.root.kinds, [KindBits::from(5_u16)]);

    for (label, query) in [
        (
            "first with capture stays uninverted",
            "match e: entry { first ancestor doc { has c: container } } where c.start < e.start; emit e;",
        ),
        (
            "nearest stays uninverted",
            "match e: entry { nearest doc { has container } }; emit e;",
        ),
        (
            "outside ancestor stays uninverted",
            "match e: entry { ancestor outside(stop) doc { has container } }; emit e;",
        ),
        (
            "cyclic ancestor stays uninverted",
            r#"match e: entry { ancestor container { has sib: entry where sib.static_name = "type" } }; emit e;"#,
        ),
        (
            "upper join stays uninverted",
            "match e: entry { value: req: leaf, parent container { has sib: entry { not exists has prop: entry where prop.static_name = req.string_decoded } } }; emit req;",
        ),
        (
            "direct field literal stays on entry",
            r#"match e: entry { key: k: leaf where k.text = "example", parent container { exists has sib: entry where sib.static_name = "type" } }; emit k;"#,
        ),
        (
            "selective root ancestor stays on entry",
            r#"match e: entry { value: v: leaf, ancestor doc { has container { exists has flag: entry where flag.static_name = "spec" } } } where e.static_name = "allOf"; emit v;"#,
        ),
    ] {
        let plan = lower_ok(query, &vocabulary, node_count, caps, label);
        assert_eq!(plan.first.root.kinds, [KindBits::from(3_u16)], "{label}");
    }

    assert!(matches!(
        lower_query(
            "match e: entry { ancestor doc { contains leaf } }; emit e;",
            &vocabulary,
            node_count,
            caps,
        ),
        Err(PatternFault::Element)
    ));

    let multi_caps = parent::default_caps(MultiValuedFields::EMPTY | FieldCode::from(3_u16));
    let multi_plan = lower_ok(
        "match e: entry { parent container { params: n: leaf } } where n.start < e.start; emit n;",
        &vocabulary,
        node_count,
        multi_caps,
        "multi-valued exporting axis blocks inversion",
    );
    assert_eq!(multi_plan.first.root.kinds, [KindBits::from(3_u16)]);

    let single_plan = lower_ok(
        "match e: entry { parent container { single: n: leaf } } where n.start < e.start; emit n;",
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
