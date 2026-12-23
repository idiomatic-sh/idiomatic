//! Behavioral and table-driven proofs for the public validation workflow.
use super::errors::ValidateError;
use super::fixtures;
use super::fixtures::contract::{CASES, SCRIPTED_CASES};
use super::fixtures::{
    SAMPLE_ROOT, ScriptedLanguage, bogus_unknown_kind, contract, whole_sample_span,
};
use super::interface::ValidateUseCase as _;
use super::types::{AttributedOrigin, ValidateReport, ValidateRequest};
use crate::cases;
use crate::cases::Word;
use crate::domain::validation_languages::interface::ValidationLanguagesServicePort;
use crate::domain::validation_languages::service_test;
use crate::domain::validation_languages::service_test::connection_declaring;
use crate::domain::validation_languages::types::NamedDeclarations;
use crate::outbound::check::fixtures::fake;
use crate::outbound::check::fixtures::fake::{
    CallLog, CallStep, CheckFake, NoopInstruments, RootAnswer,
};
use crate::outbound::judge::fixtures::fake as judge_fake;
use crate::outbound::judge::fixtures::fake::JudgeFake;
use instrumentation::recording::Recorder;
use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use ryo_language::connection::concepts::languages::types::Languages;
use ryo_language::connection::types::{FileColumn, FileRelation};
use ryo_operators::operator_catalog::types::OperatorName;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::run::types::StepCount;
use ryo_plan::lower::errors::{PlanError, UnknownKind};
use ryo_plan::lower::types::JudgedQuery;
use ryo_relations::description::types::{
    KindVocabularies, KindVocabulary, KindWord, LanguageName, RelationName,
};
use ryo_ryoql::check::errors::CheckError;
use ryo_ryoql::check::types::{
    BoundObservationInput, CheckedQuery, NamedRelationSchema, ObservationBindingName,
    ObservationColumn, QuerySummary, RefusedQuery,
};
use ryo_ryoql::query_tokens::types::{
    Attribution, QueryOrigin, QuerySourceId, QueryText, QueryView, RefusalMessage,
};
use ryo_ryoql::ryo_ql_syntax::errors::QueryBundleError;
use ryo_ryoql::ryo_ql_syntax::schema::RyoQlQuery;
use ryo_table::table::types::{CellKind, ColumnName, Count, ShapeColumn};
use std::sync::{Arc, LazyLock, Mutex, PoisonError};

fn subject(request: ValidateRequest) -> Result<ValidateReport, ValidateError> {
    let language = ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), None);
    let implementation = crate::factory::new(
        fake::real_check_service(),
        judge_fake::real_lower_service(),
        language,
        NoopInstruments,
    );
    contract::check(&implementation, request)
}
#[test]
fn succeeds() {
    record_custom_port_traces();
    success_observations();
    no_language_linked_asks_no_kind();
    each_collaborator_is_crossed_once_per_request();
    validator_debug_hides_injected_collaborators();
    validator_accepts_interchangeable_declaration_sources();
    duplicate_named_declarations_resolve_first_match();
    cases::run(SCRIPTED_CASES, Word::Succeeds, fixtures::scripted);
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    declaration_span_follows_the_resolver_recorder();
    refusal_attribution();
    front_refusal_skips_judge();
    judge_refusal_skips_summary();
    multi_language_unknown_kind_lists_all_languages();
    empty_root_is_rejected_and_zero_span_observation_refusal_is_preserved();
    attributed_origin_skips_unlocated_and_anonymous_untraced();
    display_formats_syntax_unknown_relation_invalid_and_unknown_kind();
    cases::run(SCRIPTED_CASES, Word::Refuses, fixtures::scripted);
    cases::run(CASES, Word::Refuses, subject);
}

