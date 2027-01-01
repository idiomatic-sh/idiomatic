//! Extraction parity tests for `AuditComments` directive auditing (R2-P0-14).

use super::super::super as support;
use super::super::super::super::interface::CompareServicePort as _;
use super::super::super::super::schema::{EvalCell, ExtractProgram};
use super::super::super::{MiniNodeId, MiniProvider, MiniTree, MiniWalk};
use crate::direct_match::concepts::matched_hits::schema::{
    HitHeader, MatchedHits, SlabLen, SlabStart,
};
use crate::direct_match::concepts::program_ir::schema::{AncKindsRef, DirectBoundNode};
use crate::direct_match::concepts::vm_ir::schema::{ClauseId, SourceBytes};
use crate::direct_match::concepts::{evaluator, flow_reachability};
use crate::direct_match::schema::{BoundSlot, FileContext, NodeIdentity};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::walk::concepts::syntax_stream::schema::{FlowRegion, RawComment, SyntaxValue};
use ryo_language::walk::concepts::syntax_tree::interface::{
    PreorderVisitorServicePort, PreorderWalkServicePort, SyntaxTreeServicePort,
};
use ryo_language::walk::concepts::syntax_tree::schema::{
    AbsentNodeMask, BindingNodeFilter, DiagnosticSpanList, FieldChild, FileSemanticSummary,
    NodeFacts, NodeList, NodeLookup, NodeOperator, OperatorTag, ScopedDirectiveList, SemanticEdge,
    SiblingEdges, SyntaxFactBytes, SyntaxToken, SyntaxTokenList, TokenKindMasks, TokenSelection,
};
use ryo_language::{ByteSpan, Count, FieldCode, Flag, KindBits, Offset, SyntaxProperty};
use ryo_plan::compare_plan::types::{
    CompareCellType, ExtractClause, ExtractColumnPlan, ExtractExpr, ExtractPlan,
    RelationColumnSchema, RelationSchema,
};
use ryo_plan::pattern_plan::types::{
    CaptureMode, EmissionPolicy, LineSpatialFilter, MatchClause, MatchElement, MatchExtent,
    MatchProperty, MatchValue, StructuralMatch,
};
use ryo_relations::description::types::WordText;

/// Tree adapter delegating to `MiniTree` while exposing custom `RawComment`s for directive tests.
struct CommentedTree<'a> {
    inner: MiniTree<'a>,
    comments: &'a [RawComment],
}

