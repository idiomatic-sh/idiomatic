//! Unit and regression tests for `QueryUseCaseImpl` and `MultiFileQueryUseCaseImpl`.

use super::errors::QueryError;
use super::fixtures::contract::{self, CASES};
use super::fixtures::{self, MockSyntaxProvider};
use super::interface::QueryUseCase as _;
use super::multi_file::{
    ComparisonCompleteness, MultiFileError, MultiFileQueryUseCase, MultiFileRequest,
    RejectedFilePolicy, count_lines,
};
use super::sealed::{ColumnNullability, ExpectedHostedColumn, ExpectedHostedSchema};
use super::types::{
    BatchBytes, BatchCache, BatchPath, DiagnosticStage, ExecutionWorkers, FileIndex,
    ProfileRecording, QueryReport, QueryRequest, RecordedProfile, SourceFile,
};
use crate::cases::{self, Case, CaseName, Expect, Word};
use instrumentation::Off;
use ryo_language::connection::errors::WalkError;
use ryo_language::{ByteSpan, Offset};
use ryo_operators::compare::schema::{CompareCell, CompareRow, RelationTable};
use ryo_plan::compare_plan::types::{CompareCellType, RelationColumnSchema, RelationSchema};
use ryo_ryoql::query_tokens::types::WordText;
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Failure rows verifying dependency walk-error propagation.
const FAIL_CASES: &[Case<QueryRequest, QueryReport, QueryError>] = &[Case {
    name: CaseName("fails_when_engine_reports_library_error"),
    word: Word::Fails,
    input: fixtures::quiet_request,
    expect: Expect::Error(walk_library_error),
}];

/// Expected error when the execution engine fails with a parser library error.
fn walk_library_error() -> QueryError {
    QueryError::Walk(WalkError::Library)
}

/// Run one batch query request through the composed workflow and shared contract checker.
fn subject(request: QueryRequest) -> Result<QueryReport, QueryError> {
    let mut operation = crate::factory::new(fixtures::stub_sealed_query(), Off);
    contract::check(&mut operation, request)
}

/// Run one batch query request against a failing language provider.
fn failing_subject(request: QueryRequest) -> Result<QueryReport, QueryError> {
    let mut operation = super::factory::new(fixtures::failing_sealed_query(), Off);
    contract::check(&mut operation, request)
}

#[test]
fn succeeds() {
    cases::run(CASES, Word::Succeeds, subject);
}

#[test]
fn refuses() {
    cases::run(CASES, Word::Refuses, subject);
    let empty = subject(fixtures::empty_request());
    assert!(
        matches!(empty, Err(QueryError::EmptyFiles)),
        "empty batch must fail with EmptyFiles"
    );
}

#[test]
fn fails() {
    cases::run(FAIL_CASES, Word::Fails, failing_subject);
    let failed = failing_subject(fixtures::quiet_request());
    assert!(
        matches!(failed, Err(QueryError::Walk(WalkError::Library))),
        "failing engine must propagate WalkError::Library"
    );
}

/// Build a 20-file mixed large/small/empty test batch with an optional edited file index.
fn make_mixed_files(edited: Option<usize>) -> Vec<SourceFile> {
    (0_usize..20_usize)
        .map(|idx| {
            let mut body = if idx % 5_usize == 0_usize {
                let mut big = format!("fn big_{idx} {{ ");
                big.push_str(&"x".repeat(40_000_usize));
                big.push_str(" }");
                big.into_bytes()
            } else if idx % 7_usize == 0_usize {
                Vec::new()
            } else {
                format!("fn small_{idx} {{ {idx} }}").into_bytes()
            };
            if edited == Some(idx) {
                body.extend_from_slice(b"\nfn extra { 9 }");
            }
            SourceFile {
                path: BatchPath(format!("src/f{idx:02}.demo")),
                source: BatchBytes(body),
            }
        })
        .collect()
}

