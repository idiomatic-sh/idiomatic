//! End-to-end SDK regression tests for sealed compilation, Stage-1 retention, warm cache, schemas, and rejections.

mod hosted_and_rejections;

use super::compile::{CompiledMultiFileQuery, CompiledQuery, validate_multi_file_query};
use super::errors::RunError;
use super::interface::{MultiFileRunEntryServicePort as _, RunEntryServicePort as _};
use super::multi_types::{
    CompareHitSpan, ComparisonCompleteness, HostedCell, HostedCellType, HostedColumnSchema,
    HostedRelationSchema, HostedRow, HostedTable, MultiFileQuerySpec, MultiFileRunRequest,
    RejectedFilePolicy,
};
use super::test_provider::DemoProvider;
use super::types::{
    BatchBytes, BatchCache, BatchPath, BoundProvider, ByteOffset, DiagnosticSpan, DiagnosticStage,
    ExecutionWorkers, FileIndex, MultiFileRunConfig, ProfileRecording, ProviderName,
    ProviderRegistry, QueryPackSpec, QuerySetting, RecordedProfile, RejectedFile, RuleSource,
    RunConfig, RunRequest, SourceFile,
};
use instrumentation::Off;
use ryo_language::SyntaxProperty;
use ryo_language::walk::concepts::syntax_tree_provider::interface::{
    BindingRootSupport, BindingTargetSource, DirectiveSupport, EscapeIntroducers,
    MultiValuedFields, ProviderCapabilities, RawNameNormalization, StringDecodedSource,
    SyntaxPropertyMask,
};
use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

/// Build a bound [`DemoProvider`] with the given name and shared open counter.
fn bound_demo(name: &str, opens: Arc<AtomicUsize>) -> BoundProvider<DemoProvider> {
    BoundProvider::new(
        ProviderName(String::from(name)),
        DemoProvider::with_counter(opens),
    )
    .expect("valid provider name")
}

/// Build the duplicate-body multi-file query spec used across SDK validation and execution tests.
fn duplicate_body_spec() -> MultiFileQuerySpec {
    MultiFileQuerySpec {
        source: String::from(
            "
            match fn_node: fn_def { name: nm: ident, body: bd: block };
            extract funcs (file = fn_node.file, name = nm.text, body = bd.text, loc = fn_node.span);
            compare left in funcs, right in funcs
            where left.body = right.body and left.file < right.file;
            emit left.loc (dup_in = right.file, dup_fn = right.name);
            ",
        ),
        hosted_schemas: Vec::new(),
        params: Vec::new(),
    }
}

#[test]
fn sdk_multi_file_validates_invalid_requests_at_resource_boundary() {
    let provider = bound_demo("demo-provider", Arc::new(AtomicUsize::new(0_usize)));
    let compiled = CompiledMultiFileQuery::compile(provider, &duplicate_body_spec())
        .expect("compile multi-file query");
    let registry = ProviderRegistry::empty()
        .with_provider(compiled.provider_descriptor())
        .expect("register provider");
    let runner = registry
        .build_multi_file_runner(compiled, MultiFileRunConfig::single_worker())
        .expect("build multi-file runner");

    assert_eq!(
        runner.run_multi(MultiFileRunRequest {
            files: Vec::new(),
            hosted_tables: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        }),
        Err(RunError::EmptyFiles),
        "empty files + empty hosted_tables must be rejected"
    );
    assert_eq!(
        runner.run_multi(MultiFileRunRequest {
            files: vec![SourceFile {
                path: BatchPath(String::from("   ")),
                source: BatchBytes(b"fn a { 1 }".to_vec()),
            }],
            hosted_tables: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        }),
        Err(RunError::BlankPath),
        "blank file path must be rejected by SDK multi-file boundary"
    );
    assert_eq!(
        runner.run_multi(MultiFileRunRequest {
            files: vec![SourceFile {
                path: BatchPath(String::from("src/a.demo")),
                source: BatchBytes(b"fn a { 1 }".to_vec()),
            }],
            hosted_tables: vec![HostedTable {
                name: String::from("files"),
                columns: vec![String::from("path")],
                rows: Vec::new(),
            }],
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        }),
        Err(RunError::ReservedRelationName),
        "hosted table named `files` must be rejected"
    );
}

