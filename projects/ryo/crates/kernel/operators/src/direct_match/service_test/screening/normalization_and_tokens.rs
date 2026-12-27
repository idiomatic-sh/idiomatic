//! Raw-name normalization screening and AST-owned token-root precheck dispatch tests.

use super::super::super::concepts::compiler;
use super::super::super::concepts::compiler::interface::CompilerServicePort as _;
use super::super::super::interface::DirectMatchServicePort as _;
use super::super::super::schema::{FileContext, ScreenMode};
use super::super::harness::{
    DirectTestError, FixtureProvider, QuietKit, make_exec, make_leaf_node, make_node, span,
};
use ryo_language::author::types::ByteSlice;
use ryo_language::walk::concepts::syntax_tree::schema::{SyntaxToken, TokenSignificance};
use ryo_language::{FieldCode, KindBits, SyntaxAcceptance, SyntaxProperty};
use ryo_plan::pattern_plan::types::{
    CaptureMode, Comparison, EdgeKey, EdgePath, EmissionPolicy, LineSpatialFilter, MatchClause,
    MatchElement, MatchExtent, MatchPlan, Navigation, Seal, StructuralEdge, StructuralFactValue,
    StructuralMatch, StructuralTest,
};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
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
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };

    let compiler = compiler::factory::new(QuietKit);

    // 1. Default `Normalized` capability MUST NOT assume raw bytes contain `_1234`.
    let conservative_prog = compiler.compile_with_capabilities(
        &[],
        super::super::harness::test_caps(),
        std::slice::from_ref(&rule),
    )?;
    let conservative_provider = make_entity_provider();
    let conservative_hits = super::super::harness::run_screened(
        &conservative_provider,
        &conservative_prog,
        "doc.md",
        entity_src,
    )?;
    assert_eq!(conservative_provider.parses.get(), 1);
    assert_eq!(conservative_hits.len(), 1);
    assert_eq!(
        (conservative_hits[0].start.0, conservative_hits[0].end.0),
        (4, 13)
    );

    // 2. Explicit `VerbatimOrBackslashEscaped` capability enables raw-byte needle screening.
    let verbatim_caps = ProviderCapabilities {
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        ..super::super::harness::test_caps()
    };
    let verbatim_prog =
        compiler.compile_with_capabilities(&[], verbatim_caps, std::slice::from_ref(&rule))?;
    let skipped_provider = make_entity_provider();
    let skipped_hits = super::super::harness::run_screened(
        &skipped_provider,
        &verbatim_prog,
        "code.rs",
        entity_src,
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
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let matched_hits = super::super::harness::run_screened(
        &matched_provider,
        &verbatim_prog,
        "code.rs",
        literal_src,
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
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &prog,
            FileContext::from("toks.rs"),
            ByteSlice::from(&*src),
            ScreenMode::Screened,
        )?
        .hits;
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
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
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
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let exec = make_exec(&provider);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &prog,
            FileContext::from("doc.md"),
            ByteSlice::from(&src[..]),
            ScreenMode::Screened,
        )?
        .hits;
    assert_eq!(
        provider.parses.get(),
        1,
        "normalized provider must not screen out uppercase ASCII source"
    );
    assert_eq!(hits.len(), 1);
    assert_eq!((hits[0].start.0, hits[0].end.0), (16, 26));
    Ok(())
}

