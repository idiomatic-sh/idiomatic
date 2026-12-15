//! Unit tests for syntax kind vocabulary validation (`domain/plan/tests.tsv` `kind_check` rows).

use crate::cases::{check_query, sample_kinds};
use crate::lower::errors::PlanError;
use crate::lower::interface::LowerServicePort as _;
use crate::lower::service_test::lower_fixture::{lower_service, single_pack};
use crate::lower::types::LowerRequest;
use ryo_relations::description::types::KindVocabularies;

#[test]
fn kind_check_accepts_and_refuses_exact_and_pattern_queries() {
    let service = lower_service();
    let kinds = sample_kinds();

    // Exact equality, inequality, membership, and pattern functions that match at least one kind.
    let accepted_queries = [
        "let n = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nemit n subject \"file\" key(\"span\");",
        "let n = select id, file, span from \"syntax-tree\" where kind = \"beta-row\";\nemit n subject \"file\" key(\"span\");",
        "let n = select id, file, span from \"syntax-tree\" where kind != \"alpha-item\";\nemit n subject \"file\" key(\"span\");",
        "let n = select id, file, span from \"syntax-tree\" where kind in [\"alpha-root\", \"beta-root\"];\nemit n subject \"file\" key(\"span\");",
        "let n = select id, file, span from \"syntax-tree\" where kind not in [\"alpha-item\", \"beta-row\"];\nemit n subject \"file\" key(\"span\");",
        "let n = select id, file, span from \"syntax-tree\" where starts_with(kind, \"alpha-\");\nemit n subject \"file\" key(\"span\");",
        "let n = select id, file, span from \"syntax-tree\" where ends_with(kind, \"-call\");\nemit n subject \"file\" key(\"span\");",
        "let n = select id, file, span from \"syntax-tree\" where glob_any(kind, \"*-root\");\nemit n subject \"file\" key(\"span\");",
        "let n = select id, file, span from \"syntax-tree\" where matches(kind, \"^(alpha|beta)-item$\");\nemit n subject \"file\" key(\"span\");",
        "let n = select id, file, span from \"syntax-tree\" where \"alpha-root\" = kind;\nemit n subject \"file\" key(\"span\");",
        // Non-Nodes relation with a `kind` column is skipped by kind check.
        "let d = select name, file, span from \"defines\" where kind = \"function\";\nemit d subject \"file\" key(\"span\");",
    ];
    for (idx, query) in accepted_queries.iter().enumerate() {
        let pack = single_pack(&format!("ok-{idx}"), query);
        let plan = service.lower(LowerRequest {
            packs: &[pack],
            hosted: &[],
            declared: &[],
            kinds: &kinds,
        });
        assert!(
            plan.unplanned.is_empty(),
            "expected accepted query #{idx} to lower cleanly, got {:?}",
            plan.unplanned
        );
        let checked = check_query(query);
        let judged = service.judge(&checked, &kinds).unwrap_or_else(|err| {
            panic!("expected accepted query #{idx} to judge cleanly: {err:?}")
        });
        assert!(
            !judged.headings.is_empty(),
            "accepted query #{idx} must emit at least one heading"
        );
    }

    // Refused exact, membership, and pattern words naming no kind of alpha, beta.
    let refused_cases = [
        (
            "let n = select id, file, span from \"syntax-tree\" where kind = \"gamma-declaration\";\nemit n subject \"file\" key(\"span\");",
            "kind `gamma-declaration` names no kind of alpha, beta",
        ),
        (
            "let n = select id, file, span from \"syntax-tree\" where kind != \"gamma-declaration\";\nemit n subject \"file\" key(\"span\");",
            "kind `gamma-declaration` names no kind of alpha, beta",
        ),
        (
            "let n = select id, file, span from \"syntax-tree\" where kind in [\"alpha-root\", \"gamma-item\"];\nemit n subject \"file\" key(\"span\");",
            "kind `gamma-item` names no kind of alpha, beta",
        ),
        (
            "let n = select id, file, span from \"syntax-tree\" where kind not in [\"gamma-only\"];\nemit n subject \"file\" key(\"span\");",
            "kind `gamma-only` names no kind of alpha, beta",
        ),
        (
            "let n = select id, file, span from \"syntax-tree\" where starts_with(kind, \"gamma-\");\nemit n subject \"file\" key(\"span\");",
            "kind `gamma-` names no kind of alpha, beta",
        ),
        (
            "let n = select id, file, span from \"syntax-tree\" where ends_with(kind, \"-missing\");\nemit n subject \"file\" key(\"span\");",
            "kind `-missing` names no kind of alpha, beta",
        ),
        (
            "let n = select id, file, span from \"syntax-tree\" where glob_any(kind, \"gamma*\");\nemit n subject \"file\" key(\"span\");",
            "kind `gamma*` names no kind of alpha, beta",
        ),
        (
            "let n = select id, file, span from \"syntax-tree\" where matches(kind, \"^gamma$\");\nemit n subject \"file\" key(\"span\");",
            "kind `^gamma$` names no kind of alpha, beta",
        ),
        (
            "let n = select id, file, span from \"syntax-tree\" where \"gamma-rhs\" = kind;\nemit n subject \"file\" key(\"span\");",
            "kind `gamma-rhs` names no kind of alpha, beta",
        ),
    ];
    for (query, expected_display) in refused_cases {
        let pack = single_pack("bad-kind", query);
        let plan = service.lower(LowerRequest {
            packs: &[pack],
            hosted: &[],
            declared: &[],
            kinds: &kinds,
        });
        assert_eq!(plan.unplanned.len(), 1);
        assert!(matches!(
            plan.unplanned[0].reason,
            PlanError::UnknownKind(_)
        ));
        assert_eq!(plan.unplanned[0].reason.to_string(), expected_display);

        let checked = check_query(query);
        let err = service
            .judge(&checked, &kinds)
            .expect_err("unknown kind must be refused by judge");
        assert!(matches!(err, PlanError::UnknownKind(_)));
        assert_eq!(err.to_string(), expected_display);
    }

    // Empty vocabularies: lower rejects asked word, judge skips kind checking.
    assert_empty_vocab_behaviour(&service);
}

