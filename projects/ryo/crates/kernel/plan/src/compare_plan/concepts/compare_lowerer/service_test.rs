//! Contract and unit tests for `CompareLowererServicePort`.

use super::super::super::errors::ComparePlanError;
use super::super::super::types::{
    CompareCellType, CompareColumnRef, CompareExpr, ParamValue, ParameterBindings,
    RelationColumnSchema, RelationSchema, ScalarEquiDir, StageOneMatch,
};
use super::factory;
use super::interface::CompareLowererServicePort;
use crate::pattern_lower;
use crate::pattern_plan::concepts::pattern_lowerer;
use instrumentation::Off;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldWord,
    KindVocabulary, KindWord, LanguageName, MultiValuedFields, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxProperty, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::interface::PatternServicePort as _;
use ryo_ryoql::pattern::types::{PatternLibrary, QueryProgram};
use ryo_ryoql::query_tokens::types::WordText;

fn test_caps() -> ProviderCapabilities {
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

fn test_vocab() -> KindVocabulary {
    KindVocabulary {
        grammar: Vec::new(),
        roots: vec![KindWord::from("program".to_owned())],
        language: LanguageName::from("generic".to_owned()),
        kinds: ["program", "fn_def", "block", "ident", "tok"]
            .map(|word| KindWord::from(word.to_owned()))
            .to_vec(),
        fields: ["", "name", "body"]
            .map(|word| FieldWord::from(word.to_owned()))
            .to_vec(),
        fixed: Vec::new(),
    }
}

fn make_lowerer() -> impl CompareLowererServicePort {
    let inner = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    factory::new(inner, Off)
}

fn parse_program(source: &str) -> QueryProgram {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    parser.parse_program(source.into()).expect("valid ryoql")
}

fn check(lowerer: &impl CompareLowererServicePort) {
    let vocab = test_vocab();
    let caps = test_caps();
    let empty = ParameterBindings::empty();
    let source = "match fn_node: fn_def; emit fn_node;";

    let validated = lowerer
        .validate_program(
            parse_program(source),
            &vocab,
            Count(4_usize),
            &[],
            &[],
            caps,
        )
        .expect("contract validate_program");
    assert_eq!(validated.match_clauses, Count(1_usize));

    let match_plan = lowerer
        .lower_match_only(parse_program(source), &vocab, Count(4_usize), &empty, caps)
        .expect("contract lower_match_only");
    assert!(match_plan.alternatives.is_empty());

    let query_plan = lowerer
        .plan_program(
            parse_program(source),
            &vocab,
            Count(4_usize),
            &[],
            &empty,
            caps,
        )
        .expect("contract plan_program");
    assert!(matches!(query_plan.match_plan, StageOneMatch::Present(_)));

    let left_col = CompareExpr::Column(CompareColumnRef {
        binding: Count::ZERO,
        column: Count::ZERO,
        cell_type: CompareCellType::Text,
    });
    let right_col = CompareExpr::Column(CompareColumnRef {
        binding: Count(1_usize),
        column: Count::ZERO,
        cell_type: CompareCellType::Text,
    });
    assert_eq!(
        lowerer.classify_scalar_equi_pair(&left_col, &right_col, &[Count::ZERO], Count(1_usize)),
        ScalarEquiDir::LeftProbeRightBuild
    );
    assert_eq!(
        lowerer.classify_scalar_equi_pair(&right_col, &left_col, &[Count::ZERO], Count(1_usize)),
        ScalarEquiDir::RightProbeLeftBuild
    );

    let regex = lowerer.glob_to_regex_source(&WordText::from("src/**/*.{txt,cfg}"));
    assert_eq!(regex.as_ref(), "^src/(?:.*/)?[^/]*\\.(?:txt|cfg)$");
}

#[test]
fn compare_lowerer_contract() {
    let lowerer = make_lowerer();
    check(&lowerer);
}

#[test]
fn cancels_algebraic_and_constant_capture_equi_keys() {
    let lowerer = make_lowerer();
    let col_a = CompareExpr::Column(CompareColumnRef {
        binding: Count::ZERO,
        column: Count::ZERO,
        cell_type: CompareCellType::Number,
    });
    let col_b = CompareExpr::Column(CompareColumnRef {
        binding: Count(1_usize),
        column: Count::ZERO,
        cell_type: CompareCellType::Number,
    });
    let cancelled_a = CompareExpr::Subtract(Box::new(col_a.clone()), Box::new(col_a.clone()));
    let cancelled_b = CompareExpr::Subtract(Box::new(col_b.clone()), Box::new(col_b.clone()));
    assert_eq!(
        lowerer.classify_scalar_equi_pair(
            &cancelled_a,
            &cancelled_b,
            &[Count::ZERO],
            Count(1_usize)
        ),
        ScalarEquiDir::None
    );

    let const_cap_a = CompareExpr::Capture(Box::new(col_a), WordText::from("^(const)"));
    let const_cap_b = CompareExpr::Capture(Box::new(col_b), WordText::from("^(const)"));
    assert_eq!(
        lowerer.classify_scalar_equi_pair(
            &const_cap_a,
            &const_cap_b,
            &[Count::ZERO],
            Count(1_usize)
        ),
        ScalarEquiDir::None
    );
}

#[test]
fn rejects_unsupported_properties_unindexable_clauses_and_unbounded_subqueries() {
    let lowerer = make_lowerer();
    let vocab = test_vocab();
    let hosted = vec![
        RelationSchema {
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
        },
        RelationSchema {
            name: WordText::from("other"),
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
    ];
    let restricted = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL - SyntaxProperty::RangeStart,
        ..test_caps()
    };
    assert_eq!(
        lowerer.validate_program(
            parse_program("match n: ident where n.range_start >= 0; emit n;"),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            restricted,
        ),
        Err(ComparePlanError::UnsupportedProperty(
            SyntaxProperty::RangeStart
        ))
    );
    assert_eq!(
        lowerer.validate_program(
            parse_program("match l: line; emit l;"),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            test_caps(),
        ),
        Err(ComparePlanError::UnindexableClause)
    );
    assert_eq!(
        lowerer.validate_program(
            parse_program(
                "compare a in rows where exists (b in other where a.val < b.val); emit a.file;"
            ),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            test_caps(),
        ),
        Err(ComparePlanError::UnboundedJoin)
    );
}

#[test]
fn substitutes_typed_params_and_translates_globs() {
    let lowerer = make_lowerer();
    let vocab = test_vocab();
    let mut bindings = ParameterBindings::empty();
    drop(bindings.0.insert(
        WordText::from("n"),
        ParamValue::Number(Integer::from(3_i64)),
    ));
    drop(bindings.0.insert(
        WordText::from("allowed"),
        ParamValue::TextList(vec![WordText::from("alpha"), WordText::from("beta")]),
    ));
    let query = "
        param n: number;
        param allowed: list<text>;
        const NAMES = $allowed;
        match fn_node: fn_def { name: nm: ident where nm.text in @NAMES } where fn_node.line >= $n;
        emit fn_node;
    ";
    let plan = lowerer
        .lower_match_only(
            parse_program(query),
            &vocab,
            Count(4_usize),
            &bindings,
            test_caps(),
        )
        .expect("parameterized rule lowers");
    assert!(plan.alternatives.is_empty());

    let single = lowerer.glob_to_regex_source(&WordText::from("a?.txt"));
    assert_eq!(single.as_ref(), "^a[^/]\\.txt$");
}
