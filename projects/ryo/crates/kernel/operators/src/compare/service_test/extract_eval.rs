//! Canonical Stage-1 extraction evaluation tests (R2-P0-09 & R2-P0-14):
//! windows, child/ancestor counts, exclusions, policy suppression, and compile-time rejection.

mod audit_comments;

use super::super::errors::CompareCompileError;
use super::super::factory as compare_factory;
use super::super::interface::CompareServicePort as _;
use super::super::schema::CompareCell;
use super::{AllowAllPolicy, MiniProvider, sample_vocab, text};
use crate::direct_match::concepts::evaluator::interface::EvaluatorSessionServicePort as _;
use crate::direct_match::concepts::{
    evaluator, flow_reachability, matcher, screener, token_roots, trie_dispatch,
};
use crate::direct_match::interface::DirectMatchServicePort as _;
use crate::direct_match::schema::internal::{AncKindsRef, DirectBoundNode};
use crate::direct_match::schema::{
    BoundSlot, ClauseId, FileContext, NodeIdentity, SourceBytes, StructuralHit,
};
use crate::factory as direct_factory;
use crate::walk_runner;
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::policy::interface::PolicyServicePort;
use ryo_language::walk::concepts::syntax_stream::schema::{
    Disposition, ScopedAnnotation, SuppressionRequest,
};
use ryo_language::walk::concepts::syntax_tree::schema::{NodeFacts, OperatorTag};
use ryo_language::{ByteSpan, Count, FieldCode, KindBits, Offset};
use ryo_plan::compare_plan::factory as plan_factory;
use ryo_plan::compare_plan::interface::ComparePlanServicePort as _;
use ryo_plan::compare_plan::types::{
    CompareCellType, ExtractClause, ExtractColumnPlan, ExtractExpr, ExtractPlan, ParameterBindings,
    RelationColumnSchema, RelationSchema,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, MatchClause, MatchElement, MatchExtent, MatchProperty, MatchValue,
    StructuralMatch,
};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;

/// Policy double that suppresses any finding whose span starts at `suppress_start`.
struct SuppressSpanPolicy {
    suppress_start: Offset,
}

impl PolicyServicePort for SuppressSpanPolicy {
    type Facts = ();
    fn prepare(&self, _: ByteSlice<'_>, _: &[ScopedAnnotation], (): &mut Self::Facts) {}
    fn decide(&self, (): &Self::Facts, request: SuppressionRequest<'_>) -> Disposition {
        if request.span.start == self.suppress_start {
            Disposition::Suppress
        } else {
            Disposition::Publish
        }
    }
}

/// Build a 3-function synthetic tree: `fn dup() {}`, `fn dup() {}`, `fn solo() {}`.
fn multi_fn_provider() -> (MiniProvider, &'static str) {
    let src = "fn dup() {}\nfn dup() {}\nfn solo() {}";
    let end = u32::try_from(src.len()).unwrap_or(0_u32);
    let make_fn = |start: u32, f_end: u32, n_s: u32, n_e: u32, b_s: u32, b_e: u32| {
        [
            NodeFacts {
                kind: KindBits(1_u16),
                field: FieldCode(0_u16),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(start),
                    end: Offset(f_end),
                },
            },
            NodeFacts {
                kind: KindBits(2_u16),
                field: FieldCode(1_u16),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(n_s),
                    end: Offset(n_e),
                },
            },
            NodeFacts {
                kind: KindBits(3_u16),
                field: FieldCode(2_u16),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(b_s),
                    end: Offset(b_e),
                },
            },
        ]
    };
    let f1 = make_fn(0, 11, 3, 6, 9, 11);
    let f2 = make_fn(12, 23, 15, 18, 21, 23);
    let f3 = make_fn(24, 36, 27, 31, 34, 36);
    let provider = MiniProvider {
        nodes: vec![
            (
                NodeFacts {
                    kind: KindBits(0_u16),
                    field: FieldCode(0_u16),
                    tag: OperatorTag::Absent,
                    span: ByteSpan {
                        start: Offset(0),
                        end: Offset(end),
                    },
                },
                vec![1, 4, 7],
            ),
            (f1[0], vec![2, 3]),
            (f1[1], vec![]),
            (f1[2], vec![]),
            (f2[0], vec![5, 6]),
            (f2[1], vec![]),
            (f2[2], vec![]),
            (f3[0], vec![8, 9]),
            (f3[1], vec![]),
            (f3[2], vec![]),
        ],
    };
    (provider, src)
}