fn assert_empty_vocab_behaviour(service: &impl crate::lower::interface::LowerServicePort) {
    let empty_kinds = KindVocabularies(Vec::new());
    let empty_query = "let n = select id, file, span from \"syntax-tree\" where kind = \"alpha-root\";\nemit n subject \"file\" key(\"span\");";
    let pack = single_pack("empty-vocab", empty_query);
    let plan = service.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &empty_kinds,
    });
    assert_eq!(plan.unplanned.len(), 1);
    assert!(matches!(
        plan.unplanned[0].reason,
        PlanError::UnknownKind(_)
    ));

    let checked = check_query(empty_query);
    drop(
        service
            .judge(&checked, &empty_kinds)
            .expect("empty vocab skips kind check in judge"),
    );
}

#[test]
fn kind_check_reports_the_first_unrecognized_word_with_one_balanced_entry() {
    use crate::cases::{TestEventLog, count_enters, count_leaves};
    use crate::lower::service_test::lower_fixture::recording_lower_service;
    let log = TestEventLog::default();
    let planner = recording_lower_service(&log);
    let pack = single_pack(
        "missing",
        "let nodes = select id,file,span from \"syntax-tree\" where kind in [\"alpha-root\",\"missing-first\",\"missing-second\"];\nemit nodes subject \"file\" key(\"id\");",
    );
    let plan = planner.lower(LowerRequest {
        packs: &[pack],
        hosted: &[],
        declared: &[],
        kinds: &sample_kinds(),
    });
    let [refused] = plan.unplanned.as_slice() else {
        panic!("expected one kind refusal")
    };
    let PlanError::UnknownKind(unknown) = &refused.reason else {
        panic!("unexpected refusal")
    };
    assert_eq!(unknown.word.as_ref(), "missing-first");
    assert_eq!(unknown.languages.len(), 2);
    let events = log.events();
    assert_eq!(count_enters(&events, "plan.kind_check"), 1);
    assert_eq!(count_leaves(&events, "plan.kind_check"), 1);
    assert_eq!(count_enters(&events, "plan.partition"), 0);
}
