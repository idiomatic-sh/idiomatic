//! Round-3 and Round-4 static query validation regressions (join keys, regex/globs, capabilities, dispatch).

use super::super as parent;
use crate::compare_plan::errors::ComparePlanError;
use crate::compare_plan::interface::ComparePlanServicePort as _;
use crate::compare_plan::types::{CompareCellType, RelationColumnSchema, RelationSchema};
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxProperty, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use ryo_ryoql::query_tokens::types::WordText;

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
    let planner = parent::make_planner();
    let vocab = parent::test_vocab();
    let hosted = round3_hosted_schemas();
    let caps = parent::test_caps();

    for query in [
        "compare a in left_rows, b in right_rows where a.val = b.val + a.val - a.val; emit a.file;",
        "compare a in left_rows, b in right_rows where a.val + b.val - b.val = b.val; emit a.file;",
        "compare a in left_rows, b in right_rows where a.val - a.val = b.val - b.val; emit a.file;",
        "compare a in left_rows where exists (b in right_rows where a.val = b.val + a.val - a.val); emit a.file;",
    ] {
        assert_eq!(
            planner.validate_query_with_capabilities(
                query.into(),
                &vocab,
                Count(4_usize),
                &hosted,
                &[],
                caps,
            ),
            Err(ComparePlanError::UnboundedJoin),
            "R3-P0-07 foreign canceled key rejected: {query}"
        );
    }

    let valid_with_residual = "
        compare a in left_rows, b in right_rows
        where a.val = b.val and a.val = b.val + a.val - a.val;
        emit a.file;
    ";
    assert!(
        planner
            .validate_query_with_capabilities(
                valid_with_residual.into(),
                &vocab,
                Count(4_usize),
                &hosted,
                &[],
                caps,
            )
            .is_ok(),
        "real equi-key plus canceled residual accepted"
    );

    for query in [
        r#"compare a in left_rows, b in right_rows where capture(a.file, "^()") = capture(b.file, "^()"); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where capture(a.file, "^(const)") = capture(b.file, "^(const)"); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where capture(a.file, "^(a|a)") = capture(b.file, "^(a|a)"); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where capture(a.file, "^") = capture(b.file, "^"); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where concat("p_", capture(a.file, "^()")) = concat("p_", capture(b.file, "^()")); emit a.file;"#,
        r#"compare a in left_rows, b in right_rows where len(capture(a.file, "^(abc)")) = len(capture(b.file, "^(abc)")); emit a.file;"#,
    ] {
        assert_eq!(
            planner.validate_query_with_capabilities(
                query.into(),
                &vocab,
                Count(4_usize),
                &hosted,
                &[],
                caps,
            ),
            Err(ComparePlanError::UnboundedJoin),
            "R2-P0-11 constant-output capture join key rejected: {query}"
        );
    }

    let dynamic_capture = r#"
        compare a in left_rows, b in right_rows
        where capture(a.file, "^src/([^/]+)/") = capture(b.file, "^src/([^/]+)/");
        emit a.file;
    "#;
    assert!(
        planner
            .validate_query_with_capabilities(
                dynamic_capture.into(),
                &vocab,
                Count(4_usize),
                &hosted,
                &[],
                caps,
            )
            .is_ok(),
        "dynamic capture join key accepted"
    );
}

#[test]
fn round3_validate_query_rejects_invalid_regex_and_glob_literals() {
    let planner = parent::make_planner();
    let vocab = parent::test_vocab();
    let hosted = round3_hosted_schemas();
    let caps = parent::test_caps();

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
                planner.validate_query_with_capabilities(
                    bad_regex_query.into(),
                    &vocab,
                    Count(4_usize),
                    &hosted,
                    &[],
                    caps,
                ),
                Err(ComparePlanError::InvalidRegex(_))
            ),
            "R2-P1-10 invalid regex/glob rejected by validate_query_with_capabilities: {bad_regex_query}"
        );
    }
}

#[test]
fn round4_validate_query_enforces_capabilities_and_dispatch_admissibility() {
    let planner = parent::make_planner();
    let vocab = parent::test_vocab();
    let hosted = round3_hosted_schemas();

    let no_range_caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL - SyntaxProperty::RangeStart,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    assert_eq!(
        planner.validate_query_with_capabilities(
            "match n: ident where n.range_start >= 0; emit n;".into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            no_range_caps,
        ),
        Err(ComparePlanError::UnsupportedProperty(
            SyntaxProperty::RangeStart
        )),
        "unsupported node property must be rejected by validate_query_with_capabilities"
    );
    assert_eq!(
        planner.validate_query_with_capabilities(
            "match n: ident; extract items (file = n.file, start_val = n.range_start);".into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            no_range_caps,
        ),
        Err(ComparePlanError::UnsupportedProperty(
            SyntaxProperty::RangeStart
        )),
        "unsupported property in extract projection must be rejected by validate_query_with_capabilities"
    );

    let no_tok_qname = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL - SyntaxProperty::QualifiedName,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    };
    assert_eq!(
        planner.validate_query_with_capabilities(
            "match t: token tok where t.qualified_name = \"foo\"; emit t;".into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            no_tok_qname,
        ),
        Err(ComparePlanError::UnsupportedProperty(
            SyntaxProperty::QualifiedName
        )),
        "token-unsupported property must be rejected by validate_query_with_capabilities"
    );

    let full_caps = parent::test_caps();
    assert_eq!(
        planner.validate_query_with_capabilities(
            "match l: line; emit l;".into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            full_caps,
        ),
        Err(ComparePlanError::UnindexableClause),
        "bare line clause without discriminator must be rejected by validate_query_with_capabilities"
    );
    assert_eq!(
        planner.validate_query_with_capabilities(
            "match t: token _; emit t;".into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            full_caps,
        ),
        Err(ComparePlanError::UnindexableClause),
        "bare wildcard token clause without discriminator must be rejected by validate_query_with_capabilities"
    );
}
