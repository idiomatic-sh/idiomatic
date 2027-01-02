//! Bounded streaming `HitSlab` flush tests proving peak capacity stays `<= 32_768` across
//! 50,000+ AST and flat token-root hits with bit-for-bit exact directives, exclusions, dedup,
//! audits, and file-stream windows.

#![cfg(test)]

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::concepts::decision_dag::interface::DecisionDagServicePort;
use super::super::super::concepts::matched_hits::schema::MatchedHits;
use super::super::super::concepts::matcher::interface::MatcherServicePort;
use super::super::super::concepts::vm_ir::schema::SourceBytes;
use super::super::super::concepts::{
    decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use super::super::super::interface::{
    DirectHitSinkServicePort, DirectMatchServicePort, DirectMatchStreamServicePort as _,
};
use super::super::super::schema::{
    DirectHit, DirectProgram, ExecutionProfile, FileContext, FileExecutionOutcome, NodeIdentity,
    RuleOrdinal, WalkObserver,
};
use super::super::super::types::{
    DirectExtractPlan, ProfiledStreamExecutionRequest, StreamBind, StreamExecutionRequest,
};
use super::super::harness::fixtures::{
    self as harness, DirectTestError, FixtureNode, FixtureNodeId, FixtureProvider, FixtureTree,
    QuietKit,
};
use crate::walk_runner::concepts::walk_pass;
use crate::walk_runner::concepts::walk_pass::interface::{
    WalkPassServicePort, WalkPassSessionServicePort as _,
};
use crate::walk_runner::concepts::walk_pass::types::{PassInput, PassSessionBind};
use crate::walk_runner::types::WalkPhase;
use ryo_language::author::types::ByteSlice;
use ryo_language::connection::concepts::vocabulary::constants::EMPTY_WALK_VOCABULARY;
use ryo_language::connection::concepts::vocabulary::types::WalkVocabulary;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::RawComment;
use ryo_language::walk::concepts::syntax_tree::schema::{
    NodeFacts, OperatorTag, SyntaxToken, TokenSignificance,
};
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    SyntaxTreeProviderServicePort, SyntaxTreeSessionServicePort,
};
use ryo_language::walk::concepts::syntax_tree_provider::types::{
    ProviderIdentity, TreeSessionContext,
};
use ryo_language::walk::concepts::tree_consumer::interface::{
    TreeConsumerServicePort, TreeWalkServicePort as _,
};
use ryo_language::{
    ByteSpan, FieldCode, Flag, KindBits, NameText, ProviderCapabilities, SyntaxAcceptance,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EmissionPolicy, LineSpatialFilter, MatchClause, MatchCondition,
    MatchElement, MatchExtent, MatchPlan, MatchProperty, MatchValue, StructuralMatch,
    StructuralTest,
};
use ryo_relations::description::types::WordText;
use ryo_relations::table::types::Count;
use std::cell::Cell;

const DIRECTIVE_RX: &str = r"(?s)^\s*(?:(?P<same>disable-line)|(?P<next>disable-next-line)|(?P<disable>disable)|(?P<enable>enable))(?:\s+(?P<list>.*?))?$";
const ENTRY_RX: &str = r"(?:^|,)\s*(?P<name>[^,\s]+)\s*";

const KIND_ROOT: KindBits = KindBits(1);
const KIND_CALL: KindBits = KindBits(2);
const KIND_EXCL: KindBits = KindBits(3);
const KIND_TOK: KindBits = KindBits(4);

/// Peak `HitSlab` capacity and chunk flush counts recorded during a `WalkPass`.
struct SlabTelemetry {
    chunks_flushed: usize,
    total_flushed_hits: usize,
    peak_headers_cap: usize,
    final_headers_cap: usize,
    final_hits: usize,
}