#[test]
fn fails() {
    validate_reports_each_verdict();
    cases::run(SCRIPTED_CASES, Word::Fails, fixtures::scripted);
}
/// Verifies `AB` and `BA` ordering isolation on one shared service instance.
fn assert_ab_and_ba_order(root_a: &str, root_b: &str, checked_b: &CheckedQuery) {
    let refusal_a = CheckError::Invalid {
        span: fixtures::span(0, 5),
        message: RefusalMessage::from(String::from("refused A")),
    };

    for order in [["A", "B"], ["B", "A"]] {
        let log = CallLog::default();
        let check = CheckFake::by_root(
            Some(log.clone()),
            vec![
                RootAnswer::new(QueryText::from(root_a.to_owned()), Err(refusal_a.clone())),
                RootAnswer::new(QueryText::from(root_b.to_owned()), Ok(checked_b.clone())),
            ],
            vec![QuerySummary {
                relations: vec![RelationName::from(String::from("syntax-tree"))],
                operators: vec![OperatorName::Select],
            }],
            Attribution::Unlocated,
        );
        let judge = JudgeFake::scripted(
            Some(log.clone()),
            vec![Ok(JudgedQuery {
                steps: StepCount::from(3_u64),
                headings: Vec::new(),
            })],
        )
        .into_fake();
        let language =
            ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), Some(log.clone()));
        let service = crate::inbound::use_cases::validate::factory::new(
            check,
            judge,
            crate::domain::validation_languages::factory::new(language, NoopInstruments),
            NoopInstruments,
        );

        for tag in order {
            log.clear();
            if tag == "A" {
                let err = service
                    .validate(fixtures::plain_request(root_a))
                    .expect_err("request A is refused");
                assert_eq!(
                    err,
                    ValidateError::Refused {
                        error: RefusedQuery::from(refusal_a.clone()),
                    }
                );
                assert_eq!(
                    log.snapshot(),
                    [CallStep::Kinds, CallStep::Connections, CallStep::Check]
                );
            } else {
                let report = service
                    .validate(fixtures::plain_request(root_b))
                    .expect("request B succeeds");
                assert_eq!(report.steps, StepCount::from(3_u64));
                assert_eq!(
                    log.snapshot(),
                    [
                        CallStep::Kinds,
                        CallStep::Connections,
                        CallStep::Check,
                        CallStep::Judge,
                        CallStep::Summary,
                    ]
                );
            }
        }
    }
}

fn success_observations() {
    let checked = fixtures::checked_sample(SAMPLE_ROOT);
    let kinds = KindVocabularies(vec![KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(String::from("demo")),
        kinds: vec![KindWord::from(String::from("function_item"))],
        fields: Vec::new(),
        fixed: Vec::new(),
    }]);
    let scripted_check = CheckFake::scripted(
        None,
        vec![Ok(checked.clone())],
        vec![QuerySummary {
            relations: vec![RelationName::from(String::from("syntax-tree"))],
            operators: vec![OperatorName::Select],
        }],
        Attribution::Unlocated,
    );
    let asked = scripted_check.asked();
    let scripted_judge = JudgeFake::scripted(
        None,
        vec![Ok(JudgedQuery {
            steps: StepCount::from(4_u64),
            headings: Vec::new(),
        })],
    );
    let observed = scripted_judge.observed();
    let language = ScriptedLanguage::new(kinds.clone(), Vec::new(), None);
    let service = crate::inbound::use_cases::validate::factory::new(
        scripted_check.into_fake(),
        scripted_judge.into_fake(),
        crate::domain::validation_languages::factory::new(language, NoopInstruments),
        NoopInstruments,
    );

    let observation = BoundObservationInput {
        name: ObservationBindingName::from(String::from("obs")),
        columns: vec![ObservationColumn {
            name: ColumnName::from(String::from("file")),
            kind: CellKind::File,
        }],
        scope: StepScope::PerFile,
    };
    let explicit_schema = NamedRelationSchema {
        name: RelationName::from(String::from("declared")),
        columns: vec![ShapeColumn {
            name: ColumnName::from(String::from("site")),
            kind: CellKind::Span,
        }],
    };
    let report = service
        .validate(ValidateRequest {
            observations: vec![observation.clone()],
            text: fixtures::query_from(SAMPLE_ROOT),
            named: vec![explicit_schema.clone()],
            hosted: Vec::new(),
        })
        .expect("observed request succeeds");
    assert_eq!(report.steps, StepCount::from(4_u64));
    assert_eq!(
        report.relations,
        vec![RelationName::from(String::from("syntax-tree"))]
    );
    assert_eq!(report.operators, vec![OperatorName::Select]);

    let captured_requests = asked.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(captured_requests.len(), 1);
    assert_eq!(captured_requests[0].observations, vec![observation]);
    assert_eq!(captured_requests[0].named, vec![explicit_schema]);
    drop(captured_requests);

    let seen_judge = observed.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(seen_judge.len(), 1);
    assert_eq!(*seen_judge[0].checked(), checked);
    assert_eq!(*seen_judge[0].kinds(), kinds);
}

fn refusal_attribution() {
    let origin = fixtures::traced_origin();
    let traced_anon = QueryOrigin {
        source_id: QuerySourceId::from(QueryView::from(fixtures::anonymous_source_str())),
        span: origin.span,
        trace: origin.trace,
    };
    let input = fixtures::sample_input(
        Ok(fixtures::checked_sample(SAMPLE_ROOT)),
        Vec::new(),
        Attribution::Located(traced_anon.clone()),
        vec![Err(bogus_unknown_kind())],
    );
    let error = fixtures::scripted(input).expect_err("traced unknown kind is refused");
    assert!(matches!(
        &error,
        ValidateError::UnknownKind { span, origin: Attribution::Located(found), .. }
            if *span == traced_anon.span && *found == traced_anon
    ));
    let expected_suffix = format!(
        " in query source `{}` at byte {}",
        fixtures::anonymous_source_str(),
        usize::from(traced_anon.span.start)
    );
    assert_eq!(error.to_string().matches(&expected_suffix).count(), 1);
}

