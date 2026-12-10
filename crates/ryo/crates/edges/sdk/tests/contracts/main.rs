//! End-to-end integration tests for `idiomatic-sh-ryo-sdk` (`ryo::query::*`).

mod fixtures;

use core::num::NonZeroUsize;
use fixtures::{
    CountingScheduler, DemoWalk, RecordingInstruments, demo_registrations, glob_of, root_path,
};
use ryo::query::cache::KeptRun as _;
use ryo::query::{
    Cell, ClosedInventory, Corpus, CorpusListing, FilePath, GivenProjectInventory, InstrumentsOff,
    LanguageRegistrations, Line, LineColumn, Linter, MemoryBudget, MemoryBytes, NamedQuery,
    OperatorName, Place, ProjectAuthorityInputs, ProjectSearchScope, QueryApplicability,
    QueryBundleError, QueryError, QueryRequest, QueryText, RefusedKind, RepositorySource, RowLimit,
    RowsError, RuleId, RunRequest, RyoQlQuery, SkipReason, Skipped, Slot, SourceLanguage,
    ValidateError, ValidateRequest, WorkerCount, WorkerPool, Workers, WrittenText, cache,
    operator_word, report, run, validate,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;
use std::sync::atomic::Ordering;

/// Builds a `RyoQlQuery` from raw source text.
fn query_of(text: &str) -> Result<RyoQlQuery, QueryBundleError> {
    RyoQlQuery::try_from(QueryText::from(String::from(text)))
}

/// Builds a `RuleId` from raw text.
fn rule_id(text: &str) -> Result<RuleId, String> {
    RuleId::try_from(WrittenText::from(String::from(text))).map_err(|err| err.to_string())
}

/// Builds a single-rule `QueryRequest` walking `root`.
fn walked_request(root: &Path, id: RuleId, query: RyoQlQuery) -> QueryRequest {
    let mut rules = BTreeMap::new();
    let _old = rules.insert(
        id,
        NamedQuery {
            query,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );
    QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: root.to_path_buf(),
        project_search_scope: ProjectSearchScope::default(),
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    }
}

/// Query selecting every `function` row emitted by `DemoWalk`.
const FUNCTION_QUERY: &str =
    "let f = select name, file, span from \"function\";\nemit f subject \"file\" key(\"span\");";

/// Query selecting every walked `filesystem.file` path.
const FILES_QUERY: &str =
    "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");";

#[test]
fn a_violation_is_reported_with_its_file_and_its_place() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("sample.demo"), "intro\n  fn_bad  other\n").expect("write demo");

    let linter = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo registrations"),
        WorkerPool::current_thread(InstrumentsOff),
        cache::off(),
    );
    let id = rule_id("no-fn-bad").expect("rule id");
    let query = query_of(FUNCTION_QUERY).expect("query");
    let answers = linter.lint(vec![walked_request(dir.path(), id.clone(), query)]);
    assert_eq!(answers.len(), 1_usize);
    let report = answers[0].as_ref().expect("lint succeeds");
    assert_eq!(report.rows.len(), 1_usize);
    let row = &report.rows[0];
    assert_eq!(row.rule, id);
    assert_eq!(
        row.subject,
        Slot::Value(Cell::File(FilePath::from(String::from("sample.demo"))))
    );
    assert_eq!(
        row.place,
        Place::At {
            line: Line::from(2_u32),
            column: LineColumn::from(3_u32),
        }
    );
}