fn measure_pass_slab<P, M, Td>(
    pass_svc: &P,
    matcher_svc: &M,
    trie_svc: &Td,
    program: &DirectProgram,
    tree: &FixtureTree<'_>,
    source: &[u8],
) -> Result<SlabTelemetry, DirectTestError>
where
    P: WalkPassServicePort,
    M: MatcherServicePort,
    Td: DecisionDagServicePort,
{
    let mut pass_scratch = pass_svc.new_scratch();
    let mut matcher_scratch = matcher_svc.new_scratch();
    let mut trie_scratch = trie_svc.new_scratch();
    assert_eq!(
        pass_svc.screen_file(
            &mut pass_scratch,
            program,
            FileContext::from("mega.rs"),
            SourceBytes(source)
        ),
        Flag::Raised
    );
    trie_svc.reset_file(&mut trie_scratch, Count(program.body.clauses.len()));
    let mut matcher_sess = M::Session::from((matcher_svc, &mut matcher_scratch, tree));
    let mut trie_sess = Td::Session::from((trie_svc, &mut trie_scratch, tree));
    let mut observer = WalkObserver::Quiet;
    let mut slab = MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    };
    let mut chunks_flushed = 0_usize;
    let mut total_flushed_hits = 0_usize;
    let mut peak_headers_cap = 0_usize;
    {
        let mut sess = P::Session::from(PassSessionBind {
            owner: pass_svc,
            scratch: &mut pass_scratch,
            tree,
            matcher: &mut matcher_sess,
            decision_dag: &mut trie_sess,
            input: PassInput {
                program,
                source: SourceBytes(source),
                observer: &mut observer,
            },
            on_chunk: |chunk: &mut MatchedHits<FixtureNodeId>| {
                chunks_flushed += 1;
                total_flushed_hits += chunk.headers.len();
                peak_headers_cap = peak_headers_cap.max(chunk.headers.capacity());
                Ok(())
            },
        });
        let tok_plan = sess.prepare_emit(program);
        sess.execute_pass(WalkPhase::Emit, tok_plan, &mut slab)?;
    }
    let final_headers_cap = slab.headers.capacity();
    peak_headers_cap = peak_headers_cap.max(final_headers_cap);
    Ok(SlabTelemetry {
        chunks_flushed,
        total_flushed_hits,
        peak_headers_cap,
        final_headers_cap,
        final_hits: slab.headers.len(),
    })
}

fn comments_policy(rule_name: &str) -> EmissionPolicy {
    EmissionPolicy::Comments {
        rules: Box::new([WordText::from(rule_name.to_owned())]),
        directive: WordText::from(DIRECTIVE_RX.to_owned()),
        entry: WordText::from(ENTRY_RX.to_owned()),
    }
}

fn audit_policy(rule_name: &str) -> EmissionPolicy {
    EmissionPolicy::AuditComments {
        rules: Box::new([WordText::from(rule_name.to_owned())]),
        directive: WordText::from(DIRECTIVE_RX.to_owned()),
        entry: WordText::from(ENTRY_RX.to_owned()),
    }
}

