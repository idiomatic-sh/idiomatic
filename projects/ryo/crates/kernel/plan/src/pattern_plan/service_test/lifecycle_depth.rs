//! R3.13 stack-safety test: depth-3,000 pattern parse -> clone -> lower -> drop on a 512 KiB stack.

use super::sample_caps;
use crate::pattern_plan::factory;
use crate::pattern_plan::interface::PatternPlanServicePort as _;
use instrumentation::Off;
use ryo_relations::description::types::{FieldWord, KindVocabulary, KindWord, LanguageName};
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_table::table::types::Count;

#[test]
fn r3_13_depth_3000_pattern_parse_clone_lower_drop_on_512kib_stack() {
    const DEPTH: usize = 3_000;
    let handle = std::thread::Builder::new()
        .name(String::from("r3-13-plan-512k"))
        .stack_size(512 * 1024)
        .spawn(|| {
            let mut src = String::with_capacity(DEPTH * 16 + 32);
            src.push_str("match r: block");
            for _ in 0..DEPTH {
                src.push_str(" { child: block");
            }
            for _ in 0..DEPTH {
                src.push_str(" }");
            }
            src.push_str("; emit r;");

            let vocab = KindVocabulary {
                grammar: Vec::new(),
                roots: vec![KindWord::from("block".to_owned())],
                language: LanguageName::from("test".to_owned()),
                kinds: vec![
                    KindWord::from("unused".to_owned()),
                    KindWord::from("block".to_owned()),
                ],
                fields: vec![
                    FieldWord::from(String::new()),
                    FieldWord::from("child".to_owned()),
                ],
                fixed: Vec::new(),
            };
            let tokens = ryo_ryoql::query_tokens::factory::new(Off);
            let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
            let parsed = parser
                .parse_program(src.as_str().into())
                .expect("depth-3000 query parses iteratively");
            let cloned_ast = parsed.clone();
            drop(parsed);

            let tokens_plan = ryo_ryoql::query_tokens::factory::new(Off);
            let parser_plan = ryo_ryoql::factory::new(tokens_plan, PatternLibrary::empty(), Off);
            let planner = factory::new(parser_plan, Off);
            let plan = planner
                .lower_with_capabilities(src.as_str().into(), &vocab, Count(8), sample_caps())
                .expect("depth-3000 query lowers iteratively");
            let cloned_plan = plan.clone();

            let mut depth = 0_usize;
            let mut cur = &cloned_plan.first.root;
            while let Some(edge) = cur.edges.first() {
                depth += 1;
                cur = &edge.target;
            }
            assert_eq!(depth, DEPTH, "lowered & cloned plan preserves depth 3,000");
            drop(cloned_plan);
            drop(plan);
            drop(cloned_ast);
        })
        .expect("spawn 512 KiB stack test thread");
    handle
        .join()
        .expect("depth-3000 parse -> clone -> lower -> drop must not overflow 512 KiB stack");
}

fn build_deep_bounded_chain(depth: usize) -> crate::pattern_plan::types::StructuralMatch {
    use crate::pattern_plan::types::{
        CaptureMode, Comparison, EdgeKey, EdgePath, LineSpatialFilter, MatchElement, MatchProperty,
        Navigation, Seal, StructuralEdge, StructuralMatch, StructuralTest,
    };
    use ryo_relations::description::types::KindBits;

    let mut cur = StructuralMatch {
        line_spatial: LineSpatialFilter::Any,
        element: MatchElement::Node,
        kinds: vec![KindBits(1)],
        tests: Vec::new(),
        edges: vec![StructuralEdge {
            navigation: Navigation::Descendant,
            through: EdgePath::Direct,
            seal: Seal::First,
            key: EdgeKey::Unkeyed,
            target: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(1)],
                tests: vec![StructuralTest::Join {
                    other_slot: Count(0),
                    other_prop: MatchProperty::Text,
                    self_prop: MatchProperty::Text,
                    comparison: Comparison::Equal,
                }],
                edges: Vec::new(),
                capture: CaptureMode::Operand(Count(1)),
            },
        }],
        capture: CaptureMode::Local,
    };
    for _ in 1..depth {
        cur = StructuralMatch {
            line_spatial: LineSpatialFilter::Any,
            element: MatchElement::Node,
            kinds: vec![KindBits(1)],
            tests: Vec::new(),
            edges: vec![StructuralEdge {
                navigation: Navigation::Descendant,
                through: EdgePath::Direct,
                seal: Seal::Exists,
                key: EdgeKey::Unkeyed,
                target: cur,
            }],
            capture: CaptureMode::Local,
        };
    }
    cur
}

