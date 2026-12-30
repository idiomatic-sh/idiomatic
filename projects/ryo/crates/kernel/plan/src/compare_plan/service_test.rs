//! Unit tests for `ParameterBindings`, `ExtractPlan`, `ComparePlan`, and `validate_query`.

use super::concepts::compare_lowerer;
use super::errors::ComparePlanError;
use super::factory;
use super::interface::ComparePlanServicePort;
use super::types::{
    CompareCellType, CompareColumnRef, CompareEmitAnchor, CompareExpr, ComparePredicate,
    ParamValue, ParameterBindings, RelationColumnSchema, RelationSchema, ScalarEquiDir,
    StageOneMatch,
};
use crate::pattern_lower;
use crate::pattern_plan::concepts::pattern_lowerer;
use crate::pattern_plan::types::{MatchValue, PatternFault, StructuralTest};
use instrumentation::Off;
use ryo_relations::cells::types::Integer;
use ryo_relations::description::types::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers, FieldWord,
    KindVocabulary, KindWord, LanguageName, MultiValuedFields, ProviderCapabilities,
    RawNameNormalization, StringDecodedSource, SyntaxPropertyMask,
};
use ryo_relations::table::types::Count;
use ryo_ryoql::pattern::types::{ParamDefinition, ParamType, PatternLibrary};
use ryo_ryoql::query_tokens::types::WordText;

mod validation_regressions;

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

fn make_planner() -> impl ComparePlanServicePort {
    let tokens = ryo_ryoql::query_tokens::factory::new(Off);
    let parser = ryo_ryoql::factory::new(tokens, PatternLibrary::empty(), Off);
    let pat_lower = pattern_lower::factory::new(pattern_lowerer::factory::new(Off), Off);
    let lowerer = compare_lowerer::factory::new(pat_lower, Off);
    factory::new(parser, lowerer, Off)
}

fn bind_text(bindings: &mut ParameterBindings, name: &str, value: &str) {
    drop(bindings.0.insert(
        WordText::from(name),
        ParamValue::Text(WordText::from(value)),
    ));
}

fn bind_number(bindings: &mut ParameterBindings, name: &str, value: i64) {
    drop(bindings.0.insert(
        WordText::from(name),
        ParamValue::Number(Integer::from(value)),
    ));
}

fn bind_number_list(bindings: &mut ParameterBindings, name: &str, values: &[i64]) {
    drop(bindings.0.insert(
        WordText::from(name),
        ParamValue::NumberList(values.iter().copied().map(Integer::from).collect()),
    ));
}

#[test]
fn contract() {
    let planner = make_planner();
    check(&planner);
}

fn check(planner: &impl ComparePlanServicePort) {
    let vocab = test_vocab();
    let caps = test_caps();
    let empty = ParameterBindings::empty();
    let query = "match fn_node: fn_def; emit fn_node;";
    let validated = planner
        .validate_query_with_capabilities(query.into(), &vocab, Count(4_usize), &[], &[], caps)
        .expect("contract validate");
    assert_eq!(validated.match_clauses, Count(1_usize));
    let lowered = planner
        .lower_with_params_and_capabilities(query.into(), &vocab, Count(4_usize), &empty, caps)
        .expect("contract lower");
    assert!(lowered.alternatives.is_empty());
    let query_plan = planner
        .plan_query_with_capabilities(query.into(), &vocab, Count(4_usize), &[], &empty, caps)
        .expect("contract plan");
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
        planner.classify_scalar_equi_pair(&left_col, &right_col, &[Count::ZERO], Count(1_usize)),
        ScalarEquiDir::LeftProbeRightBuild
    );
    assert_eq!(
        planner
            .glob_to_regex_source(&WordText::from("src/*.txt"))
            .as_ref(),
        "^src/[^/]*\\.txt$"
    );
}

