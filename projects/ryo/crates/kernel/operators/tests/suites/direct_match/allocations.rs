//! Bounded heap allocation proof for `direct_match` execution and CFG reachability.

use crate::composition::{self, FixtureProvider};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_language::{ByteSpan, Count, FieldCode, Offset};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort as _;
use ryo_operators::direct_match::concepts::{
    compiler, evaluator, flow_reachability, matcher, screener, token_roots, trie_dispatch,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort as _;
use ryo_operators::direct_match::schema::{FileContext, ScreenMode};
use ryo_operators::walk_runner;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::cell::Cell;
use std::hint;

/// Measure steady-state execution of a compiled pack on a pre-warmed `DirectMatchService`.
fn measure_direct_match() {
    let source = include_str!("../../fixtures/direct_match/projection/input.txt").trim();
    let (grammar, plans) = composition::build_sample_pack(source);
    let provider = FixtureProvider::for_source(source.as_bytes());
    let program = compiler::factory::new(Off)
        .compile_with_capabilities(&grammar, provider.capabilities(), &plans)
        .expect("sample pack compiles");
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, Off),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        trie_dispatch::factory::new(Off),
        eval,
        Off,
    );
    let exec = ryo_operators::factory::new(&provider, runner, Off);
    let mut scratch = exec.new_scratch();
    let (flow, query, owner) = composition::build_sample_flow();
    let reach = flow_reachability::factory::new(Off);

    // Warm reusable internal scratch buffers once before measuring steady-state per-file execution.
    let warm_hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
            ScreenMode::Screened,
        )
        .expect("warm execute")
        .hits;
    assert_eq!(warm_hits.len(), 2);

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                &mut scratch,
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
                ScreenMode::Screened,
            )
            .expect("measured execute")
            .hits,
        );
        assert_eq!(hits.len(), 2);
        let spans = hint::black_box(
            reach
                .paths(&flow, Count(0), &query, owner)
                .expect("flow paths"),
        );
        assert_eq!(spans.len(), 1);
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        after.total_blocks - before.total_blocks <= 32,
        "allocation budget exceeded: {} blocks",
        after.total_blocks - before.total_blocks
    );
}

/// Measure steady-state execution across 200 matching nodes on a pre-warmed `DirectMatchService`,
/// proving flat `HitSlab` + `MatcherWorkerScratch` + `WalkPassService` reuse avoids per-hit heap allocations.
fn measure_direct_match_200_hits() {
    let source = include_str!("../../fixtures/direct_match/projection/input.txt").trim();
    let (grammar, plans) = composition::build_sample_pack(source);
    let end = Offset(u32::try_from(source.len()).unwrap_or(0));
    let span = ByteSpan {
        start: Offset(0),
        end,
    };
    let mut nodes = Vec::with_capacity(201);
    let mut children = Vec::with_capacity(200);
    for idx in 1..=200_usize {
        children.push(idx);
    }
    nodes.push(composition::FixtureNode {
        facts: NodeFacts {
            kind: composition::KIND_ROOT,
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span,
        },
        children,
    });
    for _ in 0..200_usize {
        nodes.push(composition::FixtureNode {
            facts: NodeFacts {
                kind: composition::KIND_CALL,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span,
            },
            children: Vec::new(),
        });
    }
    let provider = FixtureProvider {
        nodes,
        tokens: Vec::new(),
        parses: Cell::new(0),
    };
    let program = compiler::factory::new(Off)
        .compile_with_capabilities(&grammar, provider.capabilities(), &plans)
        .expect("sample pack compiles");
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, Off),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        trie_dispatch::factory::new(Off),
        eval,
        Off,
    );
    let exec = ryo_operators::factory::new(&provider, runner, Off);
    let mut scratch = exec.new_scratch();

    let warm_hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
            ScreenMode::Screened,
        )
        .expect("warm 200-hit execute")
        .hits;
    assert_eq!(warm_hits.len(), 200);

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                &mut scratch,
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
                ScreenMode::Screened,
            )
            .expect("measured 200-hit execute")
            .hits,
        );
        assert_eq!(hits.len(), 200);
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    let delta_blocks = after.total_blocks - before.total_blocks;
    assert!(
        delta_blocks <= 24,
        "200-hit steady-state direct_match exceeded flat-slab budget: {delta_blocks} blocks (expected <= 24, zero per-hit allocs)"
    );
}

