//! Raw-name normalization screening and AST-owned token-root precheck dispatch tests.

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::FileContext;
use super::super::harness::{
    DirectTestError, FixtureProvider, QuietKit, RecordingPolicy, make_exec, make_leaf_node,
    make_node, span,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{
    AnnotationKind, SyntaxToken, TokenSignificance,
};
use ryo_language::{FieldCode, KindBits, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, SyntaxPropertyMask,
};
use ryo_ryoql::query_tokens::types::WordText;
use std::cell::Cell;

#[test]
fn static_name_screening_respects_raw_name_normalization_capability() -> Result<(), DirectTestError>
{
    // Codex R2-P0-05 exact counterexample: Markdown `[x](&#95;1234)` decodes `StaticName` to `_1234`,
    // even though raw bytes contain neither `_1234`, `\`, nor non-ASCII bytes.
    let rule = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::StaticName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("_1234")),
                }],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let entity_src = b"[x](&#95;1234)";
    let make_entity_provider = || FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 14, vec![1]),
            make_leaf_node(2, 0, 4, 13, "_1234"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };

    let compiler = compiler::factory::new(QuietKit);
    let policy = RecordingPolicy::default();

    // 1. Default `Normalized` capability MUST NOT assume raw bytes contain `_1234`.
    let conservative_prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::test_caps(),
        std::slice::from_ref(&rule),
    )?;
    let conservative_provider = make_entity_provider();
    let mut conservative_exec = make_exec(&conservative_provider, &policy);
    let conservative_hits = conservative_exec.execute(
        &conservative_prog,
        FileContext::from("doc.md"),
        ByteSlice::from(&entity_src[..]),
    )?;
    assert_eq!(conservative_provider.parses.get(), 1);
    assert_eq!(conservative_hits.len(), 1);
    assert_eq!(
        (conservative_hits[0].start.0, conservative_hits[0].end.0),
        (4, 13)
    );

    // 2. Explicit `VerbatimOrBackslashEscaped` capability enables raw-byte needle screening.
    let verbatim_caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    let verbatim_prog =
        compiler.compile_with_capabilities(&[], verbatim_caps, std::slice::from_ref(&rule))?;
    let skipped_provider = make_entity_provider();
    let mut skipped_exec = make_exec(&skipped_provider, &policy);
    let skipped_hits = skipped_exec.execute(
        &verbatim_prog,
        FileContext::from("code.rs"),
        ByteSlice::from(&entity_src[..]),
    )?;
    assert_eq!(skipped_provider.parses.get(), 0);
    assert_eq!(skipped_hits, Vec::new());

    let literal_src = b"_1234";
    let matched_provider = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 5, vec![1]),
            make_leaf_node(2, 0, 0, 5, "_1234"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let mut matched_exec = make_exec(&matched_provider, &policy);
    let matched_hits = matched_exec.execute(
        &verbatim_prog,
        FileContext::from("code.rs"),
        ByteSlice::from(&literal_src[..]),
    )?;
    assert_eq!(matched_provider.parses.get(), 1);
    assert_eq!(matched_hits.len(), 1);
    Ok(())
}