#[test]
fn sdk_multi_file_executes_extract_and_compare_end_to_end() {
    let opens = Arc::new(AtomicUsize::new(0_usize));
    let provider = bound_demo("demo-provider", Arc::clone(&opens));
    let spec = duplicate_body_spec();
    let summary = validate_multi_file_query(&provider, &spec, Off).expect("valid multi-file query");
    assert_eq!(
        summary.match_clauses, 0_usize,
        "extract-only query has 0 match clauses"
    );
    assert_eq!(summary.extract_clauses, 1_usize, "one extract clause");
    assert_eq!(summary.compare_clauses, 1_usize, "one compare clause");
    assert_eq!(
        summary.extracted_relations,
        vec![String::from("funcs")],
        "extracts `funcs`"
    );

    let compiled = CompiledMultiFileQuery::compile(provider, &spec).expect("compile multi-file");
    let workers = ExecutionWorkers::Parallel(NonZeroUsize::new(2_usize).expect("2"));
    let runner = crate::factory::new_multi_file(
        compiled,
        MultiFileRunConfig::single_worker().with_workers(workers),
    );

    let report = runner
        .run_multi(MultiFileRunRequest {
            files: vec![
                SourceFile {
                    path: BatchPath(String::from("src/a.demo")),
                    source: BatchBytes(b"fn foo { 42 }".to_vec()),
                },
                SourceFile {
                    path: BatchPath(String::from("src/broken.demo")),
                    source: BatchBytes(Vec::new()),
                },
                SourceFile {
                    path: BatchPath(String::from("src/b.demo")),
                    source: BatchBytes(b"fn bar { 42 }".to_vec()),
                },
            ],
            hosted_tables: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        })
        .expect("end-to-end multi-file run succeeds");

    assert_eq!(
        opens.load(Ordering::Relaxed),
        3_usize,
        "provider opened once per file"
    );
    assert_eq!(
        report.rejected_files,
        vec![RejectedFile {
            file_index: FileIndex(1_usize),
            path: BatchPath(String::from("src/broken.demo")),
            diagnostics: vec![DiagnosticSpan {
                start: ByteOffset(0_u32),
                end: ByteOffset(0_u32),
            }],
        }],
        "rejected file and diagnostic must be surfaced explicitly"
    );
    assert_eq!(
        report.completeness,
        ComparisonCompleteness::PartialExcludedRejected {
            excluded_files: 1_usize,
        }
    );
    assert_eq!(
        report.stats.files_executed, 0_usize,
        "extract-only skips match"
    );
    assert_eq!(report.stats.files_extracted, 3_usize, "3 files extracted");
    assert_eq!(report.stats.files_rejected, 1_usize, "1 file rejected");
    assert_eq!(report.stats.rows_extracted, 2_usize, "2 extracted rows");
    assert_eq!(report.compare_hits.len(), 1_usize, "one duplicate finding");
    let hit = report.compare_hits.first().expect("one compare hit");
    assert_eq!(hit.file, "src/a.demo", "emitted on earlier file");
    assert_eq!(
        hit.span,
        CompareHitSpan::Range {
            start: ByteOffset(0_u32),
            end: ByteOffset(13_u32),
        },
        "span matches anchor"
    );
    assert_eq!(
        hit.cells,
        vec![
            (
                String::from("dup_in"),
                HostedCell::Text(String::from("src/b.demo")),
            ),
            (
                String::from("dup_fn"),
                HostedCell::Text(String::from("bar")),
            ),
        ],
        "structured payload cells match"
    );
}