#[test]
fn multi_worker_rayon_pool_matches_single_worker_and_default_pools() {
    let dir = tempfile::tempdir().expect("tempdir");
    for idx in 0_usize..8_usize {
        fs::write(
            dir.path().join(format!("mod_{idx}.demo")),
            format!("fn_alpha_{idx}\nfn_beta_{idx}\n"),
        )
        .expect("write demo file");
    }

    let one = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::from(Workers(NonZeroUsize::new(1_usize).expect("non-zero"))),
        cache::off(),
    );
    let four = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::from(Workers(NonZeroUsize::new(4_usize).expect("non-zero"))),
        cache::off(),
    );
    let default_pool = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::try_default(InstrumentsOff).expect("default rayon pool"),
        cache::off(),
    );

    let req = walked_request(
        dir.path(),
        rule_id("all-fn").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    let report_one = one.lint(vec![req.clone()])[0]
        .as_ref()
        .expect("1-worker report")
        .clone();
    let report_four = four.lint(vec![req.clone()])[0]
        .as_ref()
        .expect("4-worker report")
        .clone();
    let report_default = default_pool.lint(vec![req])[0]
        .as_ref()
        .expect("default-pool report")
        .clone();

    assert_eq!(report_one.rows.len(), 16_usize);
    assert_eq!(report_one.rows, report_four.rows);
    assert_eq!(report_one.rows, report_default.rows);
}

#[test]
fn worker_pool_over_executes_scan_jobs_on_caller_scheduler() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.demo"), "fn_one").expect("write a");
    fs::write(dir.path().join("b.demo"), "fn_two").expect("write b");

    let scheduler = CountingScheduler::default();
    let pool = WorkerPool::over(scheduler.clone(), WorkerCount::from(2_u32));
    let linter = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo"),
        pool,
        cache::off(),
    );

    let mut req = walked_request(
        dir.path(),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    if let Some(rule) = req.rules.values_mut().next() {
        rule.include.push(glob_of("**/*.demo").expect("valid glob"));
    }
    let answers = linter.lint(vec![req]);
    let report = answers[0].as_ref().expect("lint succeeds");
    assert_eq!(report.rows.len(), 2_usize);
    assert!(scheduler.owner_calls.load(Ordering::Relaxed) >= 1_usize);
    assert!(scheduler.jobs.load(Ordering::Relaxed) >= 1_usize);
}

#[test]
fn cache_at_replays_warm_run_before_drop_and_skips_store_dir_beneath_root() {
    let dir = tempfile::tempdir().expect("tempdir");
    let store_dir = dir.path().join(".ryo-cache");
    fs::create_dir_all(&store_dir).expect("create cache dir");
    fs::write(dir.path().join("real.demo"), "fn_real").expect("write real");
    fs::write(store_dir.join("inside_cache.demo"), "fn_hidden").expect("write hidden");

    let mut req = walked_request(
        dir.path(),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    if let Some(rule) = req.rules.values_mut().next() {
        rule.include.push(glob_of("**/*.demo").expect("valid glob"));
    }

    let first = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        cache::at(store_dir.clone()),
    );
    let cold = first.lint(vec![req.clone()])[0]
        .as_ref()
        .expect("cold lint")
        .clone();
    assert_eq!(cold.rows.len(), 1_usize);
    assert_eq!(
        cold.rows[0].subject,
        Slot::Value(Cell::File(FilePath::from(String::from("real.demo"))))
    );

    // Publication finished synchronously before `lint` returned: a second linter sees the warm
    // store while `first` is still alive.
    let second = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        cache::at(store_dir),
    );
    let warm = second.lint(vec![req.clone()])[0]
        .as_ref()
        .expect("warm lint")
        .clone();
    assert_eq!(warm.rows, cold.rows);
    drop(first);

    // With `cache::off()`, nothing skips `.ryo-cache`, so both files are listed and scanned.
    let uncached = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        cache::off(),
    );
    let all = uncached.lint(vec![req])[0]
        .as_ref()
        .expect("uncached lint")
        .clone();
    assert_eq!(all.rows.len(), 2_usize);
}