fn build_50k_ast_fixture(total_items: usize) -> (Vec<u8>, FixtureProvider, Vec<ByteSpan>) {
    let mut source = Vec::with_capacity(total_items * 12);
    let mut nodes = Vec::with_capacity(total_items + 1);
    let mut comments = Vec::new();
    let mut root_children = Vec::with_capacity(total_items);
    let mut call_spans = Vec::with_capacity(total_items);
    nodes.push(FixtureNode {
        facts: NodeFacts {
            kind: KIND_ROOT,
            field: FieldCode(0),
            tag: OperatorTag::Absent,
            span: harness::span(0, 0),
        },
        children: Vec::new(),
        fact_name: None,
        fact_number: None,
    });
    for idx in 0..total_items {
        if idx % 1_000 == 0 {
            let c_start = u32::try_from(source.len()).unwrap_or(u32::MAX);
            source.extend_from_slice(b"// disable-next-line r0\n");
            let c_end = u32::try_from(source.len() - 1).unwrap_or(u32::MAX);
            comments.push(RawComment {
                span: harness::span(c_start, c_end),
                body: harness::span(c_start + 2, c_end),
            });
        }
        let start_off = u32::try_from(source.len()).unwrap_or(u32::MAX);
        if idx % 500 == 0 {
            source.extend_from_slice(b"skip()\n");
        } else {
            source.extend_from_slice(b"call()\n");
        }
        let end_off = u32::try_from(source.len() - 1).unwrap_or(u32::MAX);
        let item_span = harness::span(start_off, end_off);
        call_spans.push(item_span);
        root_children.push(nodes.len());
        nodes.push(FixtureNode {
            facts: NodeFacts {
                kind: KIND_CALL,
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: item_span,
            },
            children: Vec::new(),
            fact_name: None,
            fact_number: Some(i64::try_from(idx).unwrap_or(0)),
        });
    }
    let total_len = u32::try_from(source.len()).unwrap_or(u32::MAX);
    nodes[0].facts.span = harness::span(0, total_len);
    nodes[0].children = root_children;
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
    (source, provider, call_spans)
}