/// Warm a fresh `DirectMatchService` once and assert steady-state execution stays within `max_blocks`.
fn assert_steady_state_budget(
    provider: &FixtureProvider,
    plans: &[MatchPlan],
    source: &str,
    expected_hits: usize,
    max_blocks: u64,
    label: &str,
) {
    let program = compiler::factory::new(Off)
        .compile_with_capabilities(&[], provider.capabilities(), plans)
        .expect("allocation test pack compiles");
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let pass = walk_runner::concepts::walk_pass::factory::new(
        screener::factory::new(sc_eval, Off),
        token_roots::factory::new(Off),
        Off,
    );
    let runner = walk_runner::factory::new(
        pass,
        matcher::factory::new(Off),
        trie_dispatch::factory::new(Off),
        eval,
        Off,
    );
    let exec = ryo_operators::factory::new(provider, runner, Off);
    let mut scratch = exec.new_scratch();

    let warm_hits = exec
        .execute(
            &mut scratch,
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
            ScreenMode::Screened,
        )
        .expect("warm execute")
        .hits;
    assert_eq!(warm_hits.len(), expected_hits);

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                &mut scratch,
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
                ScreenMode::Screened,
            )
            .expect("measured execute")
            .hits,
        );
        assert_eq!(hits.len(), expected_hits);
    }
    let after = HeapStats::get();
    drop(profiler);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    let delta_blocks = after.total_blocks - before.total_blocks;
    assert!(
        delta_blocks <= max_blocks,
        "{label} steady-state exceeded budget: {delta_blocks} blocks (expected <= {max_blocks})"
    );
}

/// Measure steady-state execution of compound evaluator expressions (`Lower`, `Subtract`, `NaturalKey`,
/// `Line`, `ChildCount`) across 200 hits, proving zero per-hit condition/expression heap allocations.
fn measure_compound_evaluator_200_hits() {
    let source = "call()\n";
    let span = ByteSpan {
        start: Offset(0),
        end: Offset(6),
    };
    let mut nodes = Vec::with_capacity(201);
    let children: Vec<usize> = (1..=200_usize).collect();
    nodes.push(composition::FixtureNode {
        facts: NodeFacts {
            kind: composition::KIND_ROOT,
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span,
        },
        children,
    });
    for _ in 0..200_usize {
        nodes.push(composition::FixtureNode {
            facts: NodeFacts {
                kind: composition::KIND_CALL,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span,
            },
            children: Vec::new(),
        });
    }
    let provider = FixtureProvider {
        nodes,
        tokens: Vec::new(),
        parses: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![composition::KIND_CALL],
                line_spatial: LineSpatialFilter::Any,
                capture: CaptureMode::Project,
                tests: Vec::new(),
                edges: Vec::new(),
            },
            extent: MatchExtent::Single,
            conditions: vec![
                MatchCondition {
                    left: MatchValue::Lower(Box::new(MatchValue::Read(
                        Count(0),
                        MatchProperty::Text,
                    ))),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("call()".to_owned())),
                },
                MatchCondition {
                    left: MatchValue::Subtract(
                        Box::new(MatchValue::Read(Count(0), MatchProperty::Line)),
                        Box::new(MatchValue::Number(1_i64.into())),
                    ),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(0_i64.into()),
                },
                MatchCondition {
                    left: MatchValue::NaturalKey(Box::new(MatchValue::Read(
                        Count(0),
                        MatchProperty::Text,
                    ))),
                    comparison: Comparison::Equal,
                    right: MatchValue::Bytes(WordText::from("call()".to_owned())),
                },
                MatchCondition {
                    left: MatchValue::ChildCount(Count(0), Vec::new()),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(0_i64.into()),
                },
            ],
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    assert_steady_state_budget(
        &provider,
        &[plan],
        source,
        200,
        32,
        "compound evaluator 200-hit",
    );
}

/// Measure steady-state keyed sibling execution with 40 duplicate buckets (sizes 1, 2, 3, and 5),
/// proving flat CSR `SiblingBucket` + recycled `bucket_entries` performs zero per-bucket allocations.
fn measure_keyed_sibling_duplicates() {
    let mut source = String::new();
    let mut spans = Vec::new();
    let groups: &[(usize, usize)] = &[(10, 1), (15, 2), (15, 3), (10, 5)];
    let mut key_id = 0_usize;
    for &(group_count, multiplicity) in groups {
        for _ in 0..group_count {
            let label = format!("k{key_id:03}");
            key_id += 1;
            for _ in 0..multiplicity {
                let start = Offset(u32::try_from(source.len()).unwrap_or(0));
                source.push_str(&label);
                let end = Offset(u32::try_from(source.len()).unwrap_or(0));
                source.push(';');
                spans.push(ByteSpan { start, end });
            }
        }
    }
    let total_end = Offset(u32::try_from(source.len()).unwrap_or(0));
    let mut nodes = Vec::with_capacity(spans.len() + 1);
    let children: Vec<usize> = (1..=spans.len()).collect();
    nodes.push(composition::FixtureNode {
        facts: NodeFacts {
            kind: composition::KIND_ROOT,
            field: FieldCode::NO_FIELD,
            tag: OperatorTag::Absent,
            span: ByteSpan {
                start: Offset(0),
                end: total_end,
            },
        },
        children,
    });
    for span in spans {
        nodes.push(composition::FixtureNode {
            facts: NodeFacts {
                kind: composition::KIND_CALL,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span,
            },
            children: Vec::new(),
        });
    }
    let provider = FixtureProvider {
        nodes,
        tokens: Vec::new(),
        parses: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![composition::KIND_CALL],
                line_spatial: LineSpatialFilter::Any,
                capture: CaptureMode::Project,
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::After,
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Equal {
                        sibling: Count(1),
                        owner: Count(0),
                        property: MatchProperty::Text,
                    },
                    target: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![composition::KIND_CALL],
                        line_spatial: LineSpatialFilter::Any,
                        capture: CaptureMode::Operand(Count(1)),
                        tests: Vec::new(),
                        edges: Vec::new(),
                    },
                }],
            },
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::Read(Count(0), MatchProperty::Text),
                comparison: Comparison::Equal,
                right: MatchValue::Read(Count(1), MatchProperty::Text),
            }],
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    assert_steady_state_budget(
        &provider,
        &[plan],
        &source,
        85,
        32,
        "keyed sibling duplicates",
    );
}