impl SyntaxTreeServicePort for CommentedTree<'_> {
    type Node = MiniNodeId;
    type Preorder<'a, V: PreorderVisitorServicePort<Self::Node> + 'a>
        = MiniWalk<'a, Self, V>
    where
        Self: 'a;

    fn root(&self) -> Self::Node {
        self.inner.root()
    }
    fn node(&self, node: Self::Node) -> NodeFacts {
        self.inner.node(node)
    }
    fn is_leaf(&self, node: Self::Node) -> Flag {
        self.inner.is_leaf(node)
    }
    fn sibling_edges(&self, node: Self::Node) -> SiblingEdges {
        self.inner.sibling_edges(node)
    }
    fn operator(&self, node: Self::Node) -> NodeOperator {
        self.inner.operator(node)
    }
    fn children(&self, node: Self::Node, out: &mut NodeList<Self::Node>) {
        self.inner.children(node, out);
    }
    fn field_children(&self, node: Self::Node, field: FieldCode, out: &mut NodeList<Self::Node>) {
        self.inner.field_children(node, field, out);
    }
    fn field_child(&self, node: Self::Node, field: FieldCode) -> FieldChild<Self::Node> {
        self.inner.field_child(node, field)
    }
    fn tokens(&self, node: Self::Node, selection: TokenSelection, out: &mut SyntaxTokenList) {
        self.inner.tokens(node, selection, out);
    }
    fn fact(&self, node: Self::Node, property: SyntaxProperty) -> Result<SyntaxValue, WalkError> {
        self.inner.fact(node, property)
    }
    fn fact_bytes(
        &self,
        node: Self::Node,
        property: SyntaxProperty,
    ) -> Result<SyntaxFactBytes<'_>, WalkError> {
        self.inner.fact_bytes(node, property)
    }
    fn token_fact(
        &self,
        owner: Self::Node,
        token: SyntaxToken,
        property: SyntaxProperty,
    ) -> Result<SyntaxValue, WalkError> {
        self.inner.token_fact(owner, token, property)
    }
    fn semantic_diagnostics(&self, out: &mut DiagnosticSpanList) {
        self.inner.semantic_diagnostics(out);
    }
    fn has_token_kind(&self, kind: KindBits) -> Flag {
        self.inner.has_token_kind(kind)
    }
    fn comments(&self) -> &[RawComment] {
        self.comments
    }
    fn logical_line_end(&self, offset: Offset) -> Offset {
        self.inner.logical_line_end(offset)
    }
    fn scoped_directives(&self, out: &mut ScopedDirectiveList) {
        self.inner.scoped_directives(out);
    }
    fn semantic_summary(&self) -> FileSemanticSummary {
        self.inner.semantic_summary()
    }
    fn binding_nodes(&self, filter: BindingNodeFilter, out: &mut NodeList<Self::Node>) {
        self.inner.binding_nodes(filter, out);
    }
    fn flow_region(&self, entry: Self::Node) -> Result<FlowRegion, WalkError> {
        self.inner.flow_region(entry)
    }
    fn node_kind(&self, node: Self::Node) -> KindBits {
        self.inner.node_kind(node)
    }
    fn span_tokens(
        &self,
        node: Self::Node,
        span: ByteSpan,
        selection: TokenSelection,
        out: &mut SyntaxTokenList,
    ) {
        self.inner.span_tokens(node, span, selection, out);
    }
    fn file_tokens(&self, selection: TokenSelection, out: &mut SyntaxTokenList) {
        self.inner.file_tokens(selection, out);
    }
    fn absent_node_mask(&self) -> AbsentNodeMask {
        self.inner.absent_node_mask()
    }
    fn token_kind_masks(&self) -> TokenKindMasks {
        self.inner.token_kind_masks()
    }
    fn semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> NodeLookup<Self::Node> {
        self.inner.semantic_edge(node, edge)
    }
    fn semantic_edge_with_ancestors(
        &self,
        node: Self::Node,
        edge: SemanticEdge,
        ancestors: &mut NodeList<Self::Node>,
    ) -> NodeLookup<Self::Node> {
        self.inner
            .semantic_edge_with_ancestors(node, edge, ancestors)
    }
    fn has_semantic_edge(&self, node: Self::Node, edge: SemanticEdge) -> Flag {
        self.inner.has_semantic_edge(node, edge)
    }
}

impl<V: PreorderVisitorServicePort<MiniNodeId>> PreorderWalkServicePort
    for MiniWalk<'_, CommentedTree<'_>, V>
{
    fn run(self) -> Result<(), WalkError> {
        MiniWalk::from((&self.0.inner, self.1)).run()
    }
}

/// Build a 2-clause `ExtractPlan` pairing `Comments` suppression with `AuditComments` auditing.
fn build_audit_comments_extract_plan() -> ExtractPlan {
    let directive = WordText::from(
        r"(?s)^\s*(?:(?P<same>disable-line)|(?P<next>disable-next-line))(?:\s+(?P<list>.*?))?$",
    );
    let entry = WordText::from(r"(?:^|,)\s*(?P<name>[^,\s]+)\s*");
    let make_cols = || {
        vec![
            ExtractColumnPlan {
                name: WordText::from("loc"),
                cell_type: CompareCellType::Span,
                expr: ExtractExpr::SlotSpan(Count(0_usize)),
            },
            ExtractColumnPlan {
                name: WordText::from("text"),
                cell_type: CompareCellType::Text,
                expr: ExtractExpr::Scalar(MatchValue::Read(Count(0_usize), MatchProperty::Text)),
            },
        ]
    };
    let make_schema = |name: &str| RelationSchema {
        name: WordText::from(name),
        columns: vec![
            RelationColumnSchema {
                name: WordText::from("loc"),
                cell_type: CompareCellType::Span,
            },
            RelationColumnSchema {
                name: WordText::from("text"),
                cell_type: CompareCellType::Text,
            },
        ],
    };
    ExtractPlan {
        clauses: vec![
            ExtractClause {
                matcher: MatchClause {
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
                    suppression: EmissionPolicy::Comments {
                        rules: Box::new([WordText::from("r1")]),
                        directive: directive.clone(),
                        entry: entry.clone(),
                    },
                },
                relation: WordText::from("findings"),
                columns: make_cols(),
            },
            ExtractClause {
                matcher: MatchClause {
                    root: StructuralMatch {
                        element: MatchElement::Node,
                        kinds: vec![KindBits(0_u16)],
                        tests: Vec::new(),
                        line_spatial: LineSpatialFilter::Any,
                        capture: CaptureMode::Project,
                        edges: Vec::new(),
                    },
                    extent: MatchExtent::Single,
                    conditions: Vec::new(),
                    or_groups: Vec::new(),
                    suppression: EmissionPolicy::AuditComments {
                        rules: Box::new([WordText::from("unused-dir")]),
                        directive,
                        entry,
                    },
                },
                relation: WordText::from("audits"),
                columns: make_cols(),
            },
        ],
        schemas: vec![make_schema("findings"), make_schema("audits")],
    }
}