fn no_language_linked_asks_no_kind() {
    let kind_query = "let nodes = select id, kind from \"syntax-tree\" where kind = \"unlinked_kind_word\";\nemit nodes subject id key(id);";
    let log = CallLog::default();
    let check = CheckFake::in_memory_with_log(Some(log.clone()));
    let scripted_judge = JudgeFake::in_memory_with_log(Some(log.clone()));
    let observed = scripted_judge.observed();
    let language =
        ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), Some(log.clone()));
    let service = crate::inbound::use_cases::validate::factory::new(
        check,
        scripted_judge.into_fake(),
        crate::domain::validation_languages::factory::new(language, NoopInstruments),
        NoopInstruments,
    );

    let report = service
        .validate(fixtures::plain_request(kind_query))
        .expect("empty vocabularies accept a query comparing any syntax kind");
    assert!(u64::from(report.steps) > 0);
    assert_eq!(
        report.relations,
        vec![RelationName::from(String::from("syntax-tree"))]
    );
    assert_eq!(report.operators, vec![OperatorName::Select]);
    assert_eq!(
        log.snapshot(),
        [
            CallStep::Kinds,
            CallStep::Connections,
            CallStep::Check,
            CallStep::Judge,
            CallStep::Summary,
        ]
    );

    let seen = observed.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(seen.len(), 1);
    assert_eq!(seen[0].kinds().0, Vec::new());
    drop(seen);

    let real_validator = crate::factory::new(
        fake::real_check_service(),
        judge_fake::real_lower_service(),
        ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), None),
        NoopInstruments,
    );
    let real_report = real_validator
        .validate(fixtures::plain_request(kind_query))
        .expect("real adapters accept kind comparison when no language is linked");
    assert!(u64::from(real_report.steps) > 0);
}

fn each_collaborator_is_crossed_once_per_request() {
    let root_a = "let a = select id from \"syntax-tree\";\nemit a subject id key(id);";
    let root_b = "let b = select id, kind from \"syntax-tree\";\nemit b subject id key(id);";
    let checked_b = fixtures::checked_sample(root_b);
    assert_ab_and_ba_order(root_a, root_b, &checked_b);

    let log_unknown = CallLog::default();
    let check_unknown = CheckFake::scripted(
        Some(log_unknown.clone()),
        vec![Ok(checked_b.clone())],
        Vec::new(),
        Attribution::Unlocated,
    )
    .into_fake();
    let judge_unknown =
        JudgeFake::scripted(Some(log_unknown.clone()), vec![Err(bogus_unknown_kind())]).into_fake();
    let lang_unknown = ScriptedLanguage::new(
        KindVocabularies(Vec::new()),
        Vec::new(),
        Some(log_unknown.clone()),
    );
    let svc_unknown = crate::inbound::use_cases::validate::factory::new(
        check_unknown,
        judge_unknown,
        crate::domain::validation_languages::factory::new(lang_unknown, NoopInstruments),
        NoopInstruments,
    );
    let unknown_err = svc_unknown
        .validate(fixtures::plain_request(root_b))
        .expect_err("unknown kind refusal");
    assert!(matches!(unknown_err, ValidateError::UnknownKind { .. }));
    assert_eq!(
        log_unknown.snapshot(),
        [
            CallStep::Kinds,
            CallStep::Connections,
            CallStep::Check,
            CallStep::Judge,
            CallStep::Locate,
        ]
    );

    let log_other = CallLog::default();
    let check_other = CheckFake::scripted(
        Some(log_other.clone()),
        vec![Ok(checked_b)],
        Vec::new(),
        Attribution::Unlocated,
    )
    .into_fake();
    let judge_other =
        JudgeFake::scripted(Some(log_other.clone()), vec![Err(PlanError::MissingEmit)]).into_fake();
    let lang_other = ScriptedLanguage::new(
        KindVocabularies(Vec::new()),
        Vec::new(),
        Some(log_other.clone()),
    );
    let svc_other = crate::inbound::use_cases::validate::factory::new(
        check_other,
        judge_other,
        crate::domain::validation_languages::factory::new(lang_other, NoopInstruments),
        NoopInstruments,
    );
    let other_err = svc_other
        .validate(fixtures::plain_request(root_b))
        .expect_err("missing emit refusal");
    assert!(matches!(other_err, ValidateError::Uncompilable { .. }));
    assert_eq!(
        log_other.snapshot(),
        [
            CallStep::Kinds,
            CallStep::Connections,
            CallStep::Check,
            CallStep::Judge,
        ]
    );
}