#[test]
fn sdk_multi_file_retains_distinct_ordinary_stage_one_match_programs_in_one_session() {
    // R3-P0-08 + R2-P1-11: Two multi-file queries with DIFFERENT ordinary Stage-1 match clauses
    // (`emit nm` vs `emit bd`) and IDENTICAL extraction/comparison clauses MUST produce their own
    // exact ordinary spans AND open the provider exactly once per file!
    let extract_and_compare = "
        match fn_node: fn_def { name: nm: ident, body: bd: block };
        extract funcs (file = fn_node.file, name = nm.text, body = bd.text, loc = fn_node.span);
        compare left in funcs, right in funcs
        where left.body = right.body and left.file < right.file;
        emit left.loc (dup_fn = right.name);
    ";
    let ident_spec = MultiFileQuerySpec {
        source: format!(
            "match fn_node: fn_def {{ name: nm: ident, body: bd: block }}; emit nm;\n{extract_and_compare}"
        ),
        hosted_schemas: Vec::new(),
        params: Vec::new(),
    };
    let block_spec = MultiFileQuerySpec {
        source: format!(
            "match fn_node: fn_def {{ name: nm: ident, body: bd: block }}; emit bd;\n{extract_and_compare}"
        ),
        hosted_schemas: Vec::new(),
        params: Vec::new(),
    };

    let opens_ident = Arc::new(AtomicUsize::new(0_usize));
    let opens_block = Arc::new(AtomicUsize::new(0_usize));
    let compiled_ident = CompiledMultiFileQuery::compile(
        bound_demo("demo-provider", Arc::clone(&opens_ident)),
        &ident_spec,
    )
    .expect("compile ident multi-file query");
    let compiled_block = CompiledMultiFileQuery::compile(
        bound_demo("demo-provider", Arc::clone(&opens_block)),
        &block_spec,
    )
    .expect("compile block multi-file query");
    assert_ne!(
        compiled_ident.fingerprint(),
        compiled_block.fingerprint(),
        "different ordinary match clauses must derive distinct fingerprints"
    );
    assert_eq!(compiled_ident.summary().match_clauses, 1_usize);
    assert_eq!(compiled_block.summary().match_clauses, 1_usize);

    let runner_ident =
        crate::factory::new_multi_file(compiled_ident, MultiFileRunConfig::single_worker());
    let runner_block =
        crate::factory::new_multi_file(compiled_block, MultiFileRunConfig::single_worker());

    let request = MultiFileRunRequest {
        files: vec![
            SourceFile {
                path: BatchPath(String::from("src/a.demo")),
                source: BatchBytes(b"fn alpha { 99 }".to_vec()),
            },
            SourceFile {
                path: BatchPath(String::from("src/b.demo")),
                source: BatchBytes(b"fn beta { 99 }".to_vec()),
            },
        ],
        hosted_tables: Vec::new(),
        recording: ProfileRecording::On,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    };

    let report_ident = runner_ident
        .run_multi(request.clone())
        .expect("ident multi-file run succeeds");
    let report_block = runner_block
        .run_multi(request)
        .expect("block multi-file run succeeds");

    // Provider opened ONCE per file (2 files -> 2 opens, NOT 4!).
    assert_eq!(opens_ident.load(Ordering::Relaxed), 2_usize);
    assert_eq!(opens_block.load(Ordering::Relaxed), 2_usize);

    // Query 1 emitted exact `ident` spans: "alpha" (3..8) and "beta" (3..7).
    let ident_spans: Vec<(u32, u32)> = report_ident
        .files
        .iter()
        .flat_map(|file| file.hits.iter().map(|hit| (hit.start.0, hit.end.0)))
        .collect();
    assert_eq!(ident_spans, vec![(3_u32, 8_u32), (3_u32, 7_u32)]);

    // Query 2 emitted exact `block` spans: "{ 99 }" at (9..15) and (8..14).
    let block_spans: Vec<(u32, u32)> = report_block
        .files
        .iter()
        .flat_map(|file| file.hits.iter().map(|hit| (hit.start.0, hit.end.0)))
        .collect();
    assert_eq!(block_spans, vec![(9_u32, 15_u32), (8_u32, 14_u32)]);

    // Both produced identical Stage-2 compare hits and recorded execution profiles.
    assert_eq!(report_ident.compare_hits, report_block.compare_hits);
    assert_eq!(report_ident.compare_hits.len(), 1_usize);
    assert!(
        matches!(report_ident.profile, RecordedProfile::Recorded(prof) if prof.files_parsed == 2)
    );
}