#[test]
fn cache_memory_reuses_and_multi_root_batch_preserves_request_order() {
    let repo_a = tempfile::tempdir().expect("repo_a");
    let repo_b = tempfile::tempdir().expect("repo_b");
    fs::write(repo_a.path().join("only_a.demo"), "fn_a").expect("write a");
    fs::write(repo_b.path().join("only_b1.demo"), "fn_b1").expect("write b1");
    fs::write(repo_b.path().join("only_b2.demo"), "fn_b2").expect("write b2");

    let linter = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        cache::memory(),
    );
    let id = rule_id("fns").expect("rule id");
    let query = query_of(FUNCTION_QUERY).expect("query");
    let batch = vec![
        walked_request(repo_a.path(), id.clone(), query.clone()),
        walked_request(repo_b.path(), id, query),
    ];
    let first = linter.lint(batch.clone());
    let second = linter.lint(batch);

    assert_eq!(first.len(), 2_usize);
    assert_eq!(first[0].as_ref().expect("repo_a").rows.len(), 1_usize);
    assert_eq!(first[1].as_ref().expect("repo_b").rows.len(), 2_usize);
    assert_eq!(
        first[0].as_ref().expect("repo_a").rows,
        second[0].as_ref().expect("repo_a repeat").rows
    );
    assert_eq!(
        first[1].as_ref().expect("repo_b").rows,
        second[1].as_ref().expect("repo_b repeat").rows
    );
}

#[test]
fn distinct_native_cache_directories_and_configuration_identities_stay_isolated() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("code.demo"), "plain fn_one").expect("write code");
    let store_a = dir.path().join("store-a");
    let store_b = dir.path().join("store-b");
    let root = root_path(dir.path());

    let cache_a = cache::at(store_a);
    let cache_b = cache::at(store_b);
    assert_eq!(
        cache_a.skipped(&root).0,
        vec![FilePath::from(String::from("./store-a"))]
    );
    assert_eq!(
        cache_b.skipped(&root).0,
        vec![FilePath::from(String::from("./store-b"))]
    );

    let shared_store = dir.path().join("shared-cache");
    let linter_v1 = Linter::new(
        demo_registrations(DemoWalk {
            config: b"demo-v1",
            include_plain: false,
        })
        .expect("demo v1"),
        WorkerPool::current_thread(InstrumentsOff),
        cache::at(shared_store.clone()),
    );
    let linter_v2 = Linter::new(
        demo_registrations(DemoWalk {
            config: b"demo-v2",
            include_plain: true,
        })
        .expect("demo v2"),
        WorkerPool::current_thread(InstrumentsOff),
        cache::at(shared_store),
    );
    let mut req = walked_request(
        dir.path(),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    if let Some(rule) = req.rules.values_mut().next() {
        rule.include.push(glob_of("**/*.demo").expect("valid glob"));
    }
    let report_v1 = linter_v1.lint(vec![req.clone()])[0]
        .as_ref()
        .expect("v1 report")
        .clone();
    let report_v2 = linter_v2.lint(vec![req])[0]
        .as_ref()
        .expect("v2 report")
        .clone();
    assert_eq!(report_v1.rows.len(), 1_usize);
    assert_eq!(report_v2.rows.len(), 2_usize);
}

#[test]
fn report_adapters_record_live_session_lines_and_node_counters() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("one.demo"), "fn_one").expect("write one");

    let kit = RecordingInstruments::default();
    let session = report::check_session_line_with(kit.clone());
    let linter = Linter::instrumented(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(kit.clone()),
        cache::memory_with(kit.clone()),
        kit,
        session.clone(),
    );
    let mut req = walked_request(
        dir.path(),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    if let Some(rule) = req.rules.values_mut().next() {
        rule.include.push(glob_of("**/*.demo").expect("valid glob"));
    }
    let answers = linter.lint(vec![req.clone()]);
    let _report = answers[0].as_ref().expect("instrumented lint succeeds");

    let mut rendered = Vec::new();
    session.write(&mut rendered).expect("write session lines");
    let text = String::from_utf8(rendered).expect("utf8");
    assert!(text.contains("CHECK_SESSION live"));
    assert!(text.contains("calls=1"));
    assert!(text.contains("requests=1"));

    let events_linter = Linter::instrumented(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        cache::off(),
        InstrumentsOff,
        report::node_counters_event(),
    );
    let _events_report = events_linter.lint(vec![req])[0]
        .as_ref()
        .expect("node_counters_event lint succeeds");
}