fn front_refusal_skips_judge() {
    let log = CallLog::default();
    let refusal = CheckError::ObservationInputs {
        message: RefusalMessage::from(String::from("duplicate observation binding")),
    };
    let scripted_check = CheckFake::scripted(
        Some(log.clone()),
        vec![Err(refusal.clone())],
        Vec::new(),
        Attribution::Unlocated,
    );
    let located = scripted_check.located();
    let scripted_judge = JudgeFake::scripted(Some(log.clone()), Vec::new());
    let observed = scripted_judge.observed();
    let language =
        ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), Some(log.clone()));
    let service = crate::inbound::use_cases::validate::factory::new(
        scripted_check.into_fake(),
        scripted_judge.into_fake(),
        crate::domain::validation_languages::factory::new(language, NoopInstruments),
        NoopInstruments,
    );

    let err = service
        .validate(fixtures::plain_request(SAMPLE_ROOT))
        .expect_err("front refusal stops before judge");
    assert_eq!(
        err,
        ValidateError::Refused {
            error: RefusedQuery::from(refusal),
        }
    );
    assert_eq!(
        observed
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .len(),
        0
    );
    assert_eq!(
        *located.lock().unwrap_or_else(PoisonError::into_inner),
        Count::from(0_usize)
    );
    assert_eq!(
        log.snapshot(),
        [CallStep::Kinds, CallStep::Connections, CallStep::Check]
    );
}

fn judge_refusal_skips_summary() {
    let log = CallLog::default();
    let typed_refusal = CheckError::Invalid {
        span: fixtures::span(6, 14),
        message: RefusalMessage::from(String::from("incompatible join keys")),
    };
    let check = CheckFake::scripted(
        Some(log.clone()),
        vec![Ok(fixtures::checked_sample(SAMPLE_ROOT))],
        Vec::new(),
        Attribution::Unlocated,
    )
    .into_fake();
    let judge = JudgeFake::scripted(
        Some(log.clone()),
        vec![Err(PlanError::Refused(typed_refusal.clone()))],
    )
    .into_fake();
    let language =
        ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), Some(log.clone()));
    let service = crate::inbound::use_cases::validate::factory::new(
        check,
        judge,
        crate::domain::validation_languages::factory::new(language, NoopInstruments),
        NoopInstruments,
    );

    let err = service
        .validate(fixtures::plain_request(SAMPLE_ROOT))
        .expect_err("typed judge refusal skips summary");
    assert_eq!(
        err,
        ValidateError::Refused {
            error: RefusedQuery::from(typed_refusal),
        }
    );
    assert_eq!(
        log.snapshot(),
        [
            CallStep::Kinds,
            CallStep::Connections,
            CallStep::Check,
            CallStep::Judge,
        ]
    );
}

fn validate_reports_each_verdict() {
    let ok = fixtures::scripted(fixtures::input_valid_report()).expect("valid verdict");
    assert_eq!(ok.steps, StepCount::from(5_u64));
    assert_eq!(ok.relations.len(), 2);
    assert_eq!(ok.operators.len(), 2);

    let refused = fixtures::scripted(fixtures::input_check_refusal()).expect_err("refused verdict");
    assert!(matches!(refused, ValidateError::Refused { .. }));

    let uncompilable =
        fixtures::scripted(fixtures::input_missing_emit()).expect_err("uncompilable verdict");
    assert!(matches!(
        &uncompilable,
        ValidateError::Uncompilable { error } if error.span == whole_sample_span()
    ));

    let unknown =
        fixtures::scripted(fixtures::input_unknown_kind_named()).expect_err("unknown kind verdict");
    assert!(matches!(
        &unknown,
        ValidateError::UnknownKind {
            span: found_span,
            origin: Attribution::Located(_),
            ..
        } if *found_span == fixtures::span(15, 29)
    ));
}

fn validator_debug_hides_injected_collaborators() {
    let service = crate::inbound::use_cases::validate::factory::new(
        CheckFake::in_memory(),
        JudgeFake::in_memory(),
        crate::domain::validation_languages::factory::new(
            ScriptedLanguage::new(KindVocabularies(Vec::new()), Vec::new(), None),
            NoopInstruments,
        ),
        NoopInstruments,
    );
    let svc_debug = format!("{service:?}");
    assert_eq!(svc_debug, "ValidateUseCaseImpl { .. }");
    let report = service
        .validate(fixtures::plain_request(SAMPLE_ROOT))
        .expect("validator accepts sample query");
    assert!(u64::from(report.steps) > 0);
}

/// A fixture supplies the same declaration without a language connection.
struct FixedDeclarations;