/// Compile an extract query string into an `ExtractProgram` over `sample_vocab()`.
fn compile_sample_extract(query: &str) -> super::super::schema::ExtractProgram {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let planner = plan_factory::new(parser, Off);
    let vocab = sample_vocab();
    let qplan = planner
        .plan_query_with_capabilities(
            query.into(),
            &vocab,
            Count(4_usize),
            &[],
            &ParameterBindings::empty(),
            super::test_caps(),
        )
        .expect("plan extract query");
    compare_factory::new(Off)
        .compile_extract_with_capabilities(&[], super::test_caps(), &qplan.extract_plan)
        .expect("compile extract query")
}

/// Run `extract_rows` against `(provider, src)` with `policy`.
fn run_extract_with_policy<Pol>(
    program: &super::super::schema::ExtractProgram,
    provider: &MiniProvider,
    src: &str,
    policy: &Pol,
) -> Vec<super::super::schema::ExtractedRow>
where
    Pol: PolicyServicePort,
{
    let sc_eval = evaluator::factory::new(policy, flow_reachability::factory::new(Off), Off);
    let eval = evaluator::factory::new(policy, flow_reachability::factory::new(Off), Off);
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
    let mut dm = direct_factory::new(provider, runner, Off);
    let mut rows = Vec::new();
    dm.extract_rows(
        program,
        FileContext::from("src/m.rs"),
        ByteSlice::from(src.as_bytes()),
        &mut rows,
    )
    .expect("extract rows");
    rows
}

/// R2-P0-14: extraction honors `count_in_file(...)` windows, `child_count`, and `ancestor_count`.
#[test]
fn extraction_honors_file_stream_windows_and_child_ancestor_counts() {
    let query = "
        match f: fn_def { name: nm: ident }
        where count_in_file(nm.text) > 1;
        extract dups (
            name = nm.text,
            id_kids = child_count(f, ident),
            fn_anc = ancestor_count(nm, fn_def)
        );
    ";
    let extract_prog = compile_sample_extract(query);
    let (provider, src) = multi_fn_provider();
    let extracted = run_extract_with_policy(&extract_prog, &provider, src, &AllowAllPolicy);

    assert_eq!(
        extracted.len(),
        2_usize,
        "count_in_file(nm.text) > 1 keeps only the two `dup` functions and rejects `solo`"
    );
    for item in &extracted {
        assert_eq!(
            item.row.cells.as_ref(),
            &[
                text("dup"),
                CompareCell::Number(1_i64),
                CompareCell::Number(1_i64)
            ],
            "child_count and ancestor_count populated accurately in extract columns"
        );
    }
}

/// R2-P0-14: host suppression policy omits suppressed spans during extraction identically to match.
#[test]
fn extraction_honors_policy_suppression() {
    let query = r#"
        match f: fn_def { name: nm: ident };
        extract kept (name = nm.text) suppress attributes("unused");
    "#;
    let extract_sup = compile_sample_extract(query);
    let (provider, src) = multi_fn_provider();
    let sup_policy = SuppressSpanPolicy {
        suppress_start: Offset(0_u32),
    };
    let kept_rows = run_extract_with_policy(&extract_sup, &provider, src, &sup_policy);
    assert_eq!(
        kept_rows.len(),
        2_usize,
        "first function suppressed by PolicyServicePort; remaining two extracted"
    );
}

/// Build a 2-slot `StructuralHit` for `(fn_node, name_node)` in `multi_fn_provider()`.
fn make_fn_hit(
    clause: ClauseId,
    fn_node: usize,
    fn_span: (u32, u32),
    name_node: usize,
    name_span: (u32, u32),
) -> StructuralHit<usize> {
    StructuralHit {
        clause,
        bindings: vec![
            BoundSlot {
                slot: Count(0_usize),
                id: NodeIdentity {
                    start: Offset(fn_span.0),
                    end: Offset(fn_span.1),
                    kind: KindBits(1_u16),
                },
                start: Offset(fn_span.0),
                end: Offset(fn_span.1),
                field_index: Count(0_usize),
                node: DirectBoundNode::Node(fn_node),
                anc_ref: AncKindsRef::None,
            },
            BoundSlot {
                slot: Count(1_usize),
                id: NodeIdentity {
                    start: Offset(name_span.0),
                    end: Offset(name_span.1),
                    kind: KindBits(2_u16),
                },
                start: Offset(name_span.0),
                end: Offset(name_span.1),
                field_index: Count(0_usize),
                node: DirectBoundNode::Node(name_node),
                anc_ref: AncKindsRef::None,
            },
        ],
        anc_counts: Vec::new(),
    }
}