/// Build source, comments, provider, and structural hits for the `AuditComments` parity test.
fn build_audit_comments_fixture(
    prog: &ExtractProgram,
) -> (
    &'static str,
    [RawComment; 4],
    MiniProvider,
    MatchedHits<MiniNodeId>,
) {
    // 4 comments:
    // L0: used directive suppressing fn1 on L1
    // L2: unused directive (next line has no fn hit) -> MUST be audited!
    // L3: blank
    // L4: duplicate-code directive suppressing fn2 on L5 -> MUST be audited for duplicate!
    // L6: self-suppressed directive -> MUST NOT be audited!
    // L7: unsuppressed fn3 -> MUST survive!
    let src = concat!(
        "// disable-next-line r1\n",
        "fn a() {}\n",
        "// disable-next-line r1\n",
        "\n",
        "// disable-next-line r1, r1\n",
        "fn b() {}\n",
        "// disable-next-line unused-dir\n",
        "fn c() {}\n",
    );
    let span_of = |needle: &str, from: usize| -> (u32, u32) {
        let rel = src
            .get(from..)
            .and_then(|tail| tail.find(needle))
            .expect("needle present");
        let start = rel + from;
        let end = start + needle.len();
        (u32::try_from(start).unwrap(), u32::try_from(end).unwrap())
    };
    let c0 = span_of("// disable-next-line r1", 0);
    let fn_a = span_of("fn a() {}", 0);
    let c1 = span_of("// disable-next-line r1", usize::try_from(fn_a.1).unwrap());
    let c2 = span_of("// disable-next-line r1, r1", 0);
    let fn_b = span_of("fn b() {}", 0);
    let c3 = span_of("// disable-next-line unused-dir", 0);
    let fn_c = span_of("fn c() {}", 0);
    let make_comment = |(start, end): (u32, u32)| RawComment {
        span: ByteSpan {
            start: Offset(start),
            end: Offset(end),
        },
        body: ByteSpan {
            start: Offset(start + 2_u32),
            end: Offset(end),
        },
    };
    let comments = [
        make_comment(c0),
        make_comment(c1),
        make_comment(c2),
        make_comment(c3),
    ];
    let src_len = u32::try_from(src.len()).unwrap();
    let provider = MiniProvider {
        nodes: vec![(
            NodeFacts {
                kind: KindBits(0_u16),
                field: FieldCode(0_u16),
                tag: OperatorTag::Absent,
                span: ByteSpan {
                    start: Offset(0_u32),
                    end: Offset(src_len),
                },
            },
            Vec::new(),
        )],
        directives: Vec::new(),
    };
    let comment_cid = ClauseId(
        prog.direct
            .body
            .clauses
            .iter()
            .position(|clause| clause.rule.0 == 0_usize)
            .expect("comment clause"),
    );
    let audit_cid = ClauseId(
        prog.direct
            .body
            .clauses
            .iter()
            .position(|clause| clause.rule.0 == 1_usize)
            .expect("audit clause"),
    );
    let mut hits = MatchedHits {
        headers: Vec::new(),
        bindings: Vec::new(),
        anc_counts: Vec::new(),
    };
    let mut push_hit = |clause: ClauseId, kind: u16, span: (u32, u32)| {
        let bindings = [BoundSlot {
            slot: Count(0_usize),
            id: NodeIdentity {
                start: Offset(span.0),
                end: Offset(span.1),
                kind: KindBits(kind),
            },
            start: Offset(span.0),
            end: Offset(span.1),
            field_index: Count(0_usize),
            node: DirectBoundNode::Leaf,
            anc_ref: AncKindsRef::None,
        }];
        let bindings_start = u32::try_from(hits.bindings.len()).expect("bindings_start fits");
        let bindings_len = u16::try_from(bindings.len()).expect("bindings_len fits");
        let anc_start = u32::try_from(hits.anc_counts.len()).expect("anc_start fits");
        hits.bindings.extend_from_slice(&bindings);
        hits.headers.push(HitHeader {
            clause,
            bindings_start: SlabStart(bindings_start),
            bindings_len: SlabLen(bindings_len),
            anc_start: SlabStart(anc_start),
            anc_len: SlabLen(0_u16),
        });
    };
    push_hit(comment_cid, 1_u16, fn_a);
    push_hit(comment_cid, 1_u16, fn_b);
    push_hit(comment_cid, 1_u16, fn_c);
    push_hit(audit_cid, 0_u16, (0_u32, src_len));
    (src, comments, provider, hits)
}

