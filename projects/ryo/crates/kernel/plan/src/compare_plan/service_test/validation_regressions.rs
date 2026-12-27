//! Round-3 and Round-4 static query validation regressions (join keys, regex/globs, capabilities, dispatch).

use super::super::errors::ComparePlanError;
use super::super::service::{QueryValidationContext, validate_query_with_capabilities};
use super::super::types::{CompareCellType, RelationColumnSchema, RelationSchema};
use super::{test_caps, test_vocab};
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxProperty, SyntaxPropertyMask,
};
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;
use ryo_table::table::types::Count;

fn round3_hosted_schemas() -> Vec<RelationSchema> {
    vec![
        RelationSchema {
            name: WordText::from("left_rows"),
            columns: vec![
                RelationColumnSchema {
                    name: WordText::from("file"),
                    cell_type: CompareCellType::File,
                },
                RelationColumnSchema {
                    name: WordText::from("val"),
                    cell_type: CompareCellType::Number,
                },
            ],
        },
        RelationSchema {
            name: WordText::from("right_rows"),
            columns: vec![
                RelationColumnSchema {
                    name: WordText::from("file"),
                    cell_type: CompareCellType::File,
                },
                RelationColumnSchema {
                    name: WordText::from("val"),
                    cell_type: CompareCellType::Number,
                },
            ],
        },
    ]
}

#[test]
fn round3_rejects_foreign_canceled_keys_and_constant_captures() {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let vocab = test_vocab();
    let hosted = round3_hosted_schemas();

    let ctx = QueryValidationContext {
        vocabulary: &vocab,
        node_count: Count(4_usize),
        hosted_schemas: &hosted,
        declared_params: &[],
        capabilities: test_caps(),
    };

    // R3-P0-07: foreign syntactic reference on build side must NEVER be forgiven by cancellation.
    for query in [
        "compare a in left_rows, b in right_rows where a.val = b.val + a.val - a.val; emit a.file;",
        "compare a in left_rows, b in right_rows where a.val + b.val - b.val = b.val; emit a.file;",
        "compare a in left_rows, b in right_rows where a.val - a.val = b.val - b.val; emit a.file;",
        "compare a in left_rows where exists (b in right_rows where a.val = b.val + a.val - a.val); emit a.file;",
    ] {
        assert_eq!(
            validate_query_with_capabilities(&parser, Off, query.into(), &ctx),
            Err(ComparePlanError::UnboundedJoin),
            "R3-P0-07 foreign canceled key rejected: {query}"
        );
    }

    // R3-P0-07 positive: valid equi-key PLUS a canceled residual expression is accepted.
    let valid_with_residual = "
        compare a in left_rows, b in right_rows
        where a.val = b.val and a.val = b.val + a.val - a.val;
        emit a.file;
    ";
    assert!(
        validate_query_with_capabilities(&parser, Off, valid_with_residual.into(), &ctx).is_ok(),
        "real equi-key plus canceled residual accepted"
    );

    // R2-P0-11: constant-output regex captures rejected as degenerate join keys.
    for query in [
        r#"compare a in left_rows, b in right_rows where capture(a.file, "^()") = capture(b.file, "^()"); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where capture(a.file, "^(const)") = capture(b.file, "^(const)"); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where capture(a.file, "^(a|a)") = capture(b.file, "^(a|a)"); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where capture(a.file, "^") = capture(b.file, "^"); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where concat("p_", capture(a.file, "^()")) = concat("p_", capture(b.file, "^()")); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where len(capture(a.file, "^(abc)")) = len(capture(b.file, "^(abc)")); emit a.file;"#,
    ] {
        assert_eq!(
            validate_query_with_capabilities(&parser, Off, query.into(), &ctx),
            Err(ComparePlanError::UnboundedJoin),
            "R2-P0-11 constant-output capture join key rejected: {query}"
        );
    }

    // R2-P0-11 positive: dynamic regex capture IS accepted as a join key.
    let dynamic_capture = r#"
        compare a in left_rows, b in right_rows
        where capture(a.file, "^src/([^/]+)/") = capture(b.file, "^src/([^/]+)/");
        emit a.file;
    "#;
    assert!(
        validate_query_with_capabilities(&parser, Off, dynamic_capture.into(), &ctx).is_ok(),
        "dynamic capture join key accepted"
    );
}