#[test]
fn ast_owned_token_root_precheck_dispatches_via_indexed_bucket_without_cross_product()
-> Result<(), DirectTestError> {
    // R3-P0-02: Many AST-owned token-root clauses across multiple kinds stream tokens ONCE through
    // `node_token_dispatch` instead of scanning clauses x selected tokens.
    let compiler = compiler::factory::new(QuietKit);
    let mut plans = Vec::with_capacity(16);
    for idx in 0_usize..16_usize {
        let tok_kind = KindBits(u16::try_from(10 + (idx % 4)).unwrap_or(10));
        let needle = format!("tok_{idx:02}");
        plans.push(MatchPlan {
            first: MatchClause {
                root: StructuralMatch {
                    line_spatial: LineSpatialFilter::Any,
                    element: MatchElement::Token,
                    kinds: vec![tok_kind],
                    tests: vec![StructuralTest::Matches(WordText::from(format!(
                        "^{needle}$"
                    )))],
                    edges: vec![StructuralEdge {
                        navigation: Navigation::Parent,
                        through: EdgePath::Direct,
                        seal: Seal::Exists,
                        key: EdgeKey::Unkeyed,
                        target: StructuralMatch {
                            line_spatial: LineSpatialFilter::Any,
                            element: MatchElement::Node,
                            kinds: vec![KindBits(2)],
                            tests: Vec::new(),
                            edges: Vec::new(),
                            capture: CaptureMode::Local,
                        },
                    }],
                    capture: CaptureMode::Project,
                },
                conditions: Vec::new(),
                or_groups: Vec::new(),
                extent: MatchExtent::Single,
                suppression: EmissionPolicy::Unconditional,
            },
            alternatives: Vec::new(),
        });
    }
    let prog =
        compiler.compile_with_capabilities(&[], super::super::harness::test_caps(), &plans)?;
    assert_eq!(
        prog.body.node_token_dispatch[10].exact.is_empty(),
        ryo_language::Flag::Lowered,
        "AST-owned token clauses must populate kind-indexed node_token_dispatch"
    );

    let mut src = Vec::new();
    let mut tokens = Vec::new();
    for idx in 0_usize..40_usize {
        let start = u32::try_from(src.len()).unwrap_or(0);
        let text = if idx % 5 == 0 && idx / 5 < 16 {
            format!("tok_{:02}", idx / 5)
        } else {
            format!("noise_{idx:02}")
        };
        src.extend_from_slice(text.as_bytes());
        let end = u32::try_from(src.len()).unwrap_or(0);
        src.push(b' ');
        let tok_kind = KindBits(u16::try_from(10 + ((idx / 5) % 4)).unwrap_or(10));
        tokens.push((
            1,
            SyntaxToken {
                kind: tok_kind,
                field: FieldCode(0),
                significance: TokenSignificance::Significant,
                span: span(start, end),
            },
        ));
    }
    let len = u32::try_from(src.len()).unwrap_or(0);
    let provider = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, len, vec![1]),
            make_node(2, 0, 0, len, Vec::new()),
        ],
        tokens,
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec.execute(&prog, FileContext::from("toks.rs"), ByteSlice::from(&*src))?;
    let rules: Vec<usize> = hits.iter().map(|hit| hit.rule.0).collect();
    assert_eq!(rules, vec![0, 1, 2, 3, 4, 5, 6, 7]);
    Ok(())
}

#[test]
fn normalized_qualified_name_markdown_label_is_not_screened_out() -> Result<(), DirectTestError> {
    // R4-P0-06: Markdown lowercases reference labels (`[LINKNAME]` -> `qualified_name = "linkname"`).
    // Under `RawNameNormalization::Normalized`, `QualifiedName` must NOT emit a raw-byte literal screen
    // that rejects uppercase ASCII source `[LINKNAME]: /x\n\n[LINKNAME]`.
    let compiler = compiler::factory::new(QuietKit);
    let plan = MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)],
                tests: vec![StructuralTest::Fact {
                    property: SyntaxProperty::QualifiedName,
                    comparison: Comparison::Equal,
                    value: StructuralFactValue::Bytes(WordText::from("linkname")),
                }],
                edges: Vec::new(),
                capture: CaptureMode::Project,
            },
            conditions: Vec::new(),
            or_groups: Vec::new(),
            extent: MatchExtent::Single,
            suppression: EmissionPolicy::Unconditional,
        },
        alternatives: Vec::new(),
    };
    let norm_caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    let prog = compiler.compile_with_capabilities(&[], norm_caps, &[plan])?;
    let src = b"[LINKNAME]: /x\n\n[LINKNAME]";
    let provider = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 26, vec![1]),
            make_leaf_node(2, 0, 16, 26, "linkname"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        annotation_kind: AnnotationKind::Absent,
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
    };
    let policy = RecordingPolicy::default();
    let mut exec = make_exec(&provider, &policy);
    let hits = exec.execute(
        &prog,
        FileContext::from("doc.md"),
        ByteSlice::from(&src[..]),
    )?;
    assert_eq!(
        provider.parses.get(),
        1,
        "normalized provider must not screen out uppercase ASCII source"
    );
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (16, 26));
    Ok(())
}