impl ValidationLanguagesServicePort for FixedDeclarations {
    type Instruments = NoopInstruments;

    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }

    fn declarations(&self, mut explicit: NamedDeclarations) -> NamedDeclarations {
        let schema = service_test::named_schema("inventory", &[("file", CellKind::File)]);
        if !explicit.iter().any(|item| item.name == schema.name) {
            explicit.push(schema);
        }
        explicit
    }
}

fn validator_accepts_interchangeable_declaration_sources() {
    fn exercise(
        language: impl ValidationLanguagesServicePort<Instruments = NoopInstruments>,
    ) -> (ValidateReport, ValidateError) {
        let validator = crate::inbound::use_cases::validate::factory::new(
            crate::outbound::check::adapters::ryoql::factory::new(
                fake::real_check_run(),
                fake::real_check_summary(),
                fake::real_check_locate(),
                NoopInstruments,
            ),
            crate::outbound::judge::adapters::plan::factory::new(
                judge_fake::real_judge(),
                NoopInstruments,
            ),
            language,
            NoopInstruments,
        );
        let mut request = fixtures::plain_request(
            r#"let rows = select file from "inventory"; emit rows subject file key(file);"#,
        );
        let report = validator.validate(request.clone()).expect("linked column");
        assert_eq!(
            report.relations,
            vec![RelationName::from("inventory".to_owned())]
        );

        // An explicit schema shadows the linked one, so the same query must now fail.
        request.named.push(service_test::named_schema(
            "inventory",
            &[("replacement", CellKind::File)],
        ));
        let error = validator.validate(request).expect_err("shadowed column");
        assert!(matches!(error, ValidateError::Refused { .. }));
        (report, error)
    }

    static COLUMNS: LazyLock<[FileColumn; 1]> =
        LazyLock::new(|| [service_test::file_col("file", CellKind::File)]);
    static DECLARATIONS: LazyLock<[FileRelation; 1]> =
        LazyLock::new(|| [service_test::file_rel("inventory", &*COLUMNS)]);
    let linked = crate::domain::validation_languages::factory::new(
        ScriptedLanguage::new(
            KindVocabularies(Vec::new()),
            vec![connection_declaring("demo", &*DECLARATIONS)],
            None,
        ),
        NoopInstruments,
    );
    assert_eq!(exercise(linked), exercise(FixedDeclarations));
}

fn duplicate_named_declarations_resolve_first_match() {
    static FIRST_SHARED: LazyLock<[FileColumn; 2]> = LazyLock::new(|| {
        [
            service_test::file_col("file", CellKind::File),
            service_test::file_col("linked_col", CellKind::Symbol),
        ]
    });
    static FIRST_DUP: LazyLock<[FileColumn; 2]> = LazyLock::new(|| {
        [
            service_test::file_col("file", CellKind::File),
            service_test::file_col("alpha_only", CellKind::Node),
        ]
    });
    static FIRST_DECLS: LazyLock<[FileRelation; 2]> = LazyLock::new(|| {
        [
            service_test::file_rel("shared", &*FIRST_SHARED),
            service_test::file_rel("linked_dup", &*FIRST_DUP),
        ]
    });
    static SECOND_DUP: LazyLock<[FileColumn; 2]> = LazyLock::new(|| {
        [
            service_test::file_col("file", CellKind::File),
            service_test::file_col("beta_only", CellKind::Number),
        ]
    });
    static SECOND_DECLS: LazyLock<[FileRelation; 1]> =
        LazyLock::new(|| [service_test::file_rel("linked_dup", &*SECOND_DUP)]);

    let explicit_shared = service_test::named_schema(
        "shared",
        &[
            ("file", CellKind::File),
            ("explicit_only", CellKind::Number),
        ],
    );
    let validator = crate::inbound::use_cases::validate::factory::new(
        crate::outbound::check::adapters::ryoql::factory::new(
            fake::real_check_run(),
            fake::real_check_summary(),
            fake::real_check_locate(),
            NoopInstruments,
        ),
        crate::outbound::judge::adapters::plan::factory::new(
            judge_fake::real_judge(),
            NoopInstruments,
        ),
        crate::domain::validation_languages::factory::new(
            ScriptedLanguage::new(
                KindVocabularies(Vec::new()),
                vec![
                    connection_declaring("alpha", &*FIRST_DECLS),
                    connection_declaring("beta", &*SECOND_DECLS),
                ],
                None,
            ),
            NoopInstruments,
        ),
        NoopInstruments,
    );

    let explicit_wins = validator.validate(ValidateRequest {
        observations: Vec::new(),
        text: fixtures::query_from("let rows = select file, explicit_only from \"shared\";\nemit rows subject file key(file);"),
        hosted: Vec::new(),
        named: vec![explicit_shared.clone()],
    });
    let explicit_report = explicit_wins.expect("explicit wins over linked");
    assert!(
        !explicit_report.operators.is_empty(),
        "explicit-wins validated query must report operators"
    );

    let linked_shadowed = validator.validate(ValidateRequest {
        observations: Vec::new(),
        text: fixtures::query_from("let rows = select file, linked_col from \"shared\";\nemit rows subject file key(file);"),
        hosted: Vec::new(),
        named: vec![explicit_shared],
    });
    assert!(matches!(
        linked_shadowed,
        Err(ValidateError::Refused { .. })
    ));

    let earlier_linked_wins = validator.validate(fixtures::plain_request(
        "let rows = select file, alpha_only from \"linked_dup\";\nemit rows subject file key(file);",
    ));
    let earlier_report = earlier_linked_wins.expect("earlier linked wins");
    assert!(
        !earlier_report.operators.is_empty(),
        "earlier-linked-wins validated query must report operators"
    );

    let later_linked_shadowed = validator.validate(fixtures::plain_request(
        "let rows = select file, beta_only from \"linked_dup\";\nemit rows subject file key(file);",
    ));
    assert!(matches!(
        later_linked_shadowed,
        Err(ValidateError::Refused { .. })
    ));
}

