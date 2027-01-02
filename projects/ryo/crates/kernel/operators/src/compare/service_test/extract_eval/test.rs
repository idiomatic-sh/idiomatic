//! Canonical Stage-1 extraction evaluation tests (R2-P0-09 & R2-P0-14):
//! windows, child/ancestor counts, exclusions, policy suppression, and compile-time rejection.

use super::super as support;
use super::super::super::errors::PlanCompileError;
use super::super::super::interface::CompareServicePort as _;
use super::super::super::schema::{EvalCell, ExtractProgram, ExtractedRow, ExtractedRowList};
use super::super::{MiniNodeId, MiniProvider, MiniTree};
use crate::direct_match::concepts::matched_hits::schema::{
    HitHeader, MatchedHits, SlabLen, SlabStart,
};
use crate::direct_match::concepts::program_ir::schema::{AncKindsRef, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::concepts::{
    decision_dag, evaluator, flow_reachability, matcher, screener, token_roots,
};
use crate::direct_match::interface::DirectMatchServicePort as _;
use crate::direct_match::schema::{BoundSlot, FileContext, NodeIdentity};
use crate::factory as direct_factory;
use crate::walk_runner;
use instrumentation::Off;
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{
    DirectiveEffect, DirectiveTarget, NodeFacts, OperatorTag, ScopedDirective,
};
use ryo_language::{ByteSpan, Count, FieldCode, KindBits, Offset};
use ryo_plan::compare_plan::types::{
    CompareCellType, ExtractClause, ExtractColumnPlan, ExtractExpr, ExtractPlan,
    RelationColumnSchema, RelationSchema,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    MatchProperty, MatchValue, StructuralMatch,
};
use ryo_plan::query_builder::schema::{
    AutoAnchor, CaptureBinding, ContextEdge, EmitExtent, MatchQueryStage, MultiQuerySpec,
    QueryClause,
};
use ryo_plan::query_builder::schema::{ExtractClauseSpec, ExtractColumnSpec};
use ryo_plan::query_builder::types::{ContextAxis, FactCondition, FactExpr};
use ryo_plan::query_builder::types::{SuppressionPolicy, SuppressionScope};
use ryo_relations::description::types::WordText;
use std::sync::Arc;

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
        directives: Vec::new(),
    };
    (provider, src)
}

fn fn_name_clause() -> QueryClause {
    let mut nm = AutoAnchor::kind("ident");
    nm.auto_bind = CaptureBinding::Named("nm".into());
    let mut fn_node = AutoAnchor::kind("fn_def");
    fn_node.auto_bind = CaptureBinding::Named("f".into());
    fn_node
        .auto_edges
        .push(ContextEdge::direct(ContextAxis::Field("name".into()), nm));
    QueryClause::matching(fn_node)
}

/// Compile one Stage-1 `ExtractClauseSpec` into an `ExtractProgram` over `support::sample_vocab()`.
fn compile_sample_extract(extract: ExtractClauseSpec) -> ExtractProgram {
    let qplan = support::plan_query(
        &MultiQuerySpec {
            match_query: MatchQueryStage::Absent,
            extracts: vec![extract],
            compares: Vec::new(),
        },
        &[],
    );
    support::make_compare_service()
        .compile_extract_with_capabilities(&[], support::test_caps(), &qplan.extract_plan)
        .expect("compile extract query")
}

/// Run `extract_rows` against `(provider, src)`.
fn run_extract(program: &ExtractProgram, provider: &MiniProvider, src: &str) -> Vec<ExtractedRow> {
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
        crate::lexical_scope::factory::new(Off),

        crate::flat_tree_validator::factory::new(Off),
        Off,);
    let mut dm = direct_factory::new(provider, runner, Off);
    let mut rows = ExtractedRowList(Vec::new());
    dm.extract_rows(
        program,
        FileContext::from("src/m"),
        ByteSlice::from(src.as_bytes()),
        &mut rows,
    )
    .expect("extract rows");
    rows.0
}

/// R2-P0-14: extraction honors `count_in_file(...)` windows, `child_count`, and `ancestor_count`.
#[test]
fn extraction_honors_file_stream_windows_and_child_ancestor_counts() {
    let mut clause = fn_name_clause();
    clause.conditions.push(FactCondition::gt(
        FactExpr::CountInFile(Box::new(FactExpr::text_of("nm"))),
        FactExpr::int(1_i64),
    ));
    let extract_prog = compile_sample_extract(ExtractClauseSpec {
        clause,
        primary: CaptureBinding::Anonymous,
        extent: EmitExtent::Primary,
        relation: "dups".into(),
        columns: vec![
            ExtractColumnSpec::scalar("name", FactExpr::text_of("nm")),
            ExtractColumnSpec::scalar(
                "id_kids",
                FactExpr::ChildCount("f".into(), vec!["ident".into()]),
            ),
            ExtractColumnSpec::scalar(
                "fn_anc",
                FactExpr::AncestorCount("nm".into(), vec!["fn_def".into()]),
            ),
        ],
        suppression: SuppressionPolicy::None,
    });
    let (provider, src) = multi_fn_provider();
    let extracted = run_extract(&extract_prog, &provider, src);

    assert_eq!(
        extracted.len(),
        2_usize,
        "count_in_file(nm.text) > 1 keeps only the two `dup` functions and rejects `solo`"
    );
    for item in &extracted {
        assert_eq!(
            item.row.cells.as_ref(),
            &[
                support::text("dup"),
                EvalCell::Number(1_i64),
                EvalCell::Number(1_i64)
            ],
            "child_count and ancestor_count populated accurately in extract columns"
        );
    }
}