#[test]
fn param_substitution_lowers_to_native_stage_one_tests_and_rejects_errors() {
    let planner = make_planner();
    let vocab = test_vocab();

    let query = "
        param prefix: text;
        param min_line: number;
        param allowed: list<text>;
        param counts: list<number>;
        const ALLOWED_NAMES = $allowed;
        match fn_node: fn_def {
            name: nm: ident where nm.text in @ALLOWED_NAMES and nm.text starts_with $prefix
        } where fn_node.line >= $min_line and fn_node.start > 0;
        emit fn_node;
    ";

    let mut bindings = ParameterBindings::empty();
    bind_text(&mut bindings, "prefix", "handle_");
    bind_number(&mut bindings, "min_line", 5_i64);
    drop(bindings.0.insert(
        WordText::from("allowed"),
        ParamValue::TextList(vec![WordText::from("handle_a"), WordText::from("handle_b")]),
    ));
    bind_number_list(&mut bindings, "counts", &[1_i64, 2_i64]);

    let caps = test_caps();
    let lower_p = |src: &str, bind: &ParameterBindings| {
        planner.lower_with_params_and_capabilities(src.into(), &vocab, Count(4_usize), bind, caps)
    };
    let plan = lower_p(query, &bindings).expect("parameterized match plan lowers natively");
    let name_tests = &plan.first.root.edges[0].target.tests;
    assert!(
        name_tests.iter().any(|test| matches!(
            test,
            StructuralTest::SourceOneOf(words) if words.len() == 2
        )),
        "list<text> param lowered to native SourceOneOf"
    );
    assert!(
        name_tests.iter().any(|test| matches!(
            test,
            StructuralTest::StartsWith(pfx) if pfx.as_ref() == "handle_"
        )),
        "text param lowered to native StartsWith"
    );
    assert!(
        plan.first.conditions.iter().any(|cond| matches!(
            cond.right,
            MatchValue::Number(num) if i64::from(num) == 5_i64
        )),
        "number param lowered to native integer constant"
    );

    let empty = ParameterBindings::empty();
    assert!(
        matches!(
            lower_p(query, &empty),
            Err(ComparePlanError::MissingParam(name)) if name.as_ref() == "prefix"
        ),
        "missing param rejected"
    );

    let mut wrong = bindings.clone();
    bind_number(&mut wrong, "prefix", 42_i64);
    assert!(
        matches!(
            lower_p(query, &wrong),
            Err(ComparePlanError::ParamTypeMismatch(name)) if name.as_ref() == "prefix"
        ),
        "type mismatch rejected"
    );

    let undeclared = "match nm: ident where nm.text = $ghost; emit nm;";
    assert!(
        matches!(
            lower_p(undeclared, &empty),
            Err(ComparePlanError::UndeclaredParam(name)) if name.as_ref() == "ghost"
        ),
        "undeclared param rejected"
    );

    let dup = "param lim: number; param lim: number; match nm: ident; emit nm;";
    let mut lim_bind = ParameterBindings::empty();
    bind_number(&mut lim_bind, "lim", 1_i64);
    assert!(
        matches!(
            lower_p(dup, &lim_bind),
            Err(ComparePlanError::DuplicateParam(name)) if name.as_ref() == "lim"
        ),
        "duplicate param rejected"
    );
}

fn hosted_graph_schemas() -> Vec<RelationSchema> {
    vec![
        RelationSchema {
            name: WordText::from("host.edges"),
            columns: vec![
                RelationColumnSchema {
                    name: WordText::from("src"),
                    cell_type: CompareCellType::Text,
                },
                RelationColumnSchema {
                    name: WordText::from("dst"),
                    cell_type: CompareCellType::Text,
                },
            ],
        },
        RelationSchema {
            name: WordText::from("host.refs"),
            columns: vec![
                RelationColumnSchema {
                    name: WordText::from("target"),
                    cell_type: CompareCellType::Text,
                },
                RelationColumnSchema {
                    name: WordText::from("owner-file"),
                    cell_type: CompareCellType::File,
                },
                RelationColumnSchema {
                    name: WordText::from("weight"),
                    cell_type: CompareCellType::Number,
                },
            ],
        },
    ]
}