fn build_50k_ast_plans() -> Vec<MatchPlan> {
    let call_root = |tests: Vec<StructuralTest>| StructuralMatch {
        element: MatchElement::Node,
        kinds: vec![KIND_CALL],
        line_spatial: LineSpatialFilter::Any,
        capture: CaptureMode::Project,
        tests,
        edges: Vec::new(),
    };
    let rule0 = MatchPlan {
        first: MatchClause {
            root: call_root(Vec::new()),
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: comments_policy("r0"),
        },
        alternatives: vec![MatchClause {
            root: call_root(vec![StructuralTest::Source(WordText::from(
                "skip()".to_owned(),
            ))]),
            extent: MatchExtent::Exclude(Count(0)),
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        }],
    };
    let dup_clause = MatchClause {
        root: call_root(Vec::new()),
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let rule1 = MatchPlan {
        first: dup_clause.clone(),
        alternatives: vec![dup_clause],
    };
    let rule2 = MatchPlan {
        first: MatchClause {
            root: call_root(Vec::new()),
            extent: MatchExtent::Single,
            conditions: vec![MatchCondition {
                left: MatchValue::PriorCountInFile(Box::new(MatchValue::Read(
                    Count(0),
                    MatchProperty::Text,
                ))),
                comparison: Comparison::Equal,
                right: MatchValue::Number(0_i64.into()),
            }],
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    vec![rule0, rule1, rule2]
}

fn run_slab_probe(
    provider: &FixtureProvider,
    program: &DirectProgram,
    source: &[u8],
) -> Result<SlabTelemetry, DirectTestError> {
    let sc_eval = evaluator::factory::new(flow_reachability::factory::new(QuietKit), QuietKit);
    let pass_svc = walk_pass::factory::new(
        screener::factory::new(sc_eval, QuietKit),
        token_roots::factory::new(QuietKit),
        QuietKit,
    );
    let matcher_svc = matcher::factory::new(QuietKit);
    let trie_svc = decision_dag::factory::new(QuietKit);
    let tree = FixtureTree(provider);
    measure_pass_slab(&pass_svc, &matcher_svc, &trie_svc, program, &tree, source)
}

#[test]
fn streaming_50k_ast_hits_bounded_slab_with_directives_exclusions_dedup_and_windows()
-> Result<(), DirectTestError> {
    const TOTAL_ITEMS: usize = 50_000;
    let (source, provider, call_spans) = build_50k_ast_fixture(TOTAL_ITEMS);
    let plans = build_50k_ast_plans();
    let program = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        provider.capabilities(),
        &plans,
    )?;
    let telem = run_slab_probe(&provider, &program, &source)?;
    assert!(
        telem.chunks_flushed >= 12,
        "200k raw hits must trigger >= 12 streaming flushes, saw {}",
        telem.chunks_flushed
    );
    assert_eq!(telem.total_flushed_hits + telem.final_hits, TOTAL_ITEMS * 4);
    assert!(
        telem.peak_headers_cap <= 32_768 && telem.final_headers_cap <= 32_768,
        "HitSlab headers capacity must stay <= 32_768, saw peak={} final={}",
        telem.peak_headers_cap,
        telem.final_headers_cap
    );

    let mut exec = harness::make_exec(&provider);
    let mut actual = exec
        .execute(
            &program,
            FileContext::from("mega.rs"),
            ByteSlice::from(source.as_slice()),
        )?
        .hits;
    actual.sort_unstable();

    let mut expected = Vec::with_capacity(TOTAL_ITEMS * 2);
    for (idx, &item_span) in call_spans.iter().enumerate() {
        let id = NodeIdentity {
            start: item_span.start,
            end: item_span.end,
            kind: KIND_CALL,
        };
        if idx % 500 != 0 {
            expected.push(DirectHit {
                rule: RuleOrdinal(0),
                id,
                start: item_span.start,
                end: item_span.end,
            });
        }
        expected.push(DirectHit {
            rule: RuleOrdinal(1),
            id,
            start: item_span.start,
            end: item_span.end,
        });
        if idx == 0 || idx == 1 {
            expected.push(DirectHit {
                rule: RuleOrdinal(2),
                id,
                start: item_span.start,
                end: item_span.end,
            });
        }
    }
    expected.sort_unstable();
    assert_eq!(
        actual, expected,
        "50k-hit streaming flush output must match reference bit-for-bit"
    );
    Ok(())
}

fn build_50k_token_fixture(total_tokens: usize) -> (Vec<u8>, FixtureProvider, Vec<DirectHit>) {
    let mut source = Vec::with_capacity(total_tokens * 5);
    let mut tokens = Vec::with_capacity(total_tokens);
    let mut expected = Vec::with_capacity(total_tokens);
    for idx in 0..total_tokens {
        let start_off = u32::try_from(source.len()).unwrap_or(u32::MAX);
        let tok_bytes: &[u8] = match idx % 3 {
            0 => b"foo1",
            1 => b"bar2",
            _ => b"baz3",
        };
        source.extend_from_slice(tok_bytes);
        let end_off = u32::try_from(source.len()).unwrap_or(u32::MAX);
        source.push(b' ');
        let tok_span = harness::span(start_off, end_off);
        tokens.push((
            0_usize,
            SyntaxToken {
                kind: KIND_TOK,
                field: FieldCode(0),
                span: tok_span,
                significance: TokenSignificance::Significant,
            },
        ));
        expected.push(DirectHit {
            rule: RuleOrdinal(idx % 3),
            id: NodeIdentity {
                start: tok_span.start,
                end: tok_span.end,
                kind: KIND_TOK,
            },
            start: tok_span.start,
            end: tok_span.end,
        });
    }
    let total_len = u32::try_from(source.len()).unwrap_or(u32::MAX);
    let provider = FixtureProvider {
        nodes: vec![FixtureNode {
            facts: NodeFacts {
                kind: KIND_ROOT,
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: harness::span(0, total_len),
            },
            children: Vec::new(),
            fact_name: None,
            fact_number: None,
        }],
        tokens,
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    (source, provider, expected)
}

#[test]
fn streaming_50k_flat_tokens_bounded_slab_and_exact_hits() -> Result<(), DirectTestError> {
    let (source, provider, mut expected) = build_50k_token_fixture(50_000);
    let make_tok_plan = |pat: &str| MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Token,
                kinds: vec![KIND_TOK],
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
        make_tok_plan("^foo[0-9]+$"),
        make_tok_plan("^bar[0-9]+$"),
        make_tok_plan("^baz[0-9]+$"),
    ];
    let program = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        provider.capabilities(),
        &plans,
    )?;
    let telem = run_slab_probe(&provider, &program, &source)?;
    assert!(
        telem.chunks_flushed >= 3,
        "50k flat token hits must flush >= 3 chunks, saw {}",
        telem.chunks_flushed
    );
    assert!(
        telem.peak_headers_cap <= 32_768,
        "flat-token HitSlab peak headers capacity must stay <= 32_768, saw {}",
        telem.peak_headers_cap
    );

    let mut exec = harness::make_exec(&provider);
    let mut actual = exec
        .execute(
            &program,
            FileContext::from("tokens.rs"),
            ByteSlice::from(source.as_slice()),
        )?
        .hits;
    actual.sort_unstable();
    expected.sort_unstable();
    assert_eq!(actual, expected);
    Ok(())
}

fn build_20k_audit_fixture(total_items: usize) -> (Vec<u8>, FixtureProvider, ByteSpan) {
    let mut source = Vec::with_capacity(total_items * 12);
    let mut nodes = Vec::with_capacity(total_items + 1);
    let mut comments = Vec::new();
    let mut root_children = Vec::with_capacity(total_items);
    let mut unused_dir_span = harness::span(0, 0);
    nodes.push(FixtureNode {
        facts: NodeFacts {
            kind: KIND_ROOT,
            field: FieldCode(0),
            tag: OperatorTag::Absent,
            span: harness::span(0, 0),
        },
        children: Vec::new(),
        fact_name: None,
        fact_number: None,
    });
    for idx in 0..total_items {
        if idx == 18_000 {
            let c_start = u32::try_from(source.len()).unwrap_or(u32::MAX);
            source.extend_from_slice(b"// disable-next-line r0\n");
            let c_end = u32::try_from(source.len() - 1).unwrap_or(u32::MAX);
            unused_dir_span = harness::span(c_start, c_end);
            comments.push(RawComment {
                span: unused_dir_span,
                body: harness::span(c_start + 2, c_end),
            });
        }
        let start_off = u32::try_from(source.len()).unwrap_or(u32::MAX);
        if idx == 18_000 {
            source.extend_from_slice(b"excl()\n");
        } else {
            source.extend_from_slice(b"call()\n");
        }
        let end_off = u32::try_from(source.len() - 1).unwrap_or(u32::MAX);
        root_children.push(nodes.len());
        nodes.push(FixtureNode {
            facts: NodeFacts {
                kind: if idx == 18_000 { KIND_EXCL } else { KIND_CALL },
                field: FieldCode(0),
                tag: OperatorTag::Absent,
                span: harness::span(start_off, end_off),
            },
            children: Vec::new(),
            fact_name: None,
            fact_number: None,
        });
    }
    let total_len = u32::try_from(source.len()).unwrap_or(u32::MAX);
    nodes[0].facts.span = harness::span(0, total_len);
    nodes[0].children = root_children;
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
    (source, provider, unused_dir_span)
}

#[test]
fn streaming_20k_audit_comments_with_exclusions_exact_across_chunks() -> Result<(), DirectTestError>
{
    const TOTAL_ITEMS: usize = 20_000;
    let (source, provider, unused_dir_span) = build_20k_audit_fixture(TOTAL_ITEMS);
    let rule0 = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KIND_CALL, KIND_EXCL],
                line_spatial: LineSpatialFilter::Any,
                capture: CaptureMode::Project,
                tests: Vec::new(),
                edges: Vec::new(),
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: comments_policy("r0"),
        },
        alternatives: vec![MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KIND_EXCL],
                line_spatial: LineSpatialFilter::Any,
                capture: CaptureMode::Project,
                tests: Vec::new(),
                edges: Vec::new(),
            },
            extent: MatchExtent::Exclude(Count(0)),
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: EmissionPolicy::Unconditional,
        }],
    };
    let audit_rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                element: MatchElement::Node,
                kinds: vec![KIND_ROOT],
                line_spatial: LineSpatialFilter::Any,
                capture: CaptureMode::Project,
                tests: Vec::new(),
                edges: Vec::new(),
            },
            extent: MatchExtent::Single,
            conditions: Vec::new(),
            or_groups: Vec::new(),
            suppression: audit_policy("unused-disable"),
        },
        alternatives: Vec::new(),
    };
    let program = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        provider.capabilities(),
        &[rule0, audit_rule],
    )?;
    let mut exec = harness::make_exec(&provider);
    let hits = exec
        .execute(
            &program,
            FileContext::from("audit.rs"),
            ByteSlice::from(source.as_slice()),
        )?
        .hits;
    let rule0_hits = hits.iter().filter(|hit| hit.rule == RuleOrdinal(0)).count();
    let audit_hits: Vec<ByteSpan> = hits
        .iter()
        .filter(|hit| hit.rule == RuleOrdinal(1))
        .map(|hit| ByteSpan {
            start: hit.start,
            end: hit.end,
        })
        .collect();
    assert_eq!(rule0_hits, TOTAL_ITEMS - 1);
    assert_eq!(
        audit_hits,
        vec![unused_dir_span],
        "excluded governed hit in chunk 2 must NOT mark disable-next-line directive as used"
    );
    Ok(())
}