fn multi_language_unknown_kind_lists_all_languages() {
    let vocab = |lang: &str, kind: &str| KindVocabulary {
        grammar: Vec::new(),
        roots: Vec::new(),
        language: LanguageName::from(lang.to_owned()),
        kinds: vec![KindWord::from(kind.to_owned())],
        fields: Vec::new(),
        fixed: Vec::new(),
    };
    let expected = KindVocabularies(vec![
        vocab("alpha", "alpha_def"),
        vocab("beta", "beta_item"),
        vocab("gamma", "gamma_decl"),
    ]);
    let resolver = crate::domain::validation_languages::factory::new(
        ScriptedLanguage::new(expected.clone(), Vec::new(), None),
        NoopInstruments,
    );
    assert_eq!(resolver.kind_vocabularies(), expected);
    let validator = crate::inbound::use_cases::validate::factory::new(
        crate::outbound::check::adapters::ryoql::factory::new(
            fake::real_check_run(),
            fake::real_check_summary(),
            fake::real_check_locate(),
            NoopInstruments,
        ),
        crate::outbound::judge::adapters::plan::factory::new(
            judge_fake::real_judge(),
            NoopInstruments,
        ),
        resolver,
        NoopInstruments,
    );
    let accepted = validator
        .validate(fixtures::plain_request(
            "let nodes = select id, kind from \"syntax-tree\" where kind = \"beta_item\";\nemit nodes subject id key(id);",
        ))
        .expect("kind known to one linked language passes");
    assert!(u64::from(accepted.steps) > 0);
    let err = validator
        .validate(fixtures::plain_request(
            "let nodes = select id, kind from \"syntax-tree\" where kind = \"bogus_kind\";\nemit nodes subject id key(id);",
        ))
        .expect_err("absent kind fails across all linked languages");
    assert_eq!(
        err.to_string(),
        "kind `bogus_kind` names no kind of alpha, beta, gamma"
    );
}

fn empty_root_is_rejected_and_zero_span_observation_refusal_is_preserved() {
    assert_eq!(
        RyoQlQuery::try_from(QueryView::from("")),
        Err(QueryBundleError::BlankQuery)
    );
    let input = fixtures::sample_input(
        Err(CheckError::ObservationInputs {
            message: RefusalMessage::from(String::from("empty observation schema")),
        }),
        Vec::new(),
        Attribution::Unlocated,
        Vec::new(),
    );
    let err =
        fixtures::scripted(input).expect_err("observation input refusal must preserve 0..0 span");
    assert_eq!(
        err,
        ValidateError::Refused {
            error: RefusedQuery::from(CheckError::ObservationInputs {
                message: RefusalMessage::from(String::from("empty observation schema")),
            }),
        }
    );
    if let ValidateError::Refused { error } = &err {
        assert_eq!(error.span, fixtures::span(0, 0));
    }
    assert_eq!(err.to_string(), "empty observation schema");
}

fn attributed_origin_skips_unlocated_and_anonymous_untraced() {
    assert!(AttributedOrigin::from(&Attribution::Unlocated).0.is_none());

    let anon = Attribution::Located(fixtures::located_origin(
        fixtures::anonymous_source_str(),
        2,
        6,
    ));
    assert!(AttributedOrigin::from(&anon).0.is_none());

    let named = Attribution::Located(fixtures::located_origin("rules/a.ryoql", 4, 9));
    assert!(AttributedOrigin::from(&named).0.is_some());
}