/// R2-P0-14: scoped attribute suppression omits suppressed spans during extraction identically to match.
#[test]
fn extraction_honors_policy_suppression() {
    let extract_sup = compile_sample_extract(ExtractClauseSpec {
        clause: fn_name_clause(),
        primary: CaptureBinding::Anonymous,
        extent: EmitExtent::Primary,
        relation: "kept".into(),
        columns: vec![ExtractColumnSpec::scalar("name", FactExpr::text_of("nm"))],
        suppression: SuppressionPolicy::scoped("unused", SuppressionScope::Finding),
    });
    let (mut provider, src) = multi_fn_provider();
    provider.directives.push(ScopedDirective {
        scope: ByteSpan {
            start: Offset(0_u32),
            end: Offset(11_u32),
        },
        effect: DirectiveEffect::Suppress,
        target: DirectiveTarget::Named(String::from("unused")),
    });
    let kept_rows = run_extract(&extract_sup, &provider, src);
    assert_eq!(
        kept_rows.len(),
        2_usize,
        "first function suppressed by scoped attribute directive; remaining two extracted"
    );
}

/// Append a 2-slot structural hit for `(fn_node, name_node)` in `multi_fn_provider()`.
fn push_fn_hit(
    slab: &mut MatchedHits<MiniNodeId>,
    clause: ClauseId,
    fn_node: MiniNodeId,
    fn_span: (u32, u32),
    name_node: MiniNodeId,
    name_span: (u32, u32),
) {
    let bindings = [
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
    ];
    let bindings_start = u32::try_from(slab.bindings.len()).expect("bindings_start fits");
    let bindings_len = u16::try_from(bindings.len()).expect("bindings_len fits");
    let anc_start = u32::try_from(slab.anc_counts.len()).expect("anc_start fits");
    slab.bindings.extend_from_slice(&bindings);
    slab.headers.push(HitHeader {
        clause,
        bindings_start: SlabStart(bindings_start),
        bindings_len: SlabLen(bindings_len),
        anc_start: SlabStart(anc_start),
        anc_len: SlabLen(0_u16),
    });
}

/// R2-P0-14: exclusion clauses omit excluded spans during extraction identically to ordinary matching.
#[test]
fn extraction_honors_exclusion_clauses() {
    let mut excl_prog = compile_sample_extract(ExtractClauseSpec {
        clause: fn_name_clause(),
        primary: CaptureBinding::Anonymous,
        extent: EmitExtent::Primary,
        relation: "kept".into(),
        columns: vec![ExtractColumnSpec::scalar("name", FactExpr::text_of("nm"))],
        suppression: SuppressionPolicy::None,
    });
    let mut excl_clause = excl_prog.direct.body.clauses[0].clone();
    excl_clause.extent = MatchExtent::Exclude(Count(0_usize));
    let excl_cid = ClauseId(excl_prog.direct.body.clauses.len());
    let mut clauses_vec = excl_prog.direct.body.clauses.to_vec();
    clauses_vec.push(excl_clause);
    Arc::make_mut(&mut excl_prog.direct.body).clauses = clauses_vec.into_boxed_slice();

    let (provider, src) = multi_fn_provider();
    let eval_unit = evaluator::factory::new(flow_reachability::factory::new(Off), Off);
    let tree = MiniTree(&provider);

    let mut hits = MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    };
    push_fn_hit(
        &mut hits,
        ClauseId(0_usize),
        MiniNodeId(1_usize),
        (0_u32, 11_u32),
        MiniNodeId(2_usize),
        (3_u32, 6_u32),
    );
    push_fn_hit(
        &mut hits,
        ClauseId(0_usize),
        MiniNodeId(7_usize),
        (24_u32, 36_u32),
        MiniNodeId(8_usize),
        (27_u32, 31_u32),
    );
    push_fn_hit(
        &mut hits,
        excl_cid,
        MiniNodeId(1_usize),
        (0_u32, 11_u32),
        MiniNodeId(2_usize),
        (3_u32, 6_u32),
    );
    let excl_rows = support::extract_direct_rows(
        &eval_unit,
        &tree,
        &excl_prog.direct,
        &excl_prog.specs,
        FileContext::from("src/m"),
        SourceBytes::from(src.as_bytes()),
        &mut hits,
    )
    .expect("extract with exclusion");
    assert_eq!(
        excl_rows.len(),
        1_usize,
        "excluded span omitted from extracted rows identically to ordinary matching"
    );
    assert_eq!(
        excl_rows[0].row.cells.as_ref(),
        &[support::text("solo")],
        "only non-excluded function survives extraction"
    );
}

/// R2-P0-09 & R2-P0-14 defense-in-depth: `compile_extract` rejects compound-node regex and window columns.
#[test]
fn compile_extract_rejects_compound_node_regex_and_window_projection() {
    let svc = support::make_compare_service();
    let node_matcher = MatchClause {
        root: StructuralMatch {
            element: MatchElement::Node,
            kinds: vec![KindBits(1_u16)],
            tests: Vec::new(),
            line_spatial: LineSpatialFilter::Any,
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
        svc.compile_extract_with_capabilities(&[], support::test_caps(), &bad_regex)
            .unwrap_err(),
        PlanCompileError::InvalidRegex,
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
        svc.compile_extract_with_capabilities(&[], support::test_caps(), &bad_window)
            .unwrap_err(),
        PlanCompileError::UnsupportedExtractExpr,
        "compile_extract rejects unsupported window projection expression"
    );
}