/// Chunk-recording `DirectHitSinkServicePort` verifying bounded streaming flushes on mega-hit files.
struct ChunkRecordingSink {
    chunks_seen: usize,
    max_chunk_len: usize,
    hits: Vec<DirectHit>,
}

impl DirectHitSinkServicePort for ChunkRecordingSink {
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError> {
        self.chunks_seen += 1;
        self.max_chunk_len = self.max_chunk_len.max(hits.len());
        self.hits.extend_from_slice(hits);
        Ok(())
    }
}

fn run_profiled_stream<E: DirectMatchServicePort, H: DirectHitSinkServicePort>(
    exec: &mut E,
    sink: &mut H,
    request: ProfiledStreamExecutionRequest<'_>,
) -> Result<FileExecutionOutcome, WalkError> {
    let mut stream = E::StreamSession::from(StreamBind {
        service: exec,
        sink,
    });
    stream.execute_and_extract_profiled_streaming(request)
}

#[test]
fn streaming_direct_hit_sink_flushes_bounded_deduped_chunks_with_exact_profile()
-> Result<(), DirectTestError> {
    const TOTAL_ITEMS: usize = 50_000;
    let (source, provider, _) = build_50k_ast_fixture(TOTAL_ITEMS);
    let plans = build_50k_ast_plans();
    let program = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        provider.capabilities(),
        &plans,
    )?;
    assert_eq!(
        program.body.rule_chunk_streamable[0],
        Flag::Lowered,
        "rule 0 has an exclude clause and must buffer until Phase-2 exclude"
    );
    assert_eq!(
        program.body.rule_chunk_streamable[1],
        Flag::Raised,
        "rule 1 has duplicate root-anchored clauses with no excludes and must stream in bounded chunks"
    );
    assert_eq!(
        program.body.rule_chunk_streamable[2],
        Flag::Lowered,
        "rule 2 has a file-stream window condition and must buffer until finish"
    );

    let mut exec = harness::make_exec(&provider);
    let mut reference = exec
        .execute(
            &program,
            FileContext::from("mega.rs"),
            ByteSlice::from(source.as_slice()),
        )?
        .hits;
    reference.sort_unstable();

    let mut sink = ChunkRecordingSink {
        chunks_seen: 0,
        max_chunk_len: 0,
        hits: Vec::new(),
    };
    let mut profile = ExecutionProfile::from(&program);
    let outcome = run_profiled_stream(
        &mut exec,
        &mut sink,
        ProfiledStreamExecutionRequest {
            program: &program,
            extract: DirectExtractPlan::None,
            file: FileContext::from("mega.rs"),
            source: ByteSlice::from(source.as_slice()),
            profile: &mut profile,
        },
    )?;
    assert!(
        sink.chunks_seen >= 3,
        "50k streamable rule-1 hits must flush >= 3 bounded chunks, saw {}",
        sink.chunks_seen
    );
    assert!(
        sink.max_chunk_len <= 32_768,
        "streamed DirectHit chunk must stay bounded <= 32_768, saw {}",
        sink.max_chunk_len
    );
    let mut streamed = sink.hits;
    streamed.extend(outcome.hits);
    assert_eq!(profile.emitted_hits.0, streamed.len());
    streamed.sort_unstable();
    assert_eq!(
        streamed, reference,
        "streaming DirectHitSink output must match non-streaming reference bit-for-bit"
    );
    Ok(())
}