fn display_formats_syntax_unknown_relation_invalid_and_unknown_kind() {
    let syntax_unlocated = ValidateError::Refused {
        error: RefusedQuery::from(CheckError::Syntax {
            span: fixtures::span(4, 9),
            message: RefusalMessage::from(String::from("unexpected token")),
        }),
    };
    assert_eq!(syntax_unlocated.to_string(), "unexpected token at byte 4");

    let syntax_located = ValidateError::Refused {
        error: RefusedQuery::from(CheckError::Located {
            origin: fixtures::located_origin("rules/a.ryoql", 4, 9),
            error: Box::new(CheckError::Syntax {
                span: fixtures::span(4, 9),
                message: RefusalMessage::from(String::from("unexpected token")),
            }),
        }),
    };
    assert_eq!(
        syntax_located.to_string(),
        "unexpected token in query source `rules/a.ryoql` at byte 4"
    );

    let unknown_rel_unlocated = ValidateError::Refused {
        error: RefusedQuery::from(CheckError::UnknownRelation {
            name: RelationName::from(String::from("missing")),
            span: fixtures::span(10, 19),
        }),
    };
    assert_eq!(
        unknown_rel_unlocated.to_string(),
        "no relation named `missing`"
    );

    let unknown_rel_located = ValidateError::Refused {
        error: RefusedQuery::from(CheckError::Located {
            origin: fixtures::located_origin("rules/a.ryoql", 10, 19),
            error: Box::new(CheckError::UnknownRelation {
                name: RelationName::from(String::from("missing")),
                span: fixtures::span(10, 19),
            }),
        }),
    };
    assert_eq!(
        unknown_rel_located.to_string(),
        "no relation named `missing` in query source `rules/a.ryoql` at byte 10"
    );

    let mut named_refused = RefusedQuery::from(CheckError::Invalid {
        span: fixtures::span(4, 9),
        message: RefusalMessage::from(String::from("bad relation")),
    });
    named_refused.origin = Attribution::Located(fixtures::located_origin("rules/a.ryoql", 4, 9));
    assert_eq!(
        ValidateError::Refused {
            error: named_refused,
        }
        .to_string(),
        "bad relation in query source `rules/a.ryoql` at byte 4"
    );

    assert_eq!(
        ValidateError::UnknownKind {
            reason: RefusalMessage::from(String::from("unknown kind")),
            origin: Attribution::Unlocated,
            span: fixtures::span(0, 10),
        }
        .to_string(),
        "unknown kind"
    );
    assert_eq!(
        ValidateError::UnknownKind {
            reason: RefusalMessage::from(String::from("unknown kind")),
            origin: Attribution::Located(fixtures::located_origin(
                fixtures::anonymous_source_str(),
                2,
                6
            )),
            span: fixtures::span(0, 10),
        }
        .to_string(),
        "unknown kind"
    );
}

/// Events recorded by [`TestInstruments`].
#[derive(Clone, Debug, PartialEq, Eq)]
enum RecordedEvent {
    /// A measuring point was entered.
    Entered(PointName),
    /// A measuring point was left with its row counts.
    Left(PointName, Vec<MeasurementCount>),
    /// An outcome was recorded for a measuring point.
    Answered(PointName, OutcomeName),
}

/// Local recording measurement kit whose clones share one ordered event log.
#[derive(Clone, Default)]
struct TestInstruments(Arc<Mutex<Vec<RecordedEvent>>>);

impl TestInstruments {
    /// Returns a snapshot of all recorded events and clears the log.
    fn drain_events(&self) -> Vec<RecordedEvent> {
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        std::mem::take(&mut *guard)
    }
}

impl Instruments for TestInstruments {
    type Start = PointName;

    fn enter(&self, point: PointName) -> PointName {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(RecordedEvent::Entered(point));
        point
    }

    fn leave(&self, start: PointName, counts: &[MeasurementCount]) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(RecordedEvent::Left(start, counts.to_vec()));
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(RecordedEvent::Answered(point, outcome));
    }
}

