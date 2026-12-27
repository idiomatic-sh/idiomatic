//! Round-4 adversarial SDK regression tests for R4-P0-09 (identical query across differently
//! configured providers), R2-P0-13 (duplicate file paths, unknown span sources, mismatched types),
//! and R2-P0-21 / R4-P0-08 (screened invalid files and rejected-file hosted row exclusion).

use super::compile::{CompiledMultiFileQuery, CompiledQuery};
use super::errors::RunError;
use super::interface::{MultiFileRunEntryServicePort as _, RunEntryServicePort as _};
use super::multi_types::{
    ComparisonCompleteness, HostedCell, HostedCellType, HostedColumnSchema, HostedRelationSchema,
    HostedRow, HostedTable, MultiFileQuerySpec, MultiFileRunRequest, RejectedFilePolicy,
};
use super::test_provider::{DemoDialect, DemoProvider};
use super::types::{
    BatchBytes, BatchCache, BatchPath, BoundProvider, ByteOffset, MultiFileRunConfig,
    ProfileRecording, ProviderName, ProviderRegistry, QueryPackSpec, QuerySetting, RuleSource,
    RunConfig, RunRequest, SourceFile,
};
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// R2-P0-20 + R4-P0-09: IDENTICAL query body, rule name, settings, registered provider name,
/// grammar, and capabilities against TWO differently configured providers (different
/// `provider_identity()` and dialect behavior) sharing ONE warm cache directory MUST produce
/// distinct fingerprints and ZERO cross-provider cache replay.
#[test]
fn sdk_warm_cache_isolates_identical_query_across_differently_configured_providers() {
    let temp = tempfile::tempdir().expect("tempdir");
    let cache = BatchCache::Directory(temp.path().to_path_buf());

    let identical_pack = QueryPackSpec {
        rules: vec![RuleSource {
            name: String::from("r0"),
            source: String::from("match nm: ident; emit nm;"),
        }],
        settings: vec![QuerySetting {
            key: String::from("mode"),
            value: String::from("default"),
        }],
    };

    let opens_std = Arc::new(AtomicUsize::new(0_usize));
    let provider_std = BoundProvider::new(
        ProviderName(String::from("demo-provider")),
        DemoProvider::with_dialect(Arc::clone(&opens_std), DemoDialect::Standard),
    )
    .expect("bind standard provider");
    let compiled_std =
        CompiledQuery::compile(provider_std, &identical_pack).expect("compile standard");

    let opens_strict = Arc::new(AtomicUsize::new(0_usize));
    let provider_strict = BoundProvider::new(
        ProviderName(String::from("demo-provider")),
        DemoProvider::with_dialect(
            Arc::clone(&opens_strict),
            DemoDialect::RejectPrefix(b"fn beta"),
        ),
    )
    .expect("bind strict provider");
    let compiled_strict =
        CompiledQuery::compile(provider_strict, &identical_pack).expect("compile strict");

    assert_ne!(
        compiled_std.fingerprint(),
        compiled_strict.fingerprint(),
        "identical query against differently configured providers must derive distinct fingerprints via provider_identity()"
    );

    let req = RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("src/beta.demo")),
            source: BatchBytes(b"fn beta { 1 }".to_vec()),
        }],
        recording: ProfileRecording::Off,
    };

    let mut runner_std = crate::factory::new(
        compiled_std,
        RunConfig::single_worker().with_cache(cache.clone()),
    );
    let cold_std = runner_std.run(req.clone()).expect("cold standard run");
    assert_eq!(cold_std.stats.files_executed, 1_usize);
    assert_eq!(cold_std.stats.files_from_cache, 0_usize);
    assert_eq!(cold_std.rejected_files.len(), 0_usize);
    assert_eq!(cold_std.files.len(), 1_usize);

    let warm_std = runner_std.run(req.clone()).expect("warm standard replay");
    assert_eq!(warm_std.stats.files_executed, 0_usize);
    assert_eq!(warm_std.stats.files_from_cache, 1_usize);
    assert_eq!(opens_std.load(Ordering::Relaxed), 1_usize);

    let mut runner_strict = crate::factory::new(
        compiled_strict,
        RunConfig::single_worker().with_cache(cache),
    );
    let cold_strict = runner_strict
        .run(req)
        .expect("strict provider must miss standard provider's warm cache");
    assert_eq!(
        cold_strict.stats.files_executed, 1_usize,
        "zero cross-provider cache replay on identical query text"
    );
    assert_eq!(cold_strict.stats.files_from_cache, 0_usize);
    assert_eq!(opens_strict.load(Ordering::Relaxed), 1_usize);
    assert_eq!(
        cold_strict.rejected_files.len(),
        1_usize,
        "strict provider observes its own genuine dialect rejection"
    );
    assert_eq!(cold_strict.files.len(), 0_usize);
}

