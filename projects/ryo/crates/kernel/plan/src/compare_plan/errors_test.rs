//! Unit tests proving every `ComparePlanError` variant is reachable from public planning flows.

use super::concepts::compare_lowerer;
use super::errors::ComparePlanError;
use super::factory;
use super::interface::ComparePlanServicePort as _;
use super::types::{CompareCellType, ParameterBindings, RelationColumnSchema, RelationSchema};
use crate::pattern_lower;
use crate::pattern_plan::concepts::pattern_lowerer;
use crate::pattern_plan::types::PatternFault;
use instrumentation::Off;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldWord,
    KindVocabulary, KindWord, LanguageName, MultiValuedFields, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxProperty, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::PatternLibrary;
use ryo_ryoql::query_tokens::types::WordText;

fn err_caps() -> ProviderCapabilities {
    ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL,
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        multi_valued_fields: MultiValuedFields::EMPTY,
        escape_introducers: EscapeIntroducers::None,
        binding_target_source: BindingTargetSource::MayBeSynthetic,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
    }
}

fn err_vocab() -> KindVocabulary {
    KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("program".to_owned())],
        language: LanguageName::from("generic".to_owned()),
        kinds: ["program", "fn_def", "ident", "tok"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["", "name"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    }
}

fn err_hosted() -> Vec<RelationSchema> {
    vec![RelationSchema {
        name: WordText::from("rows"),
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
    }]
}

#[test]
fn reaches_syntax_schema_alias_const_regex_and_capability_error_variants() {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let pat_lower = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let lowerer = compare_lowerer::factory::new(pat_lower, Off);
    let planner = factory::new(parser, lowerer, Off);
    let vocab = err_vocab();
    let hosted = err_hosted();
    let empty = ParameterBindings::empty();
    let caps = err_caps();

    let plan = |src: &str, schemas: &[RelationSchema]| {
        planner.plan_query_with_capabilities(
            src.into(),
            &vocab,
            Count(3_usize),
            schemas,
            &empty,
            caps,
        )
    };

    assert!(matches!(
        plan("not valid ryoql !!!", &hosted),
        Err(ComparePlanError::Syntax(_))
    ));
    assert!(matches!(
        plan("match x: unknown_kind; emit x;", &hosted),
        Err(ComparePlanError::Pattern(PatternFault::Kind(_)))
    ));
    let dup_schemas = [hosted[0].clone(), hosted[0].clone()];
    assert!(matches!(
        plan("compare a in rows; emit a;", dup_schemas.as_slice()),
        Err(ComparePlanError::DuplicateRelation(_))
    ));
    assert!(matches!(
        plan(
            "match n: ident; extract rel (x = n.text, x = n.text);",
            &hosted
        ),
        Err(ComparePlanError::DuplicateColumn(_))
    ));
    assert!(matches!(
        plan(
            "compare a in rows, a in rows where a.val = a.val; emit a;",
            &hosted
        ),
        Err(ComparePlanError::DuplicateAlias(_))
    ));
    assert!(matches!(
        plan("compare a in ghost_rel; emit a;", &hosted),
        Err(ComparePlanError::UnknownRelation(_))
    ));
    assert!(matches!(
        plan("compare a in rows where ghost.val = 1; emit a;", &hosted),
        Err(ComparePlanError::UnknownAlias(_))
    ));
    assert!(matches!(
        plan("compare a in rows where a.file = 1; emit a;", &hosted),
        Err(ComparePlanError::InvalidExpression)
    ));
    assert!(matches!(
        plan(
            r#"compare a in rows where a.file matches "["; emit a;"#,
            &hosted
        ),
        Err(ComparePlanError::InvalidRegex(_))
    ));
    assert!(matches!(
        plan(
            "compare a in rows where a.file in @MISSING; emit a;",
            &hosted
        ),
        Err(ComparePlanError::UnknownConst(_))
    ));
    assert!(matches!(
        planner.lower_with_params_and_capabilities(
            "compare a in rows; emit a;".into(),
            &vocab,
            Count(3_usize),
            &empty,
            caps,
        ),
        Err(ComparePlanError::MissingMatchClause)
    ));

    let restricted = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL - SyntaxProperty::RangeStart,
        ..caps
    };
    assert!(matches!(
        planner.validate_query_with_capabilities(
            "match n: ident where n.range_start >= 0; emit n;".into(),
            &vocab,
            Count(3_usize),
            &hosted,
            &[],
            restricted,
        ),
        Err(ComparePlanError::UnsupportedProperty(
            SyntaxProperty::RangeStart
        ))
    ));
    assert!(matches!(
        planner.validate_query_with_capabilities(
            "match l: line; emit l;".into(),
            &vocab,
            Count(3_usize),
            &hosted,
            &[],
            caps,
        ),
        Err(ComparePlanError::UnindexableClause)
    ));
}