/// Measure steady-state flat token-root execution across 200 matching tokens, proving recycled
/// `WalkPassService::token_hits` avoids per-file and per-hit heap allocations.
fn measure_token_roots_200_hits() {
    let mut source = String::new();
    let mut tokens = Vec::with_capacity(200);
    for _ in 0..200_usize {
        let start = Offset(u32::try_from(source.len()).unwrap_or(0));
        source.push_str("tok");
        let end = Offset(u32::try_from(source.len()).unwrap_or(0));
        source.push(' ');
        tokens.push((
            0_usize,
            SyntaxToken {
                kind: composition::KIND_IDENT,
                field: FieldCode::NO_FIELD,
                span: ByteSpan { start, end },
                significance: TokenSignificance::Significant,
            },
        ));
    }
    let total_end = Offset(u32::try_from(source.len()).unwrap_or(0));
    let provider = FixtureProvider {
        nodes: vec![composition::FixtureNode {
            facts: NodeFacts {
                kind: composition::KIND_ROOT,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: total_end,
                },
            },
            children: Vec::new(),
        }],
        tokens,
        parses: Cell::new(0),
    };
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Token,
                kinds: vec![composition::KIND_IDENT],
                line_spatial: LineSpatialFilter::Any,
                capture: CaptureMode::Project,
                tests: vec![StructuralTest::Source(WordText::from("tok".to_owned()))],
                edges: Vec::new(),
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    assert_steady_state_budget(&provider, &[plan], &source, 200, 24, "token roots 200-hit");
}

/// Measure steady-state multi-clause fused regex chunk execution across 200 matching flat tokens,
/// proving `ChunkVisitor::dispatch_chunk` performs zero per-token `SetMatches` heap allocations.
fn measure_multi_clause_regex_token_roots_200_hits() {
    let mut source = String::new();
    let mut tokens = Vec::with_capacity(200);
    for idx in 0..200_usize {
        let start = Offset(u32::try_from(source.len()).unwrap_or(0));
        let text = match idx % 3 {
            0 => "alpha1",
            1 => "beta2",
            _ => "gamma3",
        };
        source.push_str(text);
        let end = Offset(u32::try_from(source.len()).unwrap_or(0));
        source.push(' ');
        tokens.push((
            0_usize,
            SyntaxToken {
                kind: composition::KIND_IDENT,
                field: FieldCode::NO_FIELD,
                span: ByteSpan { start, end },
                significance: TokenSignificance::Significant,
            },
        ));
    }
    let total_end = Offset(u32::try_from(source.len()).unwrap_or(0));
    let provider = FixtureProvider {
        nodes: vec![composition::FixtureNode {
            facts: NodeFacts {
                kind: composition::KIND_ROOT,
                field: FieldCode::NO_FIELD,
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0),
                    end: total_end,
                },
            },
            children: Vec::new(),
        }],
        tokens,
        parses: Cell::new(0),
    };
    let make_rx_plan = |pat: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Token,
                kinds: vec![composition::KIND_IDENT],
                line_spatial: LineSpatialFilter::Any,
                capture: CaptureMode::Project,
                tests: vec![StructuralTest::Matches(WordText::from(pat.to_owned()))],
                edges: Vec::new(),
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let plans = vec![
        make_rx_plan("^alpha[0-9]+$"),
        make_rx_plan("^beta[0-9]+$"),
        make_rx_plan("^gamma[0-9]+$"),
    ];
    assert_steady_state_budget(
        &provider,
        &plans,
        &source,
        200,
        24,
        "multi-clause regex token roots 200-hit",
    );
}

ryo_replay::allocation_cases! {
    fn steady_state_direct_match_fits_allocation_budget() {
        measure_direct_match();
    }
    fn steady_state_direct_match_200_hits_avoids_per_hit_allocations() {
        measure_direct_match_200_hits();
    }
    fn steady_state_compound_evaluator_200_hits_avoids_per_hit_allocations() {
        measure_compound_evaluator_200_hits();
    }
    fn steady_state_keyed_sibling_duplicates_avoids_per_bucket_allocations() {
        measure_keyed_sibling_duplicates();
    }
    fn steady_state_token_roots_200_hits_avoids_per_hit_allocations() {
        measure_token_roots_200_hits();
    }
    fn steady_state_multi_clause_regex_token_roots_200_hits_avoids_per_hit_allocations() {
        measure_multi_clause_regex_token_roots_200_hits();
    }
}