/// Build a compiled multi-file runner with a typed `host.meta(path: File, owner: Text, loc: Span?)` schema.
fn make_hosted_meta_runner() -> impl super::interface::MultiFileRunEntryServicePort {
    let provider = BoundProvider::new(
        ProviderName(String::from("demo-provider")),
        DemoProvider::default(),
    )
    .expect("bind provider");
    let compiled = CompiledMultiFileQuery::compile(
        provider,
        &MultiFileQuerySpec {
            source: String::from(
                "
                compare e in \"host.meta\", f in files
                where e.path = f.path;
                emit f.path (owner = e.owner);
                ",
            ),
            hosted_schemas: vec![HostedRelationSchema {
                name: String::from("host.meta"),
                columns: vec![
                    HostedColumnSchema::non_null("path", HostedCellType::File),
                    HostedColumnSchema::non_null("owner", HostedCellType::Text),
                    HostedColumnSchema::nullable("loc", HostedCellType::Span),
                ],
            }],
            params: Vec::new(),
        },
    )
    .expect("compile hosted schema query");
    ProviderRegistry::empty().build_multi_file_runner(compiled, MultiFileRunConfig::single_worker())
}

/// R2-P0-13: reject duplicate file identities in `request.files`.
#[test]
fn sdk_hosted_validation_rejects_duplicate_file_identities() {
    let mut runner = make_hosted_meta_runner();
    let dup_file_err = runner.run_multi(MultiFileRunRequest {
        files: vec![
            SourceFile {
                path: BatchPath(String::from("src/a.demo")),
                source: BatchBytes(b"fn a { 1 }".to_vec()),
            },
            SourceFile {
                path: BatchPath(String::from("src/a.demo")),
                source: BatchBytes(b"fn a { 2 }".to_vec()),
            },
        ],
        hosted_tables: vec![HostedTable {
            name: String::from("host.meta"),
            columns: vec![
                String::from("path"),
                String::from("owner"),
                String::from("loc"),
            ],
            rows: Vec::new(),
        }],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(
        dup_file_err,
        Err(RunError::DuplicateFilePath),
        "duplicate file path in request.files must fail with DuplicateFilePath"
    );
}

/// R2-P0-13: reject unknown hosted span sources and mismatched hosted cell types.
#[test]
fn sdk_hosted_validation_rejects_unknown_spans_and_mismatched_types() {
    let mut runner = make_hosted_meta_runner();

    let unknown_span_err = runner.run_multi(MultiFileRunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("src/a.demo")),
            source: BatchBytes(b"fn a { 1 }".to_vec()),
        }],
        hosted_tables: vec![HostedTable {
            name: String::from("host.meta"),
            columns: vec![
                String::from("path"),
                String::from("owner"),
                String::from("loc"),
            ],
            rows: vec![HostedRow {
                cells: vec![
                    HostedCell::File(String::from("src/a.demo")),
                    HostedCell::Text(String::from("alice")),
                    HostedCell::Span {
                        file: String::from("src/ghost.demo"),
                        start: ByteOffset(0_u32),
                        end: ByteOffset(2_u32),
                    },
                ],
            }],
        }],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(
        unknown_span_err,
        Err(RunError::HostedSchemaMismatch),
        "hosted span referencing an unknown source file must fail with HostedSchemaMismatch"
    );

    let bad_type_err = runner.run_multi(MultiFileRunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("src/a.demo")),
            source: BatchBytes(b"fn a { 1 }".to_vec()),
        }],
        hosted_tables: vec![HostedTable {
            name: String::from("host.meta"),
            columns: vec![
                String::from("path"),
                String::from("owner"),
                String::from("loc"),
            ],
            rows: vec![HostedRow {
                cells: vec![
                    HostedCell::File(String::from("src/a.demo")),
                    HostedCell::Number(7_i64),
                    HostedCell::Absent,
                ],
            }],
        }],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(
        bad_type_err,
        Err(RunError::HostedSchemaMismatch),
        "mismatched hosted cell type must fail with HostedSchemaMismatch"
    );
}