/// R2-P0-14: `AuditComments` directive auditing produces identical findings in extraction and ordinary modes.
#[test]
fn extraction_audit_comments_matches_ordinary_evaluation_exactly() {
    let svc = support::make_compare_service();
    let prog = svc
        .compile_extract_with_capabilities(
            &[],
            support::test_caps(),
            &build_audit_comments_extract_plan(),
        )
        .expect("compile audit comments extract program");
    let (src, comments, provider, mut hits) = build_audit_comments_fixture(&prog);
    let tree = CommentedTree {
        inner: MiniTree(&provider),
        comments: &comments,
    };

    let eval_unit = evaluator::factory::new(flow_reachability::factory::new(Off), Off);

    let mut ordinary_slab = hits.clone();
    let ordinary_hits = support::eval_direct_hits(
        &eval_unit,
        &tree,
        &prog.direct,
        FileContext::from("src/audit"),
        SourceBytes::from(src.as_bytes()),
        &mut ordinary_slab,
    )
    .expect("ordinary evaluate");
    let extracted_rows = support::extract_direct_rows(
        &eval_unit,
        &tree,
        &prog.direct,
        &prog.specs,
        FileContext::from("src/audit"),
        SourceBytes::from(src.as_bytes()),
        &mut hits,
    )
    .expect("extract with audit comments");

    let mut ordinary_spans: Vec<(usize, u32, u32)> = ordinary_hits
        .iter()
        .map(|hit| (hit.rule.0, hit.start.0, hit.end.0))
        .collect();
    ordinary_spans.sort_unstable();

    let mut extracted_spans: Vec<(usize, u32, u32)> = extracted_rows
        .iter()
        .map(|item| {
            let EvalCell::Span { start, end, .. } = &item.row.cells[0] else {
                panic!("expected span in column 0");
            };
            (item.relation_index, start.0, end.0)
        })
        .collect();
    extracted_spans.sort_unstable();

    assert_eq!(
        extracted_spans, ordinary_spans,
        "extraction AuditComments + Comments produces identical (rule, span) results to ordinary evaluation"
    );
    assert_eq!(
        extracted_spans.len(),
        3_usize,
        "1 surviving finding (fn c) + 2 audited directives (unused c1 + duplicate c2)"
    );
    let audit_texts: Vec<&str> = extracted_rows
        .iter()
        .filter(|item| item.relation_index == 1_usize)
        .map(|item| match &item.row.cells[1] {
            EvalCell::Text(val) => val.as_ref(),
            other @ (EvalCell::Absent
            | EvalCell::Number(_)
            | EvalCell::File(_)
            | EvalCell::Span { .. }
            | EvalCell::Witness(_)) => panic!("expected text cell, got {other:?}"),
        })
        .collect();
    assert_eq!(
        audit_texts,
        vec!["// disable-next-line r1", "// disable-next-line r1, r1"],
        "audited directive text slices match unused and duplicate directives exactly"
    );
}