#[test]
fn sdk_warm_cache_isolates_same_rule_name_different_query_bodies_and_different_providers() {
    // R2-P0-20: Same rule name ("r0"), same provider name ("demo-provider"), DIFFERENT query body
    // against the SAME warm cache directory MUST produce distinct fingerprints and ZERO replay!
    let temp = tempfile::tempdir().expect("tempdir");
    let cache = BatchCache::Directory(temp.path().to_path_buf());

    let opens_a = Arc::new(AtomicUsize::new(0_usize));
    let compiled_a = CompiledQuery::compile(
        bound_demo("demo-provider", Arc::clone(&opens_a)),
        &QueryPackSpec {
            rules: vec![RuleSource {
                name: String::from("r0"),
                source: String::from("match nm: ident; emit nm;"),
            }],
            settings: vec![QuerySetting {
                key: String::from("strict"),
                value: String::from("1"),
            }],
        },
    )
    .expect("compile query A");

    let opens_b = Arc::new(AtomicUsize::new(0_usize));
    let compiled_b = CompiledQuery::compile(
        bound_demo("demo-provider", Arc::clone(&opens_b)),
        &QueryPackSpec {
            rules: vec![RuleSource {
                name: String::from("r0"),
                source: String::from("match bd: block; emit bd;"),
            }],
            settings: vec![QuerySetting {
                key: String::from("strict"),
                value: String::from("1"),
            }],
        },
    )
    .expect("compile query B");

    assert_ne!(
        compiled_a.fingerprint(),
        compiled_b.fingerprint(),
        "different query bodies with identical rule name/metadata must derive distinct fingerprints"
    );

    let req = RunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("src/a.demo")),
            source: BatchBytes(b"fn foo { 1 }".to_vec()),
        }],
        recording: ProfileRecording::Off,
    };

    let runner_a = crate::factory::new(
        compiled_a,
        RunConfig::single_worker().with_cache(cache.clone()),
    );
    let cold_a = runner_a.run(req.clone()).expect("cold A");
    assert_eq!(cold_a.stats.files_executed, 1_usize);
    assert_eq!(cold_a.files[0].hits[0].start, ByteOffset(3_u32));
    assert_eq!(cold_a.files[0].hits[0].end, ByteOffset(6_u32));

    let warm_a = runner_a.run(req.clone()).expect("warm A");
    assert_eq!(warm_a.stats.files_from_cache, 1_usize);
    assert_eq!(opens_a.load(Ordering::Relaxed), 1_usize);

    let runner_b = crate::factory::new(compiled_b, RunConfig::single_worker().with_cache(cache));
    let cold_b = runner_b.run(req).expect("cold B must miss A's warm cache");
    assert_eq!(
        cold_b.stats.files_executed, 1_usize,
        "zero cross-program cache replay"
    );
    assert_eq!(cold_b.stats.files_from_cache, 0_usize);
    assert_eq!(opens_b.load(Ordering::Relaxed), 1_usize);
    assert_eq!(cold_b.files[0].hits[0].start, ByteOffset(7_u32));
    assert_eq!(cold_b.files[0].hits[0].end, ByteOffset(12_u32));
}