/// R2-P0-21 + R4-P0-08: a syntax-invalid file that does NOT contain the extraction rule's required
/// literal needle (so pre-parse screening removes it) MUST STILL be genuinely parsed ONCE,
/// classified as `Rejected`, excluded from negative Stage-2 comparison hits, AND have its hosted
/// rows excluded under `RejectedFilePolicy::ExcludeFromComparison`.
#[test]
fn sdk_screened_invalid_file_is_still_rejected_and_excluded_from_compare_and_hosted_rows() {
    let opens = Arc::new(AtomicUsize::new(0_usize));
    let provider = BoundProvider::new(
        ProviderName(String::from("demo-provider")),
        DemoProvider::with_counter(Arc::clone(&opens)),
    )
    .expect("bind provider");

    // Notice `n.text = "needle_only_in_valid"` creates a literal pre-parse screen!
    // `SYNTAX_ERROR` lacks `"needle_only_in_valid"`, so pre-parse screening skips it unless
    // multi-file comparison enforces syntax validation on screened files.
    let compiled = CompiledMultiFileQuery::compile(
        provider,
        &MultiFileQuerySpec {
            source: String::from(
                "
                match f: fn_def { name: n: ident } where n.text = \"needle_only_in_valid\";
                extract defs (file = f.file, name = n.text);
                compare h in \"host.meta\"
                where not exists (d in defs where d.file = h.path);
                emit h.path;
                ",
            ),
            hosted_schemas: vec![HostedRelationSchema {
                name: String::from("host.meta"),
                columns: vec![HostedColumnSchema::non_null("path", HostedCellType::File)],
            }],
            params: Vec::new(),
        },
    )
    .expect("compile screened negative comparison query");

    let mut runner = ProviderRegistry::empty()
        .build_multi_file_runner(compiled, MultiFileRunConfig::single_worker());

    let files = vec![
        SourceFile {
            path: BatchPath(String::from("src/with_needle.demo")),
            source: BatchBytes(b"fn needle_only_in_valid { 1 }".to_vec()),
        },
        SourceFile {
            path: BatchPath(String::from("src/valid_missing.demo")),
            source: BatchBytes(b"fn other_fn { 2 }".to_vec()),
        },
        SourceFile {
            path: BatchPath(String::from("src/broken_screened.demo")),
            source: BatchBytes(b"SYNTAX_ERROR".to_vec()),
        },
    ];
    let hosted_tables = vec![HostedTable {
        name: String::from("host.meta"),
        columns: vec![String::from("path")],
        rows: vec![
            HostedRow {
                cells: vec![HostedCell::File(String::from("src/with_needle.demo"))],
            },
            HostedRow {
                cells: vec![HostedCell::File(String::from("src/valid_missing.demo"))],
            },
            HostedRow {
                cells: vec![HostedCell::File(String::from("src/broken_screened.demo"))],
            },
        ],
    }];

    let report = runner
        .run_multi(MultiFileRunRequest {
            files: files.clone(),
            hosted_tables: hosted_tables.clone(),
            recording: ProfileRecording::On,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        })
        .expect("comparison with ExcludeFromComparison succeeds");

    // Every file opened EXACTLY ONCE (never double-parsed, never silently skipped).
    assert_eq!(opens.load(Ordering::Relaxed), 3_usize);

    // Screened invalid file MUST be detected as Rejected with its diagnostic.
    assert_eq!(report.rejected_files.len(), 1_usize);
    assert_eq!(report.rejected_files[0].path.0, "src/broken_screened.demo");
    assert_eq!(report.rejected_files[0].diagnostics.len(), 1_usize);
    assert_eq!(
        report.completeness,
        ComparisonCompleteness::PartialExcludedRejected {
            excluded_files: 1_usize,
        }
    );

    // Only `src/valid_missing.demo` may match the negative comparison; `src/broken_screened.demo`
    // MUST NOT trigger a false negative comparison match via either `files` or `host.meta`!
    let hit_files: Vec<&str> = report
        .compare_hits
        .iter()
        .map(|hit| hit.file.as_str())
        .collect();
    assert_eq!(
        hit_files,
        vec!["src/valid_missing.demo"],
        "screened syntax-invalid file must NEVER produce a false negative comparison hit"
    );

    // Under FailComparison, the screened invalid file must refuse Stage-2 comparison cleanly.
    let refused = runner.run_multi(MultiFileRunRequest {
        files,
        hosted_tables,
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::FailComparison,
    });
    assert_eq!(refused, Err(RunError::IncompleteStageOne));
}