#[test]
fn round3_validate_query_rejects_invalid_regex_and_glob_literals() {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let vocab = test_vocab();
    let hosted = round3_hosted_schemas();

    let ctx = QueryValidationContext {
        vocabulary: &vocab,
        node_count: Count(4_usize),
        hosted_schemas: &hosted,
        declared_params: &[],
        capabilities: test_caps(),
    };

    // R2-P1-10: invalid regex/glob literals rejected identically inside validate_query_with_capabilities.
    for bad_regex_query in [
        r#"compare a in left_rows where capture(a.file, "[") = "x"; emit a.file;"#,
        r#"compare a in left_rows where a.file matches "["; emit a.file;"#,
        r#"compare a in left_rows where a.file excludes "("; emit a.file;"#,
        r#"compare a in left_rows where a.file glob "src/{a,b"; emit a.file;"#,
        r#"compare a in left_rows where a.file not glob ["src/{a,b"]; emit a.file;"#,
        r#"match t: token tok; extract toks (hits = count_matches(t.text, "["));"#,
        r#"match t: token tok where t.text matches "["; emit t;"#,
    ] {
        assert!(
            matches!(
                validate_query_with_capabilities(&parser, Off, bad_regex_query.into(), &ctx),
                Err(ComparePlanError::InvalidRegex(_))
            ),
            "R2-P1-10 invalid regex/glob rejected by validate_query_with_capabilities: {bad_regex_query}"
        );
    }
}

#[test]
fn round4_validate_query_enforces_capabilities_and_dispatch_admissibility() {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let vocab = test_vocab();
    let hosted = round3_hosted_schemas();

    // 1. Unsupported node property rejected by validate_query_with_capabilities.
    let no_range_caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL.without(SyntaxProperty::RangeStart),
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let no_range_ctx = QueryValidationContext {
        vocabulary: &vocab,
        node_count: Count(4_usize),
        hosted_schemas: &hosted,
        declared_params: &[],
        capabilities: no_range_caps,
    };
    assert_eq!(
        validate_query_with_capabilities(
            &parser,
            Off,
            "match n: ident where n.range_start >= 0; emit n;".into(),
            &no_range_ctx,
        ),
        Err(ComparePlanError::UnsupportedProperty(
            SyntaxProperty::RangeStart
        )),
        "unsupported node property must be rejected by validate_query_with_capabilities"
    );
    assert_eq!(
        validate_query_with_capabilities(
            &parser,
            Off,
            "match n: ident; extract items (file = n.file, start_val = n.range_start);".into(),
            &no_range_ctx,
        ),
        Err(ComparePlanError::UnsupportedProperty(
            SyntaxProperty::RangeStart
        )),
        "unsupported property in extract projection must be rejected by validate_query_with_capabilities"
    );

    // 2. Token-specific unsupported property rejected even when node mask permits it (R4-P0-07 / R2-P1-10).
    let no_tok_qname = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL.without(SyntaxProperty::QualifiedName),
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    let no_tok_ctx = QueryValidationContext {
        vocabulary: &vocab,
        node_count: Count(4_usize),
        hosted_schemas: &hosted,
        declared_params: &[],
        capabilities: no_tok_qname,
    };
    assert_eq!(
        validate_query_with_capabilities(
            &parser,
            Off,
            "match t: token tok where t.qualified_name = \"foo\"; emit t;".into(),
            &no_tok_ctx,
        ),
        Err(ComparePlanError::UnsupportedProperty(
            SyntaxProperty::QualifiedName
        )),
        "token-unsupported property must be rejected by validate_query_with_capabilities"
    );

    // 3. Unindexable bare `line` or wildcard `token _` clause rejected identically to physical compiler.
    let full_ctx = QueryValidationContext {
        vocabulary: &vocab,
        node_count: Count(4_usize),
        hosted_schemas: &hosted,
        declared_params: &[],
        capabilities: test_caps(),
    };
    assert_eq!(
        validate_query_with_capabilities(&parser, Off, "match l: line; emit l;".into(), &full_ctx),
        Err(ComparePlanError::UnindexableClause),
        "bare line clause without discriminator must be rejected by validate_query_with_capabilities"
    );
    assert_eq!(
        validate_query_with_capabilities(
            &parser,
            Off,
            "match t: token _; emit t;".into(),
            &full_ctx,
        ),
        Err(ComparePlanError::UnindexableClause),
        "bare wildcard token clause without discriminator must be rejected by validate_query_with_capabilities"
    );
}
