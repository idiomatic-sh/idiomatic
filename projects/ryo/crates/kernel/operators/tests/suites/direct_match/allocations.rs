//! Bounded heap allocation proof for `direct_match` execution and CFG reachability.

use crate::composition::{self, FixtureProvider};
use dhat::{HeapStats, Profiler};
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree_provider::interface::SyntaxTreeProviderServicePort as _;
use ryo_language::{ByteSpan, Count, Offset};
use ryo_operators::direct_match::concepts::compiler::interface::CompilerServicePort as _;
use ryo_operators::direct_match::concepts::flow_reachability::interface::FlowReachabilityServicePort as _;
use ryo_operators::direct_match::concepts::{
    compiler, decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use ryo_operators::direct_match::interface::DirectMatchServicePort;
use ryo_operators::direct_match::schema::{DirectProgram, FileContext};
use ryo_operators::walk_runner;
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralMatch, StructuralTest,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::hint;
use std::io::{self, Write as _};

/// Emit one structured `RYO_DHAT_BMF` line after DHAT profiler teardown.
fn emit_dhat_bmf(name: &str, max_bytes: usize, total_blocks: u64) {
    drop(writeln!(
        io::stdout(),
        "RYO_DHAT_BMF\t{name}\tmax-bytes={max_bytes}\ttotal-blocks={total_blocks}"
    ));
}

/// Compile `plans` and build a pre-warmed `DirectMatchServicePort` over `provider`.
fn prepare_warm_executor<'a>(
    provider: &'a FixtureProvider,
    plans: &[MatchPlan],
    source: &str,
    expected_hits: usize,
) -> (DirectProgram, impl DirectMatchServicePort + 'a) {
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
        decision_dag::factory::new(Off),
        eval,
        Off,
    );
    let mut exec = ryo_operators::factory::new(provider, runner, Off);
    let warm_hits = exec
        .execute(
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
        )
        .expect("warm execute")
        .hits;
    assert_eq!(warm_hits.len(), expected_hits);
    (program, exec)
}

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
        decision_dag::factory::new(Off),
        eval,
        Off,
    );
    let mut exec = ryo_operators::factory::new(&provider, runner, Off);
    let (flow, query, owner) = composition::build_sample_flow();
    let reach = flow_reachability::factory::new(Off);

    let warm_hits = exec
        .execute(
            &program,
            FileContext::from("sample.rs"),
            ByteSlice::from(source.as_bytes()),
        )
        .expect("warm execute")
        .hits;
    assert_eq!(warm_hits.len(), 2);

    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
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
        assert_eq!(spans.0.len(), 1);
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        total_blocks <= 32,
        "allocation budget exceeded: {total_blocks} blocks"
    );
    emit_dhat_bmf("direct_match", max_bytes, total_blocks);
}

/// Measure steady-state execution across 200 matching nodes on a pre-warmed `DirectMatchService`.
fn measure_direct_match_200_hits() {
    let source = include_str!("../../fixtures/direct_match/projection/input.txt").trim();
    let (_, plans) = composition::build_sample_pack(source);
    let end = Offset(u32::try_from(source.len()).unwrap_or(0));
    let span = ByteSpan {
        start: Offset(0),
        end,
    };
    let spans = vec![span; 200];
    let provider = composition::build_calls_provider(span, &spans);
    let (program, mut exec) = prepare_warm_executor(&provider, &plans, source, 200);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
            )
            .expect("measured execute")
            .hits,
        );
        assert_eq!(hits.len(), 200);
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        total_blocks <= 24,
        "direct_match 200-hit exceeded budget: {total_blocks} blocks"
    );
    emit_dhat_bmf("direct_match_200_hits", max_bytes, total_blocks);
}

/// Measure steady-state execution of compound evaluator expressions across 200 hits.
fn measure_compound_evaluator_200_hits() {
    let source = "call()\n";
    let span = ByteSpan {
        start: Offset(0),
        end: Offset(6),
    };
    let spans = vec![span; 200];
    let provider = composition::build_calls_provider(span, &spans);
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
    let (program, mut exec) = prepare_warm_executor(&provider, &[plan], source, 200);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
            )
            .expect("measured execute")
            .hits,
        );
        assert_eq!(hits.len(), 200);
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        total_blocks <= 32,
        "compound evaluator 200-hit exceeded budget: {total_blocks} blocks"
    );
    emit_dhat_bmf("compound_evaluator_200_hits", max_bytes, total_blocks);
}