#[test]
fn plans_stage_one_extract_and_stage_two_compare_with_hosted_schemas() {
    let planner = make_planner();
    let vocab = test_vocab();
    let hosted = hosted_graph_schemas();
    let query = r#"
        param min_refs: number;
        param allowed_weights: list<number>;
        match fn_node: fn_def { name: nm: ident, body: bd: block };
        extract funcs (
            file = fn_node.file,
            name = nm.text,
            body = bd.text,
            loc = fn_node.span,
            hull = span(nm, bd)
        );
        compare left in funcs, right in funcs
        where left.body = right.body
          and left.file < right.file
          and count(ref_row in "host.refs" distinct "owner-file" where ref_row.target = left.name and ref_row.weight in $allowed_weights) >= $min_refs
          and not exists (ref_row in "host.refs" where ref_row.target = right.name and ref_row.weight = 99)
          and cyclic("host.edges", "src", "dst", left.name, right.name);
        emit left.loc (other_file = right.file, label = concat(left.name, ":", capture(right.name, "^([a-z]+)")));
    "#;

    let mut bindings = ParameterBindings::empty();
    bind_number(&mut bindings, "min_refs", 2_i64);
    bind_number_list(&mut bindings, "allowed_weights", &[1_i64, 2_i64, 3_i64]);

    let plan = planner
        .plan_query_with_capabilities(
            query.into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &bindings,
            test_caps(),
        )
        .expect("full multi-stage query lowers cleanly");
    assert_eq!(
        plan.match_plan,
        StageOneMatch::Absent,
        "no direct match clauses"
    );
    assert_eq!(plan.extract_plan.clauses.len(), 1, "one extract clause");
    assert_eq!(
        plan.extract_plan.schemas.len(),
        1,
        "one derived relation schema"
    );
    assert_eq!(
        plan.extract_plan.schemas[0].columns[0].cell_type,
        CompareCellType::File,
        "file column typed as File"
    );
    assert_eq!(
        plan.extract_plan.schemas[0].columns[3].cell_type,
        CompareCellType::Span,
        "span column typed as Span"
    );
    assert_eq!(
        plan.extract_plan.schemas[0].columns[4].cell_type,
        CompareCellType::Span,
        "hull span column typed as Span"
    );
    assert_eq!(plan.compare_plan.clauses.len(), 1, "one compare clause");
    let cmp = &plan.compare_plan.clauses[0];
    assert!(
        matches!(cmp.anchor, CompareEmitAnchor::SpanColumn(col) if col.column == Count(3_usize)),
        "emit anchor targets span column"
    );
    assert_eq!(cmp.fields.len(), 2, "two structured emit fields");
    assert!(
        matches!(cmp.predicate, ComparePredicate::And(..)),
        "conjunctive predicate tree"
    );
}

#[test]
fn rejects_conflicting_extract_schemas_for_same_relation() {
    let planner = make_planner();
    let vocab = test_vocab();
    let bad_schema = "
        match fn_node: fn_def { name: nm: ident };
        extract funcs (name = nm.text);
        match fn_node: fn_def { name: nm: ident };
        extract funcs (other = fn_node.start);
    ";
    assert!(
        matches!(
            planner.plan_query_with_capabilities(
                bad_schema.into(),
                &vocab,
                Count(4_usize),
                &[],
                &ParameterBindings::empty(),
                test_caps(),
            ),
            Err(ComparePlanError::SchemaMismatch(name)) if name.as_ref() == "funcs"
        ),
        "conflicting extract schemas rejected"
    );
}

#[test]
fn validate_query_checks_single_and_multi_file_queries_statically() {
    let planner = make_planner();
    let vocab = test_vocab();
    let hosted = vec![RelationSchema {
        name: WordText::from("host.entries"),
        columns: vec![
            RelationColumnSchema {
                name: WordText::from("file"),
                cell_type: CompareCellType::File,
            },
            RelationColumnSchema {
                name: WordText::from("key"),
                cell_type: CompareCellType::Text,
            },
            RelationColumnSchema {
                name: WordText::from("score"),
                cell_type: CompareCellType::Number,
            },
        ],
    }];
    let declared = vec![ParamDefinition {
        name: WordText::from("threshold"),
        param_type: ParamType::Number,
    }];
    let caps = test_caps();

    let single = "param threshold: number; match fn_node: fn_def where fn_node.line > $threshold; emit fn_node;";
    let summary_single = planner
        .validate_query_with_capabilities(
            single.into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &declared,
            caps,
        )
        .expect("single-file query validates");
    assert_eq!(
        summary_single.match_clauses,
        Count(1_usize),
        "one match clause"
    );
    assert_eq!(
        summary_single.compare_clauses,
        Count(0_usize),
        "no compare clauses"
    );

    let multi = r#"
        param threshold: number;
        compare item in "host.entries" where item.score >= $threshold;
        emit item (score = item.score);
    "#;
    let summary_multi = planner
        .validate_query_with_capabilities(
            multi.into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &declared,
            caps,
        )
        .expect("multi-file query validates");
    assert_eq!(
        summary_multi.compare_clauses,
        Count(1_usize),
        "one compare clause"
    );
    assert_eq!(
        summary_multi.referenced_relations,
        vec![WordText::from("host.entries")],
        "referenced relation tracked"
    );

    let bad_col = r#"compare item in "host.entries" where item.missing = 1; emit item;"#;
    assert!(
        matches!(
            planner.validate_query_with_capabilities(
                bad_col.into(),
                &vocab,
                Count(4_usize),
                &hosted,
                &declared,
                caps,
            ),
            Err(ComparePlanError::UnknownColumn(col)) if col.as_ref() == "missing"
        ),
        "unknown column rejected"
    );

    let bad_param = r#"param threshold: text; compare item in "host.entries" where item.key = $threshold; emit item;"#;
    assert!(
        matches!(
            planner.validate_query_with_capabilities(
                bad_param.into(),
                &vocab,
                Count(4_usize),
                &hosted,
                &declared,
                caps,
            ),
            Err(ComparePlanError::ParamTypeMismatch(name)) if name.as_ref() == "threshold"
        ),
        "param type mismatch rejected against declared_params"
    );
}