/// Sink that aborts streaming immediately on the first delivered mid-file chunk.
struct AbortOnFirstChunkSink {
    chunks_seen: usize,
    first_chunk_len: usize,
    abort_err: WalkError,
}

impl DirectHitSinkServicePort for AbortOnFirstChunkSink {
    fn on_hits(&mut self, hits: &[DirectHit]) -> Result<(), WalkError> {
        self.chunks_seen += 1;
        if self.chunks_seen == 1 {
            self.first_chunk_len = hits.len();
        }
        Err(self.abort_err)
    }
}

fn probe_abort<E: DirectMatchServicePort>(
    exec: &mut E,
    program: &DirectProgram,
    source: &[u8],
    abort_err: WalkError,
    profile: Option<&mut ExecutionProfile>,
    diagnosed: bool,
) -> (Result<FileExecutionOutcome, WalkError>, usize, usize) {
    let mut sink = AbortOnFirstChunkSink {
        chunks_seen: 0,
        first_chunk_len: 0,
        abort_err,
    };
    let mut s = E::StreamSession::from(StreamBind {
        service: exec,
        sink: &mut sink,
    });
    let (file, src, extract) = (
        FileContext::from("mega.rs"),
        ByteSlice::from(source),
        DirectExtractPlan::None,
    );
    let res = match (profile, diagnosed) {
        (Some(profile), false) => {
            s.execute_and_extract_profiled_streaming(ProfiledStreamExecutionRequest {
                program,
                extract,
                file,
                source: src,
                profile,
            })
        }
        (Some(profile), true) => {
            s.execute_and_extract_diagnosed_profiled_streaming(ProfiledStreamExecutionRequest {
                program,
                extract,
                file,
                source: src,
                profile,
            })
        }
        (None, false) => s.execute_and_extract_streaming(StreamExecutionRequest {
            program,
            extract,
            file,
            source: src,
        }),
        (None, true) => s.execute_and_extract_diagnosed_streaming(StreamExecutionRequest {
            program,
            extract,
            file,
            source: src,
        }),
    };
    drop(s);
    (res, sink.chunks_seen, sink.first_chunk_len)
}