#[test]
fn refused_rule_in_linter_is_attributed_with_validate_span() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("one.demo"), "fn_one").expect("write one");

    let linter = Linter::new(
        demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        cache::off(),
    );
    let bad_query =
        "let x = select id from \"unknown-relation\";\nemit x subject \"id\" key(\"id\");";
    let id = rule_id("bad-rule").expect("rule id");
    let answers = linter.lint(vec![walked_request(
        dir.path(),
        id.clone(),
        query_of(bad_query).expect("non-blank"),
    )]);
    assert_eq!(answers.len(), 1_usize);
    match &answers[0] {
        Err(QueryError::Rule { id: got_id, error }) => {
            assert_eq!(*got_id, id);
            assert_eq!(error.kind, RefusedKind::UnknownRelation);
        }
        other => panic!("expected QueryError::Rule, got {other:?}"),
    }
}

#[test]
fn query_run_executes_over_demo_language_truncates_by_limit_and_enforces_budget() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.demo"), "fn_first fn_second").expect("write a");

    let pool = WorkerPool::current_thread(InstrumentsOff);
    let table = run(
        demo_registrations::<InstrumentsOff>(DemoWalk::default()).expect("demo"),
        &pool,
        MemoryBudget::Unbounded,
        RunRequest {
            root: dir.path().to_path_buf(),
            queries: vec![query_of(FUNCTION_QUERY).expect("query")],
            limit: RowLimit::from(1_usize),
        },
    )
    .expect("query::run succeeds");

    let cols: Vec<&str> = table.columns.iter().map(AsRef::as_ref).collect();
    assert_eq!(cols, vec!["name", "file", "span", "line", "column"]);
    assert_eq!(usize::from(table.total), 2_usize);
    assert_eq!(table.rows.len(), 1_usize);

    let budget_err = run(
        demo_registrations::<InstrumentsOff>(DemoWalk::default()).expect("demo"),
        &pool,
        MemoryBudget::Bytes(MemoryBytes::from(1_u64)),
        RunRequest {
            root: dir.path().to_path_buf(),
            queries: vec![query_of(FILES_QUERY).expect("query")],
            limit: RowLimit::default(),
        },
    )
    .expect_err("1-byte budget must be refused");
    assert!(matches!(budget_err, RowsError::MemoryBudgetExceeded { .. }));
}