#[test]
fn sdk_compile_rejects_unsupported_provider_capabilities_and_reordered_hosted_columns() {
    // R2-P0-09: Provider missing SyntaxProperty::RangeStart must reject queries using it at compile time.
    let limited_caps = ProviderCapabilities {
        supported_properties: SyntaxPropertyMask::ALL.without(SyntaxProperty::RangeStart),
        token_properties: SyntaxPropertyMask::ALL,
        static_name_raw_bytes: RawNameNormalization::Normalized,
        string_decoded_source: StringDecodedSource::LocalSpan,
        escape_introducers: EscapeIntroducers::Backslash,
        binding_target_source: BindingTargetSource::Verbatim,
        scoped_directives: DirectiveSupport::Unsupported,
        binding_root_axis: BindingRootSupport::Unsupported,
        multi_valued_fields: MultiValuedFields::EMPTY,
    };
    let limited_provider = BoundProvider::new(
        ProviderName(String::from("limited-demo")),
        DemoProvider::with_capabilities(limited_caps),
    )
    .expect("valid provider");
    let cap_err = CompiledQuery::compile(
        limited_provider.clone(),
        &QueryPackSpec {
            rules: vec![RuleSource {
                name: String::from("needs_range"),
                source: String::from("match nm: ident where nm.range_start >= 0; emit nm;"),
            }],
            settings: Vec::new(),
        },
    )
    .expect_err("unsupported provider property must fail at compile time");
    assert!(
        matches!(cap_err, RunError::Compile(_)),
        "expected RunError::Compile for unsupported capability, got {cap_err:?}"
    );

    let multi_cap_err = CompiledMultiFileQuery::compile(
        limited_provider,
        &MultiFileQuerySpec {
            source: String::from(
                "match nm: ident; extract items (file = nm.file, low = nm.range_start);",
            ),
            hosted_schemas: Vec::new(),
            params: Vec::new(),
        },
    )
    .expect_err("unsupported property in extract projection must fail at compile time");
    assert!(
        matches!(multi_cap_err, RunError::Compile(_)),
        "expected RunError::Compile for unsupported extract property, got {multi_cap_err:?}"
    );

    // R2-P0-13: Reordered same-type hosted columns `(name: Text, path: Text)` -> `(path: Text, name: Text)` rejected!
    let provider = bound_demo("demo-provider", Arc::new(AtomicUsize::new(0_usize)));
    let compiled = CompiledMultiFileQuery::compile(
        provider,
        &MultiFileQuerySpec {
            source: String::from(
                "
                compare e in \"host.meta\", f in files
                where e.path = f.path;
                emit f.path (owner = e.name);
                ",
            ),
            hosted_schemas: vec![HostedRelationSchema {
                name: String::from("host.meta"),
                columns: vec![
                    HostedColumnSchema::non_null("name", HostedCellType::Text),
                    HostedColumnSchema::non_null("path", HostedCellType::Text),
                ],
            }],
            params: Vec::new(),
        },
    )
    .expect("compile hosted schema query");
    let runner = crate::factory::new_multi_file(compiled, MultiFileRunConfig::single_worker());
    let mismatch = runner.run_multi(MultiFileRunRequest {
        files: vec![SourceFile {
            path: BatchPath(String::from("src/a.demo")),
            source: BatchBytes(b"fn a { 1 }".to_vec()),
        }],
        hosted_tables: vec![HostedTable {
            name: String::from("host.meta"),
            columns: vec![String::from("path"), String::from("name")],
            rows: vec![HostedRow {
                cells: vec![
                    HostedCell::Text(String::from("src/a.demo")),
                    HostedCell::Text(String::from("alice")),
                ],
            }],
        }],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    });
    assert_eq!(
        mismatch,
        Err(RunError::HostedSchemaMismatch),
        "reordered same-type hosted columns must be rejected with HostedSchemaMismatch"
    );
}

#[test]
fn sdk_negative_stage_two_excludes_rejected_files_and_preserves_diagnostics() {
    let provider = bound_demo("demo-provider", Arc::new(AtomicUsize::new(0_usize)));
    let compiled = CompiledMultiFileQuery::compile(
        provider,
        &MultiFileQuerySpec {
            source: String::from(
                "
                match f: fn_def { name: n: ident };
                extract defs (file = f.file, name = n.text);
                compare fl in files
                where not exists (d in defs where d.file = fl.path);
                emit fl.path;
                ",
            ),
            hosted_schemas: Vec::new(),
            params: Vec::new(),
        },
    )
    .expect("compile negative compare query");
    let runner = crate::factory::new_multi_file(compiled, MultiFileRunConfig::single_worker());
    let batch = vec![
        SourceFile {
            path: BatchPath(String::from("src/with_def.demo")),
            source: BatchBytes(b"fn ok { 1 }".to_vec()),
        },
        SourceFile {
            path: BatchPath(String::from("src/without_def.demo")),
            source: BatchBytes(b"no functions here".to_vec()),
        },
        SourceFile {
            path: BatchPath(String::from("src/broken.demo")),
            source: BatchBytes(b"SYNTAX_ERROR".to_vec()),
        },
    ];

    let report = runner
        .run_multi(MultiFileRunRequest {
            files: batch.clone(),
            hosted_tables: Vec::new(),
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        })
        .expect("negative compare excludes syntax-rejected file");
    assert_eq!(
        report
            .compare_hits
            .iter()
            .map(|hit| hit.file.as_str())
            .collect::<Vec<_>>(),
        vec!["src/without_def.demo"],
        "only valid_without_def may match negative predicate"
    );
    assert_eq!(report.rejected_files.len(), 1_usize);
    assert_eq!(report.rejected_files[0].path.0, "src/broken.demo");
    assert_eq!(report.rejected_files[0].diagnostics.len(), 1_usize);
    assert_eq!(report.diagnostics.len(), 1_usize);
    assert_eq!(report.diagnostics[0].stage, DiagnosticStage::StageOne);

    let refused = runner.run_multi(MultiFileRunRequest {
        files: batch,
        hosted_tables: Vec::new(),
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::FailComparison,
    });
    assert_eq!(refused, Err(RunError::IncompleteStageOne));
}