#[test]
fn streaming_direct_hit_sink_delivers_mid_file_chunks_and_aborts_immediately_on_error()
-> Result<(), DirectTestError> {
    const TOTAL_ITEMS: usize = 50_000;
    let (source, provider, _) = build_50k_ast_fixture(TOTAL_ITEMS);
    let plans = build_50k_ast_plans();
    let program = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        provider.capabilities(),
        &plans,
    )?;
    let mut exec = harness::make_exec(&provider);
    for diagnosed in [false, true] {
        let mut profile = ExecutionProfile::from(&program);
        let (res, chunks, first_len) = probe_abort(
            &mut exec,
            &program,
            &source,
            WalkError::Library,
            Some(&mut profile),
            diagnosed,
        );
        assert_eq!(res.err(), Some(WalkError::Library));
        assert_eq!(chunks, 1);
        assert!(first_len > 0 && first_len <= 32_768);
        assert!(
            profile.nodes_visited.0 < TOTAL_ITEMS,
            "must halt mid-file, visited {}",
            profile.nodes_visited.0
        );
        let (qres, qchunks, qlen) = probe_abort(
            &mut exec,
            &program,
            &source,
            WalkError::Rejected,
            None,
            diagnosed,
        );
        assert_eq!(qres.err(), Some(WalkError::Rejected));
        assert_eq!(qchunks, 1);
        assert!(qlen > 0 && qlen <= 32_768);
    }
    Ok(())
}