/// Verify that all six inbound points survive uninstrumented outbound implementations.
fn record_custom_port_traces() {
    let kit = TestInstruments::default();
    let language = service_test::language_port(Languages::default(), kit.clone());
    let validator = super::factory::new(
        CheckFake::in_memory(),
        JudgeFake::scripted(
            None,
            vec![
                Ok(JudgedQuery {
                    steps: StepCount::from(2_u64),
                    headings: Vec::new(),
                }),
                Err(PlanError::UnknownKind(UnknownKind {
                    word: KindWord::from(String::from("function_item")),
                    languages: vec![LanguageName::from(String::from("demo"))],
                })),
            ],
        )
        .into_fake(),
        crate::domain::validation_languages::factory::new(language, kit.clone()),
        kit.clone(),
    );
    let ok_res = validator.validate(fixtures::plain_request(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ));
    assert_eq!(
        ok_res,
        Ok(ValidateReport {
            relations: vec![RelationName::from(String::from("syntax-tree"))],
            operators: vec![OperatorName::Select],
            steps: StepCount::from(2_u64)
        })
    );
    let ok_events = kit.drain_events();
    let validate = instrumentation::point_literal(b"validate.validate");
    let kinds = instrumentation::point_literal(b"validate.validate.kinds");
    let declarations = instrumentation::point_literal(b"validate.declarations");
    let check = instrumentation::point_literal(b"validate.validate.check");
    let judge = instrumentation::point_literal(b"validate.validate.judge");
    let summary = instrumentation::point_literal(b"validate.validate.summary");
    let valid = instrumentation::outcome_literal(b"valid");
    let locate = instrumentation::point_literal(b"validate.validate.locate");
    let unknown_kind = instrumentation::outcome_literal(b"unknown_kind");
    let expected_ok = [
        RecordedEvent::Entered(validate),
        RecordedEvent::Entered(kinds),
        RecordedEvent::Left(kinds, Vec::new()),
        RecordedEvent::Entered(declarations),
        RecordedEvent::Left(declarations, Vec::new()),
        RecordedEvent::Entered(check),
        RecordedEvent::Left(check, Vec::new()),
        RecordedEvent::Entered(judge),
        RecordedEvent::Left(judge, Vec::new()),
        RecordedEvent::Entered(summary),
        RecordedEvent::Left(summary, Vec::new()),
        RecordedEvent::Answered(validate, valid),
        RecordedEvent::Left(validate, Vec::new()),
    ];
    assert_eq!(
        ok_events.as_slice(),
        expected_ok.as_slice(),
        "custom uninstrumented ports must still emit all success points via the validator"
    );

    let unknown_res = validator.validate(fixtures::plain_request(
        "let nodes = select id, kind from \"syntax-tree\" where kind = \"function_item\";\nemit nodes subject id key(id);",
    ));
    assert!(
        matches!(unknown_res, Err(ValidateError::UnknownKind { .. })),
        "plain port unknown kind must return UnknownKind"
    );
    let unknown_events = kit.drain_events();
    let expected_unknown = [
        RecordedEvent::Entered(validate),
        RecordedEvent::Entered(kinds),
        RecordedEvent::Left(kinds, Vec::new()),
        RecordedEvent::Entered(declarations),
        RecordedEvent::Left(declarations, Vec::new()),
        RecordedEvent::Entered(check),
        RecordedEvent::Left(check, Vec::new()),
        RecordedEvent::Entered(judge),
        RecordedEvent::Left(judge, Vec::new()),
        RecordedEvent::Entered(locate),
        RecordedEvent::Left(locate, Vec::new()),
        RecordedEvent::Answered(validate, unknown_kind),
        RecordedEvent::Left(validate, Vec::new()),
    ];
    assert_eq!(
        unknown_events.as_slice(),
        expected_unknown.as_slice(),
        "custom uninstrumented ports must still emit locate via the validator"
    );
}

/// Check that the declaration span belongs to the injected resolver, including on refusal.
fn declaration_span_follows_the_resolver_recorder() {
    let root = Recorder::default();
    let detached = Recorder::default();
    let validate = |resolver_kit: Recorder| {
        let validator = super::factory::new(
            crate::outbound::check::adapters::ryoql::factory::new(
                fake::real_check_run(),
                fake::real_check_summary(),
                fake::real_check_locate(),
                NoopInstruments,
            ),
            JudgeFake::in_memory(),
            crate::domain::validation_languages::factory::new(
                service_test::language_port(Languages::default(), resolver_kit.clone()),
                resolver_kit,
            ),
            root.clone(),
        );
        assert!(matches!(
            validator.validate(fixtures::plain_request("let = ;")),
            Err(ValidateError::Refused { .. })
        ));
    };
    let calls = |kit: &Recorder, point: &str| {
        let snapshot = kit.snapshot().expect("all validation spans are balanced");
        let worker = snapshot
            .threads
            .get(&std::thread::current().id())
            .expect("current thread recorded");
        worker.points.get(point).map(|entry| entry.calls)
    };
    let request_point = "validate.validate";
    let declaration_point = "validate.declarations";
    validate(root.clone());
    assert_eq!(calls(&root, request_point), Some(1));
    assert_eq!(calls(&root, declaration_point), Some(1));
    // Disconnect only the resolver. Validation still runs, but its second declaration
    // must be absent from the root and attributable to the other recorder.
    validate(detached.clone());
    assert_eq!(calls(&root, request_point), Some(2));
    assert_eq!(calls(&root, declaration_point), Some(1));
    assert_eq!(calls(&detached, declaration_point), Some(1));
    assert_eq!(calls(&detached, request_point), None);
}