#[test]
fn extract_rejects_regex_on_compound_node_and_allows_lexical_token() {
    let planner = make_planner();
    let vocab = test_vocab();
    let empty = ParameterBindings::empty();

    let bad_node_regex = "
        match fn_node: fn_def;
        extract funcs (hits = count_matches(fn_node.text, \"x\"));
    ";
    assert!(
        matches!(
            planner.plan_query_with_capabilities(
                bad_node_regex.into(),
                &vocab,
                Count(4_usize),
                &[],
                &empty,
                test_caps(),
            ),
            Err(ComparePlanError::Pattern(PatternFault::Element))
        ),
        "compound AST node text regex rejected in extract column"
    );

    let good_tok_regex = "
        match t: token tok;
        extract toks (hits = count_matches(t.text, \"x\"));
    ";
    let plan = planner
        .plan_query_with_capabilities(
            good_tok_regex.into(),
            &vocab,
            Count(4_usize),
            &[],
            &empty,
            test_caps(),
        )
        .expect("lexical token text regex allowed in extract column");
    assert_eq!(plan.extract_plan.clauses.len(), 1);
}

#[test]
fn extract_reserves_files_and_rejects_unsupported_window_projection() {
    let planner = make_planner();
    let vocab = test_vocab();
    let empty = ParameterBindings::empty();

    let clobber_files = "
        match fn_node: fn_def;
        extract files (loc = fn_node.span);
    ";
    assert!(
        matches!(
            planner.plan_query_with_capabilities(
                clobber_files.into(),
                &vocab,
                Count(4_usize),
                &[],
                &empty,
                test_caps(),
            ),
            Err(ComparePlanError::ReservedRelation(name)) if name.as_ref() == "files"
        ),
        "extract files(...) rejected cleanly"
    );

    let win_projection = "
        match fn_node: fn_def;
        extract funcs (cnt = count_in_file(fn_node.text));
    ";
    assert!(
        matches!(
            planner.plan_query_with_capabilities(
                win_projection.into(),
                &vocab,
                Count(4_usize),
                &[],
                &empty,
                test_caps(),
            ),
            Err(ComparePlanError::InvalidExtractColumn(col)) if col.as_ref() == "cnt"
        ),
        "unsupported window projection column rejected cleanly"
    );
}

fn two_row_hosted_schemas() -> Vec<RelationSchema> {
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
fn validate_query_checks_declarations_and_cancelling_join_keys() {
    let planner = make_planner();
    let vocab = test_vocab();
    let hosted = two_row_hosted_schemas();
    let caps = test_caps();

    let dup_const = r#"
        const A = ["x"];
        const A = ["y"];
        compare a in left_rows;
        emit a.file;
    "#;
    assert!(
        matches!(
            planner.validate_query_with_capabilities(
                dup_const.into(),
                &vocab,
                Count(4_usize),
                &hosted,
                &[],
                caps,
            ),
            Err(ComparePlanError::Pattern(PatternFault::Duplicate(_)))
        ),
        "duplicate const rejected in compare-only validate_query_with_capabilities"
    );

    let dup_extract_const = r#"
        const A = ["x"];
        const A = ["y"];
        match fn_node: fn_def;
        extract funcs (loc = fn_node.span);
    "#;
    assert!(
        matches!(
            planner.validate_query_with_capabilities(
                dup_extract_const.into(),
                &vocab,
                Count(4_usize),
                &hosted,
                &[],
                caps,
            ),
            Err(ComparePlanError::Pattern(PatternFault::Duplicate(_)))
        ),
        "duplicate const rejected in extract-only validate_query_with_capabilities"
    );

    let cancelling = "
        compare a in left_rows, b in right_rows
        where a.val - a.val = b.val - b.val;
        emit a.file;
    ";
    assert_eq!(
        planner.validate_query_with_capabilities(
            cancelling.into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            caps,
        ),
        Err(ComparePlanError::UnboundedJoin),
        "cancelling join key rejected by validate_query_with_capabilities"
    );

    let disconnected = "
        compare a in left_rows, b in right_rows
        where a.val < b.val;
        emit a.file;
    ";
    assert_eq!(
        planner.validate_query_with_capabilities(
            disconnected.into(),
            &vocab,
            Count(4_usize),
            &hosted,
            &[],
            caps,
        ),
        Err(ComparePlanError::UnboundedJoin),
        "disconnected non-equi join rejected by validate_query_with_capabilities"
    );
}