/// R2-P0-14: exclusion clauses omit excluded spans during extraction identically to ordinary matching.
#[test]
fn extraction_honors_exclusion_clauses() {
    let query = "
        match f: fn_def { name: nm: ident };
        extract kept (name = nm.text);
    ";
    let mut excl_prog = compile_sample_extract(query);
    let mut excl_clause = excl_prog.direct.body.clauses[0].clone();
    excl_clause.extent = MatchExtent::Exclude(Count(0_usize));
    let excl_cid = ClauseId(excl_prog.direct.body.clauses.len());
    let mut clauses_vec = excl_prog.direct.body.clauses.to_vec();
    clauses_vec.push(excl_clause);
    excl_prog.direct.body.clauses = clauses_vec.into_boxed_slice();

    let (provider, src) = multi_fn_provider();
    let policy = AllowAllPolicy;
    let eval_unit = evaluator::factory::new(&policy, flow_reachability::factory::new(Off), Off);
    let tree = super::MiniTree(&provider);
    let session = make_eval_session(&eval_unit, &tree);

    let hit0 = make_fn_hit(
        ClauseId(0_usize),
        1_usize,
        (0_u32, 11_u32),
        2_usize,
        (3_u32, 6_u32),
    );
    let hit1 = make_fn_hit(
        ClauseId(0_usize),
        7_usize,
        (24_u32, 36_u32),
        8_usize,
        (27_u32, 31_u32),
    );
    let excl_hit = StructuralHit {
        clause: excl_cid,
        bindings: hit0.bindings.clone(),
        anc_counts: Vec::new(),
    };
    let mut excl_rows = Vec::new();
    session
        .extract(
            &excl_prog.direct,
            &excl_prog.specs,
            FileContext::from("src/m.rs"),
            SourceBytes::from(src.as_bytes()),
            vec![hit0, hit1, excl_hit],
            &mut excl_rows,
        )
        .expect("extract with exclusion");
    assert_eq!(
        excl_rows.len(),
        1_usize,
        "excluded span omitted from extracted rows identically to ordinary matching"
    );
    assert_eq!(
        excl_rows[0].row.cells.as_ref(),
        &[text("solo")],
        "only non-excluded function survives extraction"
    );
}

/// Construct an evaluator session via the public `EvaluatorServicePort` trait.
fn make_eval_session<'a, E, T>(eval: &'a E, tree: &'a T) -> E::Session<'a, T>
where
    E: evaluator::interface::EvaluatorServicePort + 'a,
    T: ryo_language::walk::concepts::syntax_tree::interface::SyntaxTreeServicePort + 'a,
{
    E::Session::from((eval, tree))
}

/// R2-P0-09 & R2-P0-14 defense-in-depth: `compile_extract` rejects compound-node regex and window columns.
#[test]
fn compile_extract_rejects_compound_node_regex_and_window_projection() {
    let svc = compare_factory::new(Off);
    let node_matcher = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits(1_u16)],
            tests: Vec::new(),
            line_spatial: ryo_plan::pattern_plan::types::LineSpatialFilter::Any,
            capture: CaptureMode::Project,
            edges: Vec::new(),
        },
        extent: MatchExtent::Single,
        conditions: Vec::new(),
        or_groups: Vec::new(),
        suppression: EmissionPolicy::Unconditional,
    };
    let schema = RelationSchema {
        name: WordText::from("r"),
        columns: vec![RelationColumnSchema {
            name: WordText::from("n"),
            cell_type: CompareCellType::Number,
        }],
    };

    // Compound AST node `.text` inside `CountMatches` -> InvalidRegex!
    let bad_regex = ExtractPlan {
        clauses: vec![ExtractClause {
            matcher: node_matcher.clone(),
            relation: WordText::from("r"),
            columns: vec![ExtractColumnPlan {
                name: WordText::from("n"),
                cell_type: CompareCellType::Number,
                expr: ExtractExpr::Scalar(MatchValue::CountMatches(
                    Box::new(MatchValue::Read(Count(0_usize), MatchProperty::Text)),
                    WordText::from("x"),
                )),
            }],
        }],
        schemas: vec![schema.clone()],
    };
    assert_eq!(
        svc.compile_extract_with_capabilities(&[], super::test_caps(), &bad_regex)
            .unwrap_err(),
        CompareCompileError::InvalidRegex,
        "compile_extract rejects regex on compound AST node text"
    );

    // Window expression inside projection column -> UnsupportedExtractExpr!
    let bad_window = ExtractPlan {
        clauses: vec![ExtractClause {
            matcher: node_matcher,
            relation: WordText::from("r"),
            columns: vec![ExtractColumnPlan {
                name: WordText::from("n"),
                cell_type: CompareCellType::Number,
                expr: ExtractExpr::Scalar(MatchValue::CountInFile(Box::new(MatchValue::Read(
                    Count(0_usize),
                    MatchProperty::Text,
                )))),
            }],
        }],
        schemas: vec![schema],
    };
    assert_eq!(
        svc.compile_extract_with_capabilities(&[], super::test_caps(), &bad_window)
            .unwrap_err(),
        CompareCompileError::UnsupportedExtractExpr,
        "compile_extract rejects unsupported window projection expression"
    );
}