#[test]
fn validate_accepts_operator_examples_and_refuses_invalid_queries() {
    let languages = demo_registrations::<InstrumentsOff>(DemoWalk::default()).expect("demo");
    let examples = [
        "let s = select id, file, span from \"syntax-tree\";\nemit s subject \"file\" key(\"span\");",
        "let s = select id, file, span from \"syntax-tree\";\nlet p = project(from=s, columns=[\"file\", \"span\"]);\nemit p subject \"file\" key(\"span\");",
        "let a = select id, file, span from \"syntax-tree\";\nlet b = select id, file from \"syntax-tree\";\nlet j = select a.\"file\" as \"file\", a.\"span\" as \"span\" from a as a join b as b on a.\"id\" = b.\"id\";\nemit j subject \"file\" key(\"span\");",
        "let a = select id, file, span from \"syntax-tree\";\nlet b = select id from \"function\";\nlet c = antijoin(left=a, right=b, left-on=[\"id\"], right-on=[\"id\"]);\nemit c subject \"file\" key(\"span\");",
        "let a = select file, span from \"syntax-tree\";\nlet b = select file, span from \"function\";\nlet u = union(left=a, right=b);\nemit u subject \"file\" key(\"span\");",
        "let a = select file, span from \"syntax-tree\";\nlet e = extend(from=a, values={\"tag\": \"hit\"});\nemit e subject \"file\" key(\"span\");",
        "let a = select path from \"filesystem.file\";\nlet b = project(from=a, columns=[\"path\"]);\nemit b subject \"path\" key(\"path\");",
        "let a = select path from \"filesystem.file\";\nlet c = capture(from=a, path=\"path\", pattern=\"{*dir}/{name}.demo\", captures=[\"dir\", \"name\"]);\nemit c subject \"path\" key(\"path\");",
        "let a = select id, file, span from \"syntax-tree\" where kind = \"root\";\nlet b = select id from \"syntax-tree\" where kind = \"function\";\nlet ax = axis(from=a, relation=\"syntax-child\", direction=descendant, domain=b);\nemit ax subject \"file\" key(\"span\");",
        "let edges = select parent, child from \"syntax-child\";\nlet reach = closure(edges=edges, source=\"parent\", destination=\"child\");\nlet nodes = select id, file, span from \"syntax-tree\";\nlet hit = select r.\"file\" as \"file\", r.\"span\" as \"span\" from reach as l join nodes as r on l.\"parent\" = r.\"id\";\nemit hit subject \"file\" key(\"span\");",
        "let a = select file, span from \"syntax-tree\";\nlet b = span-bounds(from=a, span=\"span\", start-output=\"lo\", end-output=\"hi\");\nemit b subject \"file\" key(\"span\");",
        "let a = select file, span from \"syntax-tree\";\nlet m = source-matches(from=a, span=\"span\", pattern=\"fn_\", output=\"hit\");\nemit m subject \"file\" key(\"span\");",
        "let a = select file, id from \"function\";\nlet g = group-count(from=a, keys=[\"file\"], count=\"n\");\nemit g subject \"file\" key(\"file\");",
        "let a = select path from \"filesystem.file\" where glob_any(path, \"*.demo\");\nemit a subject \"path\" key(\"path\");",
        FUNCTION_QUERY,
        FILES_QUERY,
        "let a = select file, span from \"syntax-tree\";\nlet b = span-bounds(from=a, span=\"span\", start-output=\"lo\", end-output=\"hi\");\nlet big = select file, span from b where hi > lo;\nemit big subject \"file\" key(\"span\");",
    ];
    assert_eq!(examples.len(), 17_usize);

    for (idx, text) in examples.iter().enumerate() {
        let report = validate(
            &languages,
            ValidateRequest {
                text: query_of(text).expect("non-blank example"),
                hosted: Vec::new(),
                observations: Vec::new(),
                named: Vec::new(),
            },
        )
        .unwrap_or_else(|err| panic!("example {idx} failed validation: {err:?}"));
        assert!(u64::from(report.steps) >= 1_u64);
    }

    let syn_err = validate(
        &languages,
        ValidateRequest {
            text: query_of("let = ;").expect("non-blank"),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        },
    )
    .expect_err("syntax error");
    assert!(matches!(
        syn_err,
        ValidateError::Refused { error } if error.kind == RefusedKind::Syntax
    ));

    let kind_err = validate(
        &languages,
        ValidateRequest {
            text: query_of(
                "let bad = select id, file, span from \"syntax-tree\" where kind = \"nonexistent-kind\";\nemit bad subject \"file\" key(\"span\");",
            )
            .expect("non-blank"),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        },
    )
    .expect_err("unknown kind");
    assert!(matches!(kind_err, ValidateError::UnknownKind { .. }));

    assert_eq!(<&str>::from(operator_word(OperatorName::Select)), "select");
    assert_eq!(<&str>::from(operator_word(OperatorName::Union)), "union");
    assert_eq!(
        <&str>::from(operator_word(OperatorName::Antijoin)),
        "antijoin"
    );
}

#[test]
fn pass_rule_policies() {
    let query = query_of(FILES_QUERY).expect("query");
    for applicability in [
        QueryApplicability::Always,
        QueryApplicability::AcceptedSyntax,
    ] {
        let rule = NamedQuery {
            observations: Vec::new(),
            query: query.clone(),
            applicability,
            parameters: BTreeMap::new(),
            include: vec![glob_of("**/*.demo").expect("valid glob")],
            exclude: Vec::new(),
        };
        assert_eq!(rule.applicability, applicability);
    }
    assert_eq!(QueryApplicability::default(), QueryApplicability::Always);
    let skipped = Skipped {
        rule: rule_id("rule").expect("rule id"),
        path: FilePath::from(String::from("bad.demo")),
        reason: SkipReason::SyntaxError,
    };
    assert_eq!(skipped.reason, SkipReason::SyntaxError);
    let _empty = LanguageRegistrations::<InstrumentsOff>::default();
}