fn build_alias_string_decoded_plan() -> MatchPlan {
    MatchPlan {
        first: MatchClause {
            root: StructuralMatch {
                line_spatial: LineSpatialFilter::Any,
                element: MatchElement::Node,
                kinds: vec![KindBits(2)], // call
                tests: Vec::new(),
                edges: vec![StructuralEdge {
                    navigation: Navigation::Field(FieldCode(1)), // arg
                    through: EdgePath::Direct,
                    seal: Seal::Exists,
                    key: EdgeKey::Unkeyed,
                    target: StructuralMatch {
                        line_spatial: LineSpatialFilter::Any,
                        element: MatchElement::Node,
                        kinds: vec![KindBits(3)], // ident
                        tests: vec![StructuralTest::Fact {
                            property: SyntaxProperty::StringDecoded,
                            comparison: Comparison::Equal,
                            value: StructuralFactValue::Bytes(WordText::from("!")),
                        }],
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
    }
}

#[test]
fn alias_resolved_string_decoded_is_not_screened_out_and_matches_call_arg()
-> Result<(), DirectTestError> {
    // R2.02: Under `StringDecodedSource::AliasResolved` (e.g., TypeScript `const k = "!"; f(k);`),
    // `StringDecoded` MUST NOT derive raw-source screens or lifted fast-gate needles from `x.string_decoded = "!"`,
    // because `f(k)` contains no `"!"` bytes.
    use super::super::super::schema::internal::LiteralScreen;

    let compiler = compiler::factory::new(QuietKit);
    let plan = build_alias_string_decoded_plan();

    let alias_caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::VerbatimOrBackslashEscaped,
        string_decoded_source: StringDecodedSource::AliasResolved,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let local_caps = ProviderCapabilities {
        string_decoded_source: StringDecodedSource::LocalSpan,
        ..alias_caps
    };

    let alias_prog =
        compiler.compile_with_capabilities(&[], alias_caps, std::slice::from_ref(&plan))?;
    assert!(
        matches!(alias_prog.body.literal_screen, LiteralScreen::Disabled),
        "AliasResolved StringDecoded must not produce a file-level raw literal screen"
    );
    assert!(
        alias_prog.body.clauses[0].root_needles.is_empty(),
        "AliasResolved StringDecoded must not lift raw needles into the enclosing call shape"
    );

    let local_prog = compiler.compile_with_capabilities(&[], local_caps, &[plan])?;
    assert!(
        !local_prog.body.clauses[0].root_needles.is_empty(),
        "LocalSpan StringDecoded continues to lift raw needles into the enclosing call shape"
    );

    // Case 1: `const k = "!"; f(k);` — call span `f(k)` has NO `!` byte; alias-resolved `k` returns "!".
    let src_with_const = b"const k = \"!\"; f(k);";
    let provider_const = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 20, vec![1]),
            make_node(2, 0, 15, 19, vec![2]), // f(k)
            make_leaf_node(3, 1, 17, 18, "!"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let exec = make_exec(&provider_const);
    let mut scratch = exec.new_scratch();
    let hits = exec
        .execute(
            &mut scratch,
            &alias_prog,
            FileContext::from("alias.ts"),
            ByteSlice::from(&src_with_const[..]),
            ScreenMode::Screened,
        )?
        .hits;
    assert_eq!(hits.len(), 1, "f(k) must match when k.string_decoded = '!'");
    assert_eq!((hits[0].start.0, hits[0].end.0), (15, 19));

    // Case 2: `f(k);` — entire file has NO `!`, `\\`, or `&` bytes at all; must NOT be pre-screened out.
    let src_no_bang = b"f(k);";
    let provider_no_bang = FixtureProvider {
        nodes: vec![
            make_node(1, 0, 0, 5, vec![1]),
            make_node(2, 0, 0, 4, vec![2]), // f(k)
            make_leaf_node(3, 1, 2, 3, "!"),
        ],
        tokens: Vec::new(),
        comments: Vec::new(),
        scoped_directives: Vec::new(),
        acceptance: SyntaxAcceptance::Accepted,
        parses: Cell::new(0),
        fact_calls: Cell::new(0),
        comment_calls: Cell::new(0),
        directive_calls: Cell::new(0),
    };
    let exec_no_bang = make_exec(&provider_no_bang);
    let mut scratch_no_bang = exec_no_bang.new_scratch();
    let hits_no_bang = exec_no_bang
        .execute(
            &mut scratch_no_bang,
            &alias_prog,
            FileContext::from("alias_import.ts"),
            ByteSlice::from(&src_no_bang[..]),
            ScreenMode::Screened,
        )?
        .hits;
    assert_eq!(provider_no_bang.parses.get(), 1);
    assert_eq!(hits_no_bang.len(), 1);
    assert_eq!((hits_no_bang[0].start.0, hits_no_bang[0].end.0), (0, 4));
    Ok(())
}