/// Measure steady-state keyed sibling execution with 40 duplicate buckets.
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
    let root_span = ByteSpan {
        start: Offset(0),
        end: Offset(u32::try_from(source.len()).unwrap_or(0)),
    };
    let provider = composition::build_calls_provider(root_span, &spans);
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
    let (program, mut exec) = prepare_warm_executor(&provider, &[plan], &source, 85);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
            )
            .expect("measured execute")
            .hits,
        );
        assert_eq!(hits.len(), 85);
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        total_blocks <= 32,
        "keyed sibling duplicates exceeded budget: {total_blocks} blocks"
    );
    emit_dhat_bmf("keyed_sibling_duplicates", max_bytes, total_blocks);
}

/// Measure steady-state flat token-root execution across 200 matching tokens.
fn measure_token_roots_200_hits() {
    let mut source = String::new();
    let mut spans = Vec::with_capacity(200);
    for _ in 0..200_usize {
        let start = Offset(u32::try_from(source.len()).unwrap_or(0));
        source.push_str("tok");
        let end = Offset(u32::try_from(source.len()).unwrap_or(0));
        source.push(' ');
        spans.push(ByteSpan { start, end });
    }
    let root_span = ByteSpan {
        start: Offset(0),
        end: Offset(u32::try_from(source.len()).unwrap_or(0)),
    };
    let provider = composition::build_ident_tokens_provider(root_span, &spans);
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
    let (program, mut exec) = prepare_warm_executor(&provider, &[plan], &source, 200);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
            )
            .expect("measured execute")
            .hits,
        );
        assert_eq!(hits.len(), 200);
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        total_blocks <= 24,
        "token roots 200-hit exceeded budget: {total_blocks} blocks"
    );
    emit_dhat_bmf("token_roots_200_hits", max_bytes, total_blocks);
}

/// Measure steady-state multi-clause fused regex chunk execution across 200 matching flat tokens.
fn measure_multi_clause_regex_token_roots_200_hits() {
    let mut source = String::new();
    let mut spans = Vec::with_capacity(200);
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
        spans.push(ByteSpan { start, end });
    }
    let root_span = ByteSpan {
        start: Offset(0),
        end: Offset(u32::try_from(source.len()).unwrap_or(0)),
    };
    let provider = composition::build_ident_tokens_provider(root_span, &spans);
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
    let (program, mut exec) = prepare_warm_executor(&provider, &plans, &source, 200);
    let profiler = Profiler::builder().testing().build();
    let before = HeapStats::get();
    {
        let hits = hint::black_box(
            exec.execute(
                hint::black_box(&program),
                FileContext::from("sample.rs"),
                ByteSlice::from(source.as_bytes()),
            )
            .expect("measured execute")
            .hits,
        );
        assert_eq!(hits.len(), 200);
    }
    let after = HeapStats::get();
    drop(profiler);
    let total_blocks = after.total_blocks.saturating_sub(before.total_blocks);
    let max_bytes = after.max_bytes.saturating_sub(before.curr_bytes);
    assert_eq!(after.curr_bytes, before.curr_bytes);
    assert!(
        total_blocks <= 24,
        "multi-clause regex token roots 200-hit exceeded budget: {total_blocks} blocks"
    );
    emit_dhat_bmf(
        "multi_clause_regex_token_roots_200_hits",
        max_bytes,
        total_blocks,
    );
}

ryo_replay::allocation_cases! {
    fn steady_state_direct_match_fits_allocation_budget() {
        measure_direct_match();
    }
    fn steady_state_direct_match_200_hits_fits_allocation_budget() {
        measure_direct_match_200_hits();
    }
    fn steady_state_compound_evaluator_200_hits_fits_allocation_budget() {
        measure_compound_evaluator_200_hits();
    }
    fn steady_state_keyed_sibling_duplicates_fits_allocation_budget() {
        measure_keyed_sibling_duplicates();
    }
    fn steady_state_token_roots_200_hits_fits_allocation_budget() {
        measure_token_roots_200_hits();
    }
    fn steady_state_multi_clause_regex_token_roots_200_hits_fits_allocation_budget() {
        measure_multi_clause_regex_token_roots_200_hits();
    }
}