/// Protocol-violating provider that runs an AST `C::Walk` on 50k nodes and then returns `Rejected`.
struct LateRejectProvider(FixtureProvider);

struct LateRejectSession<'a, C>(&'a LateRejectProvider, &'a mut C);

impl<'a, C> From<(&'a LateRejectProvider, TreeSessionContext<'a, C, ()>)>
    for LateRejectSession<'a, C>
{
    fn from(
        (
            provider,
            TreeSessionContext {
                consumer,
                storage: _,
            },
        ): (&'a LateRejectProvider, TreeSessionContext<'a, C, ()>),
    ) -> Self {
        Self(provider, consumer)
    }
}

impl<C: TreeConsumerServicePort> SyntaxTreeSessionServicePort for LateRejectSession<'_, C> {
    fn open_tree(
        &mut self,
        _file: NameText<'_>,
        _source: ByteSlice<'_>,
    ) -> Result<SyntaxAcceptance, WalkError> {
        let tree = FixtureTree(&self.0.0);
        C::Walk::from((&mut *self.1, &tree)).run()?;
        Ok(SyntaxAcceptance::Rejected)
    }
}

impl SyntaxTreeProviderServicePort for LateRejectProvider {
    type Storage = ();
    type Session<'a, C: TreeConsumerServicePort + 'a>
        = LateRejectSession<'a, C>
    where
        Self: 'a;

    fn storage(&self) -> Self::Storage {}

    fn provider_identity(&self) -> ProviderIdentity {
        ProviderIdentity::from(String::from("late-reject-protocol-violation-provider"))
    }

    fn grammar(&self) -> WalkVocabulary {
        EMPTY_WALK_VOCABULARY
    }

    fn capabilities(&self) -> ProviderCapabilities {
        self.0.capabilities()
    }
}

#[test]
fn late_reject_after_ast_walk_fails_closed_with_library_error() -> Result<(), DirectTestError> {
    const TOTAL_ITEMS: usize = 50_000;
    let (source, inner, _) = build_50k_ast_fixture(TOTAL_ITEMS);
    let provider = LateRejectProvider(inner);
    let plans = build_50k_ast_plans();
    let program = compiler::factory::new(QuietKit).compile_with_capabilities(
        &[],
        provider.capabilities(),
        &plans,
    )?;
    let mut exec = harness::make_exec(&provider);

    // 1. Ordinary execution must fail closed with `WalkError::Library`.
    let ordinary = exec.execute(
        &program,
        FileContext::from("late_reject.rs"),
        ByteSlice::from(source.as_slice()),
    );
    assert_eq!(ordinary.err(), Some(WalkError::Library));

    // 2. Streaming execution must also fail closed with `WalkError::Library`.
    let mut sink = ChunkRecordingSink {
        chunks_seen: 0,
        max_chunk_len: 0,
        hits: Vec::new(),
    };
    let streamed = {
        let mut stream = make_stream_session(&mut exec, &mut sink);
        stream.execute_and_extract_streaming(StreamExecutionRequest {
            program: &program,
            extract: DirectExtractPlan::None,
            file: FileContext::from("late_reject.rs"),
            source: ByteSlice::from(source.as_slice()),
        })
    };
    assert_eq!(streamed.err(), Some(WalkError::Library));
    assert!(
        sink.chunks_seen >= 3,
        "streaming sink saw mid-walk chunks before protocol violation, got {}",
        sink.chunks_seen
    );
    Ok(())
}

fn make_stream_session<'a, E: DirectMatchServicePort, H: DirectHitSinkServicePort>(
    service: &'a mut E,
    sink: &'a mut H,
) -> E::StreamSession<'a, H> {
    E::StreamSession::from(StreamBind { service, sink })
}