/// Run `make_mixed_files(edited)` through a real `SealedQuery` backed by `MockSyntaxProvider`.
fn run_counted(
    workers: ExecutionWorkers,
    cache: BatchCache,
    rule_source: &str,
    edited: Option<usize>,
) -> (QueryReport, usize) {
    let opens = Arc::new(AtomicUsize::new(0_usize));
    let provider = MockSyntaxProvider::with_counter(Arc::clone(&opens));
    let sealed = fixtures::compile_sealed_query(provider, "demo-lang", &[("r0", rule_source)], &[]);
    let mut runner = crate::factory::new_parallel(sealed, workers, cache, Off);
    let report = runner
        .query(QueryRequest {
            files: make_mixed_files(edited),
            recording: ProfileRecording::Off,
        })
        .expect("counted query run");
    (report, opens.load(Ordering::Relaxed))
}

fn assert_warm_replay_matches(baseline: &QueryReport, warm: &QueryReport) {
    assert_eq!(baseline.files, warm.files, "warm findings must match 1w");
    assert_eq!(
        baseline.rejected_files, warm.rejected_files,
        "warm rejected files and diagnostics must match 1w identically"
    );
    assert_eq!(
        baseline.diagnostics, warm.diagnostics,
        "warm diagnostics must match 1w identically"
    );
    assert_eq!(warm.rejected_files.len(), 2_usize);
    assert_eq!(warm.rejected_files[0].file_index, FileIndex(7_usize));
    assert_eq!(
        warm.rejected_files[0].diagnostics,
        vec![ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(0_u32),
        }],
        "rejected file diagnostic span must survive cache replay"
    );
    assert_eq!(
        (
            warm.stats.files_from_cache,
            warm.stats.files_executed,
            warm.stats.files_rejected,
        ),
        (20_usize, 0_usize, 2_usize),
        "warm pass must replay all 20 files and preserve rejected count"
    );
}

#[test]
fn parallel_lpt_warm_cache_and_rejections_are_identical_and_incremental() {
    let temp = tempfile::tempdir().expect("temp cache dir");
    let cache_dir = BatchCache::Directory(temp.path().to_path_buf());
    let four = ExecutionWorkers::Parallel(NonZeroUsize::new(4_usize).expect("4 workers"));

    let (report_1w, calls_1w) = run_counted(
        ExecutionWorkers::Single,
        BatchCache::Off,
        "match f: fn_def; emit f;",
        None,
    );
    assert_eq!(calls_1w, 20_usize, "1w uncached must open all 20 files");

    let (report_4w_cold, calls_4w_cold) =
        run_counted(four, cache_dir.clone(), "match f: fn_def; emit f;", None);
    assert_eq!(calls_4w_cold, 20_usize, "4w cold must open all 20 files");
    assert_eq!(
        (
            &report_1w.files,
            &report_1w.rejected_files,
            &report_1w.diagnostics,
            &report_1w.live_file_indices,
            report_1w.stats,
            report_1w.cache_load,
            report_4w_cold.cache_load,
        ),
        (
            &report_4w_cold.files,
            &report_4w_cold.rejected_files,
            &report_4w_cold.diagnostics,
            &report_4w_cold.live_file_indices,
            report_4w_cold.stats,
            super::types::CacheLoadOutcome::Disabled,
            super::types::CacheLoadOutcome::Created,
        )
    );

    let (report_4w_warm, calls_4w_warm) =
        run_counted(four, cache_dir.clone(), "match f: fn_def; emit f;", None);
    assert_eq!(calls_4w_warm, 0_usize, "4w warm must make 0 live opens");
    assert_warm_replay_matches(&report_1w, &report_4w_warm);

    let (report_inc, calls_inc) = run_counted(
        four,
        cache_dir.clone(),
        "match f: fn_def; emit f;",
        Some(3_usize),
    );
    assert_eq!(
        calls_inc, 1_usize,
        "editing 1 file must re-evaluate only 1 file"
    );
    assert_eq!(report_inc.stats.files_executed, 1_usize, "1 live file");
    assert_eq!(
        report_inc.stats.files_from_cache, 19_usize,
        "19 cached files"
    );

    // R2-P0-20: Same rule name ("r0") and same provider metadata ("demo-lang"), but DIFFERENT query
    // body ("match i: ident; emit i;" vs "match f: fn_def; emit f;") MUST derive distinct fingerprints and ZERO
    // cross-program cache replay!
    let (report_ident, calls_ident) = run_counted(
        ExecutionWorkers::Single,
        cache_dir,
        "match i: ident; emit i;",
        None,
    );
    assert_eq!(
        calls_ident, 20_usize,
        "different query body with same rule name must miss cache completely"
    );
    assert_ne!(
        report_1w.files, report_ident.files,
        "ident query must emit ident spans rather than replaying fn_def spans"
    );
}

