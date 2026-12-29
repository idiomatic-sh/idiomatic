//! Regression tests for P0.6 (O(D) ancestor/nearest memoization), P0.7 (iterative descendant DFS),
//! and P0.11 (O(1)/O(log D) audited comment-directive index).

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::vm_ir::ops::VmOp;
use super::super::super::concepts::vm_ir::schema::EdgeId;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{FileContext, ScreenMode};
use super::super::harness::{self, DirectTestError, FixtureNode, FixtureProvider, QuietKit};
use super::tree::{self, CountingProvider, ratio_f64};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::{FieldCode, Integer, KindBits, Offset, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchCondition, MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, Navigation,
    Seal, StructuralEdge, StructuralFactValue, StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;
use std::cell::Cell;
use std::thread;
use std::time::Instant;

/// Standard full provider capabilities for regression tests.
const fn test_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

/// Build a linear chain tree: `root(kind=1)` -> `depth` nested `kind=2` nodes -> `leaf(kind=3)`.
fn build_deep_chain(depth: usize) -> (CountingProvider, Vec<u8>) {
    let mut nodes = Vec::with_capacity(depth + 2);
    let total_len = u32::try_from((depth + 2) * 2).unwrap_or(u32::MAX);
    let src = vec![b'['; usize::try_from(total_len).unwrap_or(0)];
    nodes.push(harness::make_node(1, 0, 0, total_len, vec![1]));
    for idx in 0..depth {
        let start = u32::try_from(idx + 1).unwrap_or(0);
        let end = total_len.saturating_sub(start);
        nodes.push(harness::make_node(2, 0, start, end, vec![idx + 2]));
    }
    let leaf_start = u32::try_from(depth + 1).unwrap_or(0);
    nodes.push(harness::make_leaf_node(
        3,
        0,
        leaf_start,
        leaf_start + 1,
        "leaf",
    ));
    (CountingProvider::new(nodes), src)
}

/// Build a deep chain with a middle stop node (`kind=5`) at `half` depth:
/// `root(kind=1)` -> `half` `kind=2` -> `stop(kind=5)` -> `half` `kind=2`.
fn build_deep_chain_with_stop(half: usize) -> (CountingProvider, Vec<u8>) {
    let total_nodes = 1 + half + 1 + half;
    let total_len = u32::try_from(total_nodes * 2).unwrap_or(u32::MAX);
    let src = vec![b'a'; usize::try_from(total_len).unwrap_or(0)];
    let mut nodes = Vec::with_capacity(total_nodes);
    for idx in 0..total_nodes {
        let kind = if idx == 0 {
            1_u16
        } else if idx == half + 1 {
            5_u16
        } else {
            2_u16
        };
        let start = u32::try_from(idx).unwrap_or(0);
        let end = total_len.saturating_sub(start);
        let children = if idx + 1 < total_nodes {
            vec![idx + 1]
        } else {
            Vec::new()
        };
        nodes.push(harness::make_node(kind, 0, start, end, children));
    }
    (CountingProvider::new(nodes), src)
}

/// Build `root(kind=1)` -> `box_good(kind=4, "good")` -> `half` `kind=2` -> `box_bad(kind=4, "bad")` -> `half` `kind=2`.
fn build_nearest_chain(half: usize) -> (CountingProvider, Vec<u8>) {
    let total_nodes = 1 + 1 + half + 1 + half;
    let total_len = u32::try_from(total_nodes * 2).unwrap_or(u32::MAX);
    let src = vec![b'x'; usize::try_from(total_len).unwrap_or(0)];
    let mut nodes = Vec::with_capacity(total_nodes);
    for idx in 0..total_nodes {
        let start = u32::try_from(idx).unwrap_or(0);
        let end = total_len.saturating_sub(start);
        let children = if idx + 1 < total_nodes {
            vec![idx + 1]
        } else {
            Vec::new()
        };
        let (kind, name) = if idx == 0 {
            (1_u16, None)
        } else if idx == 1 {
            (4_u16, Some("good".to_owned()))
        } else if idx == half + 2 {
            (4_u16, Some("bad".to_owned()))
        } else {
            (2_u16, None)
        };
        nodes.push(FixtureNode {
            facts: NodeFacts {
                kind: KindBits(kind),
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: harness::span(start, end),
            },
            children,
            fact_name: name,
            fact_number: None,
        });
    }
    (CountingProvider::new(nodes), src)
}

#[test]
fn p0_6_ancestor_and_nearest_chain_memoization_is_linear_and_exact() -> Result<(), DirectTestError>
{
    let compiler = compiler::factory::new(QuietKit);
    let caps = test_caps();

    // 1. Empty-target `ancestor root` must emit non-zero memo_id and scale O(D), not O(D²).
    let anc_root_plan = tree::plan(
        tree::match_node(
            2,
            Vec::new(),
            vec![tree::edge(
                Navigation::Ancestor,
                Seal::Exists,
                tree::match_node(1, Vec::new(), Vec::new(), CaptureMode::Local),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let anc_root_prog = compiler.compile_with_capabilities(&[], caps, &[anc_root_plan])?;
    assert!(
        anc_root_prog.body.clauses[0].scoped_guards.req != 0
            || anc_root_prog.body.clauses[0]
                .vm
                .ops
                .iter()
                .any(|op| { matches!(op, VmOp::AncestorNode(data) if data.memo_id != EdgeId(0)) }),
        "empty-target row-independent Ancestor probe must hoist to scoped_guards or emit non-zero memo_id"
    );

    let (prov_500, src_500) = build_deep_chain(500);
    let (prov_2000, src_2000) = build_deep_chain(2000);
    let (hits_500, cnt_500) =
        tree::execute_counted(&anc_root_prog, &prov_500, "deep.yaml", &src_500)?;
    let (hits_2000, cnt_2000) =
        tree::execute_counted(&anc_root_prog, &prov_2000, "deep.yaml", &src_2000)?;
    assert_eq!(hits_500.len(), 500);
    assert_eq!(hits_2000.len(), 2000);
    let ops_ratio = ratio_f64(cnt_2000.total_tree_ops(), cnt_500.total_tree_ops());
    assert!(
        ops_ratio <= 5.0_f64,
        "depth 2000/500 ancestor work ratio {ops_ratio:.2}x must be linear (~4x), not quadratic (~16x)"
    );
    assert!(
        cnt_2000.node_calls <= 12_000,
        "depth-2000 ancestor node_calls={} must stay O(D), not O(D²)",
        cnt_2000.node_calls
    );

    // 2. `ProbeAbsent`: missing ancestor matches all 2000 in O(D); present ancestor matches 0 in O(D).
    let absent_miss_plan = tree::plan(
        tree::match_node(
            2,
            Vec::new(),
            vec![tree::edge(
                Navigation::Ancestor,
                Seal::Absent,
                tree::match_node(99, Vec::new(), Vec::new(), CaptureMode::Local),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let absent_hit_plan = tree::plan(
        tree::match_node(
            2,
            Vec::new(),
            vec![tree::edge(
                Navigation::Ancestor,
                Seal::Absent,
                tree::match_node(1, Vec::new(), Vec::new(), CaptureMode::Local),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let absent_miss_prog = compiler.compile_with_capabilities(&[], caps, &[absent_miss_plan])?;
    let absent_hit_prog = compiler.compile_with_capabilities(&[], caps, &[absent_hit_plan])?;
    let (miss_hits, miss_cnt) =
        tree::execute_counted(&absent_miss_prog, &prov_2000, "deep.yaml", &src_2000)?;
    let (present_hits, present_cnt) =
        tree::execute_counted(&absent_hit_prog, &prov_2000, "deep.yaml", &src_2000)?;
    assert_eq!(miss_hits.len(), 2000);
    assert_eq!(present_hits.len(), 0);
    assert!(
        miss_cnt.node_calls <= 12_000 && present_cnt.node_calls <= 12_000,
        "ProbeAbsent must stay O(D): miss={}, hit={}",
        miss_cnt.node_calls,
        present_cnt.node_calls
    );
    verify_outside_and_nearest_chain_memoization(&compiler, caps)
}

fn verify_outside_and_nearest_chain_memoization(
    compiler: &impl compiler::interface::CompilerServicePort,
    caps: ProviderCapabilities,
) -> Result<(), DirectTestError> {
    // 3. `Outside` stop boundary: only nodes above the stop node see root(kind=1).
    let outside_plan = tree::plan(
        tree::match_node(
            2,
            Vec::new(),
            vec![StructuralEdge {
                navigation: Navigation::Ancestor,
                seal: Seal::Exists,
                through: EdgePath::Outside(vec![KindBits(5)]),
                key: EdgeKey::Unkeyed,
                target: tree::match_node(1, Vec::new(), Vec::new(), CaptureMode::Local),
            }],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let outside_prog = compiler.compile_with_capabilities(&[], caps, &[outside_plan])?;
    let (stop_prov, stop_src) = build_deep_chain_with_stop(1000);
    let (stop_hits, stop_cnt) =
        tree::execute_counted(&outside_prog, &stop_prov, "stop.yaml", &stop_src)?;
    assert_eq!(
        stop_hits.len(),
        1000,
        "only the 1000 nodes above stop(kind=5) may match ancestor outside(5) root(1)"
    );
    assert!(
        stop_cnt.node_calls <= 12_000,
        "Outside stop ancestor walk must stay O(D): node_calls={}",
        stop_cnt.node_calls
    );
    verify_nearest_vs_ancestor_memoization(compiler, caps)
}

fn verify_nearest_vs_ancestor_memoization(
    compiler: &impl compiler::interface::CompilerServicePort,
    caps: ProviderCapabilities,
) -> Result<(), DirectTestError> {
    // 4. `Nearest` vs `Ancestor` semantics with failing nearer candidate and passing higher candidate.
    let nearest_plan = tree::plan(
        tree::match_node(
            2,
            Vec::new(),
            vec![tree::edge(
                Navigation::Nearest,
                Seal::Exists,
                tree::match_node(
                    4,
                    vec![StructuralTest::Fact {
                        property: SyntaxProperty::StaticName,
                        comparison: Comparison::Equal,
                        value: StructuralFactValue::Bytes(WordText::from("good")),
                    }],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let anc_good_plan = tree::plan(
        tree::match_node(
            2,
            Vec::new(),
            vec![tree::edge(
                Navigation::Ancestor,
                Seal::Exists,
                tree::match_node(
                    4,
                    vec![StructuralTest::Fact {
                        property: SyntaxProperty::StaticName,
                        comparison: Comparison::Equal,
                        value: StructuralFactValue::Bytes(WordText::from("good")),
                    }],
                    Vec::new(),
                    CaptureMode::Local,
                ),
            )],
            CaptureMode::Project,
        ),
        Vec::new(),
    );
    let nearest_prog = compiler.compile_with_capabilities(&[], caps, &[nearest_plan])?;
    let anc_good_prog = compiler.compile_with_capabilities(&[], caps, &[anc_good_plan])?;
    assert!(
        nearest_prog.body.clauses[0]
            .vm
            .ops
            .iter()
            .any(|op| { matches!(op, VmOp::NearestNode(data) if data.memo_id != EdgeId(0)) }),
        "empty-target row-independent Nearest probe must emit non-zero memo_id"
    );
    let (near_prov, near_src) = build_nearest_chain(500);
    let (near_hits, near_cnt) =
        tree::execute_counted(&nearest_prog, &near_prov, "near.yaml", &near_src)?;
    let (all_hits, all_cnt) =
        tree::execute_counted(&anc_good_prog, &near_prov, "near.yaml", &near_src)?;
    assert_eq!(
        near_hits.len(),
        500,
        "nearest must stop at failing box_bad and match only the 500 upper nodes"
    );
    assert_eq!(
        all_hits.len(),
        1000,
        "ancestor must continue past failing box_bad and match all 1000 nodes"
    );
    assert!(
        near_cnt.node_calls <= 8_000 && all_cnt.node_calls <= 8_000,
        "Nearest/Ancestor with predicate must stay O(D): near={}, anc={}",
        near_cnt.node_calls,
        all_cnt.node_calls
    );
    Ok(())
}

#[test]
fn p0_7_iterative_descendant_dfs_depth_5000_no_stack_overflow_and_exact_parity()
-> Result<(), DirectTestError> {
    // Run on a deliberately constrained 512 KiB stack so any recursion at depth 5,000 would overflow.
    let handle = thread::Builder::new()
        .name("p0-7-desc-depth-5000".to_owned())
        .stack_size(512 * 1024)
        .spawn(|| -> Result<(), DirectTestError> {
            let compiler = compiler::factory::new(QuietKit);
            let caps = test_caps();
            let (prov, src) = build_deep_chain(5000);

            // 1. Descendant walk reaches depth-5000 leaf AND sees its exact immediate parent on extra_ancestors.
            let deep_desc_plan = tree::plan(
                tree::match_node(
                    1,
                    Vec::new(),
                    vec![tree::edge(
                        Navigation::Descendant,
                        Seal::Exists,
                        tree::match_node(
                            3,
                            Vec::new(),
                            vec![tree::edge(
                                Navigation::Parent,
                                Seal::Exists,
                                tree::match_node(
                                    2,
                                    Vec::new(),
                                    Vec::new(),
                                    CaptureMode::Operand(Count(1)),
                                ),
                            )],
                            CaptureMode::Operand(Count(2)),
                        ),
                    )],
                    CaptureMode::Project,
                ),
                vec![MatchCondition {
                    left: MatchValue::Read(Count(1), MatchProperty::Start),
                    comparison: Comparison::Equal,
                    right: MatchValue::Number(Integer::from(5000_i64)),
                }],
            );
            let deep_prog = compiler.compile_with_capabilities(&[], caps, &[deep_desc_plan])?;
            let (hits, _) = tree::execute_counted(&deep_prog, &prov, "deep5000.rs", &src)?;
            assert_eq!(
                hits.len(),
                1,
                "depth-5000 iterative descendant DFS must find leaf with exact parent at depth 5000"
            );
            verify_descendant_preorder_and_stops(&compiler, caps)
        })
        .expect("spawn depth-5000 thread");
    handle
        .join()
        .expect("depth-5000 thread must not overflow stack")
}

fn build_branch_descendant_plans() -> [MatchPlan; 2] {
    let first_outside_plan = MatchPlan {
        first: MatchClause {
            root: tree::match_node(
                1,
                Vec::new(),
                vec![StructuralEdge {
                    navigation: Navigation::Descendant,
                    seal: Seal::First,
                    through: EdgePath::Outside(vec![KindBits(5)]),
                    key: EdgeKey::Unkeyed,
                    target: tree::match_node(3, Vec::new(), Vec::new(), CaptureMode::Project),
                }],
                CaptureMode::Local,
            ),
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let nested_desc_plan = MatchPlan {
        first: MatchClause {
            root: tree::match_node(
                1,
                Vec::new(),
                vec![tree::edge(
                    Navigation::Descendant,
                    Seal::Exists,
                    tree::match_node(
                        2,
                        Vec::new(),
                        vec![tree::edge(
                            Navigation::Descendant,
                            Seal::Exists,
                            StructuralMatch {
                                line_spatial: LineSpatialFilter::Any,
                                element: MatchElement::Token,
                                kinds: vec![KindBits(9)],
                                tests: Vec::new(),
                                edges: vec![tree::edge(
                                    Navigation::Parent,
                                    Seal::Exists,
                                    tree::match_node(2, Vec::new(), Vec::new(), CaptureMode::Local),
                                )],
                                capture: CaptureMode::Project,
                            },
                        )],
                        CaptureMode::Local,
                    ),
                )],
                CaptureMode::Local,
            ),
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    [first_outside_plan, nested_desc_plan]
}

fn verify_descendant_preorder_and_stops(
    compiler: &impl compiler::interface::CompilerServicePort,
    caps: ProviderCapabilities,
) -> Result<(), DirectTestError> {
    // 2. Exact preorder + `Outside` stops + `Seal::First` + mixed token/node + nested `contains`.
    let branch_nodes = vec![
        harness::make_node(1, 0, 0, 40, vec![1, 4]),
        harness::make_node(5, 0, 0, 18, vec![2, 3]), // stopped subtree when Outside(5)
        harness::make_leaf_node(3, 0, 2, 6, "stopped_leaf"),
        harness::make_leaf_node(3, 0, 8, 12, "stopped_leaf2"),
        harness::make_node(2, 0, 20, 40, vec![5, 6]),
        harness::make_node(2, 0, 21, 29, vec![7]),
        harness::make_leaf_node(3, 0, 31, 35, "second_leaf"),
        harness::make_leaf_node(3, 0, 22, 26, "first_leaf"),
    ];
    let branch_src = b"0123456789012345678901234567890123456789";
    let branch_provider = FixtureProvider {
        nodes: branch_nodes,
        tokens: vec![
            (
                5,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: harness::span(21, 22),
                    significance: TokenSignificance::Significant,
                },
            ),
            (
                6,
                SyntaxToken {
                    kind: KindBits(9),
                    field: FieldCode(0),
                    span: harness::span(31, 32),
                    significance: TokenSignificance::Significant,
                },
            ),
        ],
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let plans = build_branch_descendant_plans();
    let branch_prog = compiler.compile_with_capabilities(&[], caps, &plans)?;
    let exec = harness::make_exec(&branch_provider);
    let mut scratch = exec.new_scratch();
    let branch_hits = exec
        .execute(
            &mut scratch,
            &branch_prog,
            FileContext::from("branch.rs"),
            ByteSlice::from(&branch_src[..]),
            ScreenMode::Screened,
        )?
        .hits;
    let got: Vec<(usize, u32, u32)> = branch_hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        got,
        vec![(0, 22, 26), (1, 21, 22)],
        "Seal::First must pick exact first preorder leaf outside(5) and nested token descendant must preserve ancestors"
    );
    Ok(())
}

#[test]
fn p0_11_audited_directives_5000_findings_and_5000_irrelevant_noqa_is_linear_and_exact()
-> Result<(), DirectTestError> {
    let compiler = compiler::factory::new(QuietKit);
    let caps = test_caps();
    let directive = WordText::from(
        r"^\s*(?:(?P<file>file:\s*noqa)|(?P<same>noqa)|(?P<disable>disable)|(?P<disable_span>disable_span)|(?P<disable_flat>disable_flat)|(?P<enable>enable)|(?P<lines>lines\s+\d+))(?::\s*(?P<list>.*?))?\s*$"
            .to_owned(),
    );
    let entry = WordText::from("(?P<name>[A-Z][A-Z0-9]+)".to_owned());

    let f401_plan = MatchPlan {
        first: MatchClause {
            root: tree::match_node(2, Vec::new(), Vec::new(), CaptureMode::Project),
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Comments {
                directive: directive.clone(),
                entry: entry.clone(),
                rules: Box::new([WordText::from("F401")]),
            },
        },
        alternatives: Vec::new(),
    };
    let ruf100_plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::File,
                kinds: Vec::new(),
                tests: Vec::new(),
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::AuditComments {
                directive,
                entry,
                rules: Box::new([WordText::from("RUF100")]),
            },
        },
        alternatives: Vec::new(),
    };
    let prog = compiler.compile_with_capabilities(&[], caps, &[f401_plan, ruf100_plan])?;

    // Part A: 5,000 F401 findings + 5,000 irrelevant `# noqa: E501` directives.
    let count = 5_000_usize;
    let mut src = Vec::with_capacity(count * 24);
    let mut nodes = Vec::with_capacity(count + 1);
    let mut comments = Vec::with_capacity(count);
    let mut children = Vec::with_capacity(count);
    nodes.push(harness::make_node(1, 0, 0, 0, Vec::new()));
    for idx in 0..count {
        let line_start = u32::try_from(src.len()).unwrap_or(0);
        src.extend_from_slice(b"import x  # noqa: E501\n");
        let hit_end = line_start + 8;
        let comment_start = line_start + 10;
        let comment_end = line_start + 22;
        children.push(idx + 1);
        nodes.push(harness::make_node(2, 0, line_start, hit_end, Vec::new()));
        comments.push(RawComment {
            span: harness::span(comment_start, comment_end),
            body: harness::span(comment_start + 1, comment_end),
        });
    }
    let total_end = u32::try_from(src.len()).unwrap_or(0);
    nodes[0].facts.span.end = Offset(total_end);
    nodes[0].children = children;
    let provider = FixtureProvider {
        nodes,
        tokens: Vec::new(),
        comments,
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let started = Instant::now();
    let hits = harness::run_screened(&provider, &prog, "many_noqa.py", &src)?;
    let elapsed = started.elapsed();
    let f401_count = hits.iter().filter(|hit| hit.rule.0 == 0).count();
    let ruf100_count = hits.iter().filter(|hit| hit.rule.0 == 1).count();
    assert_eq!(f401_count, count, "all 5,000 F401 findings must survive");
    assert_eq!(
        ruf100_count, count,
        "all 5,000 unused `# noqa: E501` directives must be audited by RUF100"
    );
    assert!(
        elapsed.as_millis() < 50,
        "5,000 findings + 5,000 irrelevant noqa took {}ms (must run in <50ms)",
        elapsed.as_millis()
    );
    verify_audited_directive_source_priority(&prog)
}

fn verify_audited_directive_source_priority(
    prog: &crate::direct_match::schema::DirectProgram,
) -> Result<(), DirectTestError> {
    // Part B: Exact source-order priority across blanket, named, disable_flat (Overlap),
    // disable_span (Contain), and duplicate code reporting.
    let mut prio_src = Vec::new();
    let mut prio_comments = Vec::new();
    let mut prio_nodes = vec![harness::make_node(1, 0, 0, 0, Vec::new())];
    let mut prio_children = Vec::new();

    let push_line = |buf: &mut Vec<u8>, text: &[u8]| -> (u32, u32) {
        let start = u32::try_from(buf.len()).unwrap_or(0);
        buf.extend_from_slice(text);
        let end = u32::try_from(buf.len()).unwrap_or(0);
        (start, end)
    };
    let (l0_s, l0_e) = push_line(&mut prio_src, b"# disable_flat: F401\n");
    prio_comments.push(RawComment {
        span: harness::span(l0_s, l0_e - 1),
        body: harness::span(l0_s + 1, l0_e - 1),
    });
    let (l1_s, l1_e) = push_line(&mut prio_src, b"import a  # noqa: F401\n");
    prio_children.push(prio_nodes.len());
    prio_nodes.push(harness::make_node(2, 0, l1_s, l1_s + 8, Vec::new()));
    let c1_span = harness::span(l1_s + 10, l1_e - 1);
    prio_comments.push(RawComment {
        span: c1_span,
        body: harness::span(l1_s + 11, l1_e - 1),
    });
    let (l2_s, l2_e) = push_line(&mut prio_src, b"# enable: F401\n");
    prio_comments.push(RawComment {
        span: harness::span(l2_s, l2_e - 1),
        body: harness::span(l2_s + 1, l2_e - 1),
    });
    let (l3_s, l3_e) = push_line(&mut prio_src, b"import b  # noqa: F401, F401\n");
    prio_children.push(prio_nodes.len());
    prio_nodes.push(harness::make_node(2, 0, l3_s, l3_s + 8, Vec::new()));
    let c3_span = harness::span(l3_s + 10, l3_e - 1);
    prio_comments.push(RawComment {
        span: c3_span,
        body: harness::span(l3_s + 11, l3_e - 1),
    });
    let (l4_s, l4_e) = push_line(&mut prio_src, b"import c  # noqa\n");
    prio_children.push(prio_nodes.len());
    prio_nodes.push(harness::make_node(2, 0, l4_s, l4_s + 8, Vec::new()));
    prio_comments.push(RawComment {
        span: harness::span(l4_s + 10, l4_e - 1),
        body: harness::span(l4_s + 11, l4_e - 1),
    });
    let (l5_s, l5_e) = push_line(&mut prio_src, b"# disable_span: F401\n");
    prio_comments.push(RawComment {
        span: harness::span(l5_s, l5_e - 1),
        body: harness::span(l5_s + 1, l5_e - 1),
    });
    let (l6_s, l6_e) = push_line(&mut prio_src, b"import d  # noqa\n");
    prio_children.push(prio_nodes.len());
    prio_nodes.push(harness::make_node(2, 0, l6_s, l6_s + 8, Vec::new()));
    let c6_span = harness::span(l6_s + 10, l6_e - 1);
    prio_comments.push(RawComment {
        span: c6_span,
        body: harness::span(l6_s + 11, l6_e - 1),
    });
    prio_nodes[0].facts.span.end = Offset(u32::try_from(prio_src.len()).unwrap_or(0));
    prio_nodes[0].children = prio_children;

    let prio_provider = FixtureProvider {
        nodes: prio_nodes,
        tokens: Vec::new(),
        comments: prio_comments,
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let exec_prio = harness::make_exec(&prio_provider);
    let mut scratch = exec_prio.new_scratch();
    let prio_hits = exec_prio
        .execute(
            &mut scratch,
            prog,
            FileContext::from("prio.py"),
            ByteSlice::from(&*prio_src),
            ScreenMode::Screened,
        )?
        .hits;
    let got_prio: Vec<(usize, u32, u32)> = prio_hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    assert_eq!(
        got_prio,
        vec![
            (1, c1_span.start.0, c1_span.end.0),
            (1, c3_span.start.0, c3_span.end.0),
            (1, c6_span.start.0, c6_span.end.0),
        ],
        "exact source-order priority must mark earlier disable/disable_span used and audit shadowed/duplicate directives"
    );
    Ok(())
}