fn measure_nested_contains_plan(
    depth: usize,
) -> crate::pattern_plan::service::keys::KeyInferMetrics {
    use crate::pattern_plan::schema::EnclosingSeal;
    use crate::pattern_plan::service::keys::{KeyInferTarget, infer_edge_keys_with_metrics};
    use ryo_relations::description::types::MultiValuedFields;
    use ryo_ryoql::query_tokens::types::WordText;

    let mut src = String::with_capacity(depth * 18 + 32);
    src.push_str("match r: block");
    for _ in 0..depth {
        src.push_str(" { contains block");
    }
    for _ in 0..depth {
        src.push_str(" }");
    }
    src.push_str("; emit r;");

    let vocab = KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("block".to_owned())],
        language: LanguageName::from("test".to_owned()),
        kinds: vec![
            KindWord::from("unused".to_owned()),
            KindWord::from("block".to_owned()),
        ],
        fields: vec![FieldWord::from(String::new())],
        fixed: Vec::new(),
    };
    let tokens_plan = ryo_ryoql::query_tokens::factory::new(Off);
    let parser_plan = ryo_ryoql::factory::new(tokens_plan, PatternLibrary::empty(), Off);
    let planner = factory::new(parser_plan, Off);
    let mut plan = planner
        .lower_with_capabilities(src.as_str().into(), &vocab, Count(8), sample_caps())
        .expect("nested contains chain lowers in linear time");

    let mut names = vec![WordText::from("r".to_owned())];
    let mut key_target = KeyInferTarget {
        shape: &mut plan.first.root,
        names: &mut names,
    };
    infer_edge_keys_with_metrics(
        &mut key_target,
        &plan.first.conditions,
        EnclosingSeal::ExistsOnly,
        MultiValuedFields::EMPTY,
    )
}

#[test]
fn r5_06_depth_3000_nested_descendant_chain_plans_in_linear_shape_visits() {
    use crate::pattern_plan::service::keys::{
        TestTargetCacheability, analyze_cacheability_visits_for_test,
    };
    use rustc_hash::FxHashSet;

    const HALF_DEPTH: usize = 1_500;
    const FULL_DEPTH: usize = 3_000;

    // 1. Verify BOTH `shape_visits` AND `frame_inspections` scale strictly linearly (O(D), NOT 4.5M!)
    //    across doubling depth D=1,500 -> D=3,000 (R5.06 + R6.09).
    let half = measure_nested_contains_plan(HALF_DEPTH);
    let full = measure_nested_contains_plan(FULL_DEPTH);
    assert!(
        full.shape_visits <= FULL_DEPTH + 2,
        "R5.06: depth-3,000 nested contains shape visits must be O(D) (<= {}), got {}",
        FULL_DEPTH + 2,
        full.shape_visits
    );
    assert!(
        full.frame_inspections <= FULL_DEPTH + 2,
        "R6.09: depth-3,000 nested contains frame inspections must be O(D) (<= {}), got {} (NOT 4.5M!)",
        FULL_DEPTH + 2,
        full.frame_inspections
    );
    assert!(
        full.frame_inspections <= half.frame_inspections * 2 + 4,
        "R6.09: doubling depth 1,500 -> 3,000 must show linear (<= 2x) frame inspection growth: half={}, full={}",
        half.frame_inspections,
        full.frame_inspections
    );

    // 2. Verify `analyze_nested_desc_cacheability` itself is strictly O(D) even when a bounded
    //    `first` quantifier with an outer-slot join sits at depth 3,000!
    let cur = build_deep_bounded_chain(FULL_DEPTH);
    let mut owners = FxHashSet::default();
    assert!(owners.insert(Count(0)));
    let (cacheable, cache_visits) = analyze_cacheability_visits_for_test(&cur, &owners, &[]);
    assert_eq!(
        cacheable,
        TestTargetCacheability::Uncacheable,
        "R5.06: bounded quantifier depending on outer slot 0 at depth 3,000 must be Uncacheable"
    );
    assert!(
        cache_visits <= FULL_DEPTH + 2,
        "R5.06: cacheability analysis at depth 3,000 must be O(D) (<= {}), got {}",
        FULL_DEPTH + 2,
        cache_visits
    );
}