/// Build a 4-file batch where index 1 returns `Unsupported`, index 2 returns `Library`, and index 3 panics.
fn selective_failure_files() -> Vec<SourceFile> {
    vec![
        SourceFile {
            path: BatchPath(String::from("src/ok0.demo")),
            source: BatchBytes(b"fn ok { 1 }".to_vec()),
        },
        SourceFile {
            path: BatchPath(String::from("src/err_low.demo")),
            source: BatchBytes(b"fn low { 1 }".to_vec()),
        },
        SourceFile {
            path: BatchPath(String::from("src/err_high.demo")),
            source: BatchBytes(format!("fn high {{ {} }}", "a".repeat(50_000_usize)).into_bytes()),
        },
        SourceFile {
            path: BatchPath(String::from("src/panic_high.demo")),
            source: BatchBytes(format!("fn pan {{ {} }}", "b".repeat(80_000_usize)).into_bytes()),
        },
    ]
}

#[test]
fn worker_error_precedence_selects_lowest_index_across_1w_4w_and_multi_file() {
    let four = ExecutionWorkers::Parallel(NonZeroUsize::new(4_usize).expect("4 workers"));
    let files = selective_failure_files();

    let sealed_1w = fixtures::compile_sealed_query(
        MockSyntaxProvider::with_selective_failures(Arc::new(AtomicUsize::new(0_usize))),
        "demo-err",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let mut runner_1w =
        crate::factory::new_parallel(sealed_1w, ExecutionWorkers::Single, BatchCache::Off, Off);
    let err_1w = runner_1w
        .query(QueryRequest {
            files: files.clone(),
            recording: ProfileRecording::Off,
        })
        .expect_err("1w must fail");

    let sealed_4w = fixtures::compile_sealed_query(
        MockSyntaxProvider::with_selective_failures(Arc::new(AtomicUsize::new(0_usize))),
        "demo-err",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let mut runner_4w = crate::factory::new_parallel(sealed_4w, four, BatchCache::Off, Off);
    let err_4w = runner_4w
        .query(QueryRequest {
            files: files.clone(),
            recording: ProfileRecording::Off,
        })
        .expect_err("4w must fail without escaping panic");

    assert_eq!(
        err_1w,
        QueryError::Walk(WalkError::Unsupported),
        "lowest index (1) error must win on 1w"
    );
    assert_eq!(
        err_4w, err_1w,
        "lowest index (1) error must win identically on 4w even when high-index files panic first"
    );

    let sealed_multi = fixtures::compile_sealed_multi(
        MockSyntaxProvider::with_selective_failures(Arc::new(AtomicUsize::new(0_usize))),
        "demo-err",
        "match f: fn_def; emit f;",
        &[],
        Vec::new(),
    );
    let compare_service = ryo_operators::compare::factory::new(Off);
    let mut multi_4w = crate::factory::new_multi_file(sealed_multi, compare_service, four, Off);
    let multi_err = multi_4w
        .query_multi(MultiFileRequest {
            files,
            additional_files: Vec::new(),
            hosted_tables: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        })
        .expect_err("multi-file 4w must fail deterministically");
    assert_eq!(
        multi_err,
        MultiFileError::Query(QueryError::Walk(WalkError::Unsupported)),
        "multi-file 4w must select lowest input file index error"
    );
}

#[test]
fn worker_panic_conversion_matches_across_1w_and_4w() {
    let four = ExecutionWorkers::Parallel(NonZeroUsize::new(4_usize).expect("4 workers"));
    let panic_only = vec![
        SourceFile {
            path: BatchPath(String::from("src/ok0.demo")),
            source: BatchBytes(b"fn ok { 1 }".to_vec()),
        },
        SourceFile {
            path: BatchPath(String::from("src/panic_high.demo")),
            source: BatchBytes(format!("fn pan {{ {} }}", "b".repeat(80_000_usize)).into_bytes()),
        },
    ];
    let sealed_1w = fixtures::compile_sealed_query(
        MockSyntaxProvider::with_selective_failures(Arc::new(AtomicUsize::new(0_usize))),
        "demo-panic",
        &[("r0", "match f: fn_def; emit f;")],
        &[],
    );
    let sealed_4w = sealed_1w.clone();
    let mut runner_1w =
        crate::factory::new_parallel(sealed_1w, ExecutionWorkers::Single, BatchCache::Off, Off);
    let mut runner_4w = crate::factory::new_parallel(sealed_4w, four, BatchCache::Off, Off);
    assert_eq!(
        runner_1w.query(QueryRequest {
            files: panic_only.clone(),
            recording: ProfileRecording::Off,
        }),
        Err(QueryError::WorkerPanicked),
        "1w panic must convert to WorkerPanicked"
    );
    assert_eq!(
        runner_4w.query(QueryRequest {
            files: panic_only,
            recording: ProfileRecording::Off,
        }),
        Err(QueryError::WorkerPanicked),
        "4w panic must convert to WorkerPanicked"
    );
}

#[test]
fn multi_file_count_lines_matches_stage_one_file_lines() {
    assert_eq!(count_lines(b""), 0_u64);
    assert_eq!(count_lines(b"x"), 1_u64);
    assert_eq!(count_lines(b"x\n"), 1_u64);
    assert_eq!(count_lines(b"x\ry"), 2_u64);
    assert_eq!(count_lines(b"x\r\ny"), 2_u64);
    assert_eq!(count_lines(b"a\r\nb\nc\rd"), 4_u64);
}

#[test]
fn mixed_match_and_extract_opens_provider_once_per_file_and_measures_profile() {
    let opens = Arc::new(AtomicUsize::new(0_usize));
    let provider = MockSyntaxProvider::with_counter(Arc::clone(&opens));
    let sealed = fixtures::compile_sealed_multi(
        provider,
        "demo-mixed",
        "
        match f: fn_def { name: n: ident, body: b: block };
        emit n;
        match f: fn_def { name: n: ident, body: b: block };
        extract defs (file = f.file, name = n.text, loc = f.span);
        compare d in defs;
        emit d.loc (fn_name = d.name);
        ",
        &[],
        Vec::new(),
    );
    let compare_service = ryo_operators::compare::factory::new(Off);
    let mut runner =
        crate::factory::new_multi_file(sealed, compare_service, ExecutionWorkers::Single, Off);
    let report = runner
        .query_multi(MultiFileRequest {
            files: vec![
                SourceFile {
                    path: BatchPath(String::from("src/a.demo")),
                    source: BatchBytes(b"fn alpha { 1 }".to_vec()),
                },
                SourceFile {
                    path: BatchPath(String::from("src/b.demo")),
                    source: BatchBytes(b"fn beta { 2 }".to_vec()),
                },
            ],
            additional_files: Vec::new(),
            hosted_tables: Vec::new(),
            recording: ProfileRecording::On,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        })
        .expect("mixed match + extract succeeds");

    // R2-P1-11: Provider MUST be opened EXACTLY ONCE per file (2 files -> 2 opens, NOT 4!).
    assert_eq!(
        opens.load(Ordering::Relaxed),
        2_usize,
        "mixed ordinary-match + extraction must open provider exactly once per file"
    );
    assert_eq!(
        report.files.len(),
        2_usize,
        "2 files with ordinary match hits"
    );
    assert_eq!(report.compare_hits.len(), 2_usize, "2 Stage-2 compare hits");
    assert_eq!(report.stats.files_executed, 2_usize);
    assert_eq!(report.stats.files_extracted, 2_usize);
    assert_eq!(report.stats.rows_extracted, 2_usize);
    match report.profile {
        RecordedProfile::Recorded(prof) => {
            assert_eq!(prof.files_seen.0, 2_usize, "profile records 2 seen files");
            assert_eq!(
                prof.files_parsed.0, 2_usize,
                "profile records 2 parsed files"
            );
            assert!(
                prof.nodes_visited.0 > 0_usize,
                "profile records walked AST nodes"
            );
        }
        RecordedProfile::Off => panic!("expected recorded profile"),
    }
}

#[test]
fn rejected_files_excluded_from_negative_stage_two_comparison_with_preserved_diagnostics() {
    let source = "
        match f: fn_def { name: n: ident };
        extract defs (file = f.file, name = n.text);
        compare fl in files
        where not exists (d in defs where d.file = fl.path);
        emit fl.path;
    ";
    let sealed = fixtures::compile_sealed_multi(
        MockSyntaxProvider::default(),
        "demo-neg",
        source,
        &[],
        Vec::new(),
    );
    let compare_service = ryo_operators::compare::factory::new(Off);
    let mut runner =
        crate::factory::new_multi_file(sealed, compare_service, ExecutionWorkers::Single, Off);
    let batch = vec![
        SourceFile {
            path: BatchPath(String::from("src/with_def.demo")),
            source: BatchBytes(b"fn present { 1 }".to_vec()),
        },
        SourceFile {
            path: BatchPath(String::from("src/without_def.demo")),
            source: BatchBytes(b"plain text without function".to_vec()),
        },
        SourceFile {
            path: BatchPath(String::from("src/broken.demo")),
            source: BatchBytes(b"SYNTAX_ERROR!!!".to_vec()),
        },
    ];

    // Default ExcludeFromComparison: ONLY valid_without_def is reported (NEVER syntax_rejected_file).
    let report = runner
        .query_multi(MultiFileRequest {
            files: batch.clone(),
            additional_files: Vec::new(),
            hosted_tables: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        })
        .expect("ExcludeFromComparison succeeds");
    assert_eq!(
        report
            .compare_hits
            .iter()
            .map(|hit| hit.file.as_ref())
            .collect::<Vec<_>>(),
        vec!["src/without_def.demo"],
        "syntax-rejected file must NEVER appear as a false negative Stage-2 hit"
    );
    assert_eq!(
        report.completeness,
        ComparisonCompleteness::PartialExcludedRejected {
            excluded_files: 1_usize,
        },
        "report must explicitly disclose excluded rejected files"
    );
    assert_eq!(report.rejected_files.len(), 1_usize);
    assert_eq!(report.rejected_files[0].path.0, "src/broken.demo");
    assert_eq!(
        report.rejected_files[0].diagnostics,
        vec![ByteSpan {
            start: Offset::from(0_u32),
            end: Offset::from(1_u32),
        }],
        "syntax diagnostic must be preserved on RejectedFile"
    );
    assert_eq!(report.diagnostics.len(), 1_usize);
    assert_eq!(report.diagnostics[0].stage, DiagnosticStage::StageOne);
    assert_eq!(report.diagnostics[0].path.0, "src/broken.demo");

    // Strict FailComparison refuses Stage-2 comparison when Stage 1 rejected any file.
    let refused = runner.query_multi(MultiFileRequest {
        files: batch,
        additional_files: Vec::new(),
        hosted_tables: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::FailComparison,
    });
    assert_eq!(
        refused,
        Err(MultiFileError::IncompleteStageOne),
        "FailComparison must refuse Stage-2 execution when Stage 1 rejected a file"
    );
}

/// Build a hosted-entries multi-file runner enforcing `(name: Text NonNull, path: Text NonNull, loc: Span Nullable)`.
fn make_hosted_entries_runner() -> impl MultiFileQueryUseCase {
    let hosted_schema = RelationSchema {
        name: WordText::from("host.entries"),
        columns: vec![
            RelationColumnSchema {
                name: WordText::from("name"),
                cell_type: CompareCellType::Text,
            },
            RelationColumnSchema {
                name: WordText::from("path"),
                cell_type: CompareCellType::Text,
            },
            RelationColumnSchema {
                name: WordText::from("loc"),
                cell_type: CompareCellType::Span,
            },
        ],
    };
    let expected_hosted = vec![ExpectedHostedSchema {
        name: Box::from("host.entries"),
        columns: Box::new([
            ExpectedHostedColumn {
                name: Box::from("name"),
                cell_type: CompareCellType::Text,
                nullability: ColumnNullability::NonNull,
            },
            ExpectedHostedColumn {
                name: Box::from("path"),
                cell_type: CompareCellType::Text,
                nullability: ColumnNullability::NonNull,
            },
            ExpectedHostedColumn {
                name: Box::from("loc"),
                cell_type: CompareCellType::Span,
                nullability: ColumnNullability::Nullable,
            },
        ]),
    }];
    let sealed = fixtures::compile_sealed_multi(
        MockSyntaxProvider::default(),
        "demo-hosted",
        "
        compare e in \"host.entries\", f in files
        where e.path = f.path;
        emit f.path (entry_name = e.name);
        ",
        &[hosted_schema],
        expected_hosted,
    );
    let compare_service = ryo_operators::compare::factory::new(Off);
    crate::factory::new_multi_file(sealed, compare_service, ExecutionWorkers::Single, Off)
}

#[test]
fn hosted_relation_validation_rejects_reordered_same_type_columns_and_bad_types() {
    let mut runner = make_hosted_entries_runner();
    let valid_files = vec![SourceFile {
        path: BatchPath(String::from("src/a.demo")),
        source: BatchBytes(b"fn alpha { 1 }".to_vec()),
    }];

    let swapped = runner.query_multi(MultiFileRequest {
        files: valid_files.clone(),
        additional_files: Vec::new(),
        hosted_tables: vec![RelationTable {
            name: Box::from("host.entries"),
            columns: Box::new([Box::from("path"), Box::from("name"), Box::from("loc")]),
            rows: vec![CompareRow {
                cells: Box::new([
                    CompareCell::Text(Box::from("src/a.demo")),
                    CompareCell::Text(Box::from("alpha")),
                    CompareCell::Absent,
                ]),
            }],
        }],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(
        swapped,
        Err(MultiFileError::HostedSchemaMismatch),
        "reordered same-type columns must fail with HostedSchemaMismatch"
    );

    let wrong_type = runner.query_multi(MultiFileRequest {
        files: valid_files,
        additional_files: Vec::new(),
        hosted_tables: vec![RelationTable {
            name: Box::from("host.entries"),
            columns: Box::new([Box::from("name"), Box::from("path"), Box::from("loc")]),
            rows: vec![CompareRow {
                cells: Box::new([
                    CompareCell::Number(42_i64),
                    CompareCell::Text(Box::from("src/a.demo")),
                    CompareCell::Absent,
                ]),
            }],
        }],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(
        wrong_type,
        Err(MultiFileError::HostedSchemaMismatch),
        "mismatched cell type must fail with HostedSchemaMismatch"
    );
}

#[test]
fn hosted_relation_validation_rejects_disallowed_nulls_and_bad_spans_and_accepts_valid_table() {
    let mut runner = make_hosted_entries_runner();
    let valid_files = vec![SourceFile {
        path: BatchPath(String::from("src/a.demo")),
        source: BatchBytes(b"fn alpha { 1 }".to_vec()),
    }];

    let bad_null = runner.query_multi(MultiFileRequest {
        files: valid_files.clone(),
        additional_files: Vec::new(),
        hosted_tables: vec![RelationTable {
            name: Box::from("host.entries"),
            columns: Box::new([Box::from("name"), Box::from("path"), Box::from("loc")]),
            rows: vec![CompareRow {
                cells: Box::new([
                    CompareCell::Absent,
                    CompareCell::Text(Box::from("src/a.demo")),
                    CompareCell::Absent,
                ]),
            }],
        }],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(
        bad_null,
        Err(MultiFileError::HostedSchemaMismatch),
        "Absent cell in NonNull column must fail with HostedSchemaMismatch"
    );

    let bad_span = runner.query_multi(MultiFileRequest {
        files: valid_files.clone(),
        additional_files: Vec::new(),
        hosted_tables: vec![RelationTable {
            name: Box::from("host.entries"),
            columns: Box::new([Box::from("name"), Box::from("path"), Box::from("loc")]),
            rows: vec![CompareRow {
                cells: Box::new([
                    CompareCell::Text(Box::from("alpha")),
                    CompareCell::Text(Box::from("src/a.demo")),
                    CompareCell::Span {
                        file: Box::from("src/a.demo"),
                        start: Offset::from(0_u32),
                        end: Offset::from(999_u32),
                    },
                ]),
            }],
        }],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(
        bad_span,
        Err(MultiFileError::HostedSchemaMismatch),
        "out-of-bounds span must fail with HostedSchemaMismatch"
    );

    let ok = runner
        .query_multi(MultiFileRequest {
            files: valid_files,
            additional_files: Vec::new(),
            hosted_tables: vec![RelationTable {
                name: Box::from("host.entries"),
                columns: Box::new([Box::from("name"), Box::from("path"), Box::from("loc")]),
                rows: vec![CompareRow {
                    cells: Box::new([
                        CompareCell::Text(Box::from("alpha")),
                        CompareCell::Text(Box::from("src/a.demo")),
                        CompareCell::Span {
                            file: Box::from("src/a.demo"),
                            start: Offset::from(0_u32),
                            end: Offset::from(14_u32),
                        },
                    ]),
                }],
            }],
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        })
        .expect("valid hosted relation succeeds");
    assert_eq!(ok.compare_hits.len(), 1_usize);
}

#[test]
fn compare_only_mode_records_files_seen_alongside_files_parsed() {
    let mut runner = make_hosted_entries_runner();
    let report = runner
        .query_multi(MultiFileRequest {
            files: vec![
                SourceFile {
                    path: BatchPath(String::from("src/a.demo")),
                    source: BatchBytes(b"fn alpha { 1 }".to_vec()),
                },
                SourceFile {
                    path: BatchPath(String::from("src/broken.demo")),
                    source: BatchBytes(b"SYNTAX_ERROR!!!".to_vec()),
                },
            ],
            additional_files: Vec::new(),
            hosted_tables: vec![RelationTable {
                name: Box::from("host.entries"),
                columns: Box::new([Box::from("name"), Box::from("path"), Box::from("loc")]),
                rows: vec![CompareRow {
                    cells: Box::new([
                        CompareCell::Text(Box::from("alpha")),
                        CompareCell::Text(Box::from("src/a.demo")),
                        CompareCell::Absent,
                    ]),
                }],
            }],
            recording: ProfileRecording::On,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        })
        .expect("compare-only query succeeds");
    assert_eq!(report.compare_hits.len(), 1_usize);
    assert_eq!(report.rejected_files.len(), 1_usize);
    match report.profile {
        RecordedProfile::Recorded(prof) => {
            assert!(
                prof.files_seen.0 >= prof.files_parsed.0,
                "compare-only profile must keep files_seen >= files_parsed"
            );
            assert_eq!(
                prof.files_seen.0, 2_usize,
                "compare-only records 2 seen files"
            );
            assert_eq!(
                prof.files_parsed.0, 2_usize,
                "compare-only records 2 parsed files"
            );
        }
        RecordedProfile::Off => panic!("expected recorded profile"),
    }
}
