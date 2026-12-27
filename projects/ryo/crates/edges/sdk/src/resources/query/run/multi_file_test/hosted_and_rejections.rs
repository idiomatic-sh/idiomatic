//! SDK regression tests for hosted relation comparisons, compare-only validation, and spec rejections.

use super::super::compile::{CompiledMultiFileQuery, CompiledQuery, validate_multi_file_query};
use super::super::errors::RunError;
use super::super::interface::MultiFileRunEntryServicePort as _;
use super::super::multi_types::{
    ComparisonCompleteness, HostedCell, HostedCellType, HostedColumnSchema, HostedRelationSchema,
    HostedRow, HostedTable, MultiFileQuerySpec, MultiFileRunRequest, RejectedFilePolicy,
};
use super::super::test_provider::{DemoDialect, DemoProvider};
use super::super::types::{
    BatchBytes, BatchPath, BoundProvider, FileIndex, MultiFileRunConfig, ProfileRecording,
    ProviderName, ProviderRegistry, QueryPackSpec, RuleSource, SourceFile,
};
use super::{bound_demo, duplicate_body_spec};
use instrumentation::Off;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

fn hosted_limits_schema() -> HostedRelationSchema {
    HostedRelationSchema {
        name: String::from("host.limits"),
        columns: vec![
            HostedColumnSchema::non_null("path", HostedCellType::File),
            HostedColumnSchema::non_null("min_lines", HostedCellType::Number),
        ],
    }
}

fn hosted_limits_table(entries: &[(&str, i64)]) -> HostedTable {
    HostedTable {
        name: String::from("host.limits"),
        columns: vec![String::from("path"), String::from("min_lines")],
        rows: entries
            .iter()
            .map(|&(path, min_lines)| HostedRow {
                cells: vec![
                    HostedCell::File(String::from(path)),
                    HostedCell::Number(min_lines),
                ],
            })
            .collect(),
    }
}

#[test]
fn sdk_hosted_compare_matches_stage_one_file_lines() {
    let provider = bound_demo("demo-provider", Arc::new(AtomicUsize::new(0_usize)));
    let compiled = CompiledMultiFileQuery::compile(
        provider,
        &MultiFileQuerySpec {
            source: String::from(
                "
                compare f in files, lim in \"host.limits\"
                where f.path = lim.path and f.lines >= lim.min_lines;
                emit f.path (actual_lines = f.lines);
                ",
            ),
            hosted_schemas: vec![hosted_limits_schema()],
            params: Vec::new(),
        },
    )
    .expect("compile files+hosted query");
    let mut runner = ProviderRegistry::empty()
        .build_multi_file_runner(compiled, MultiFileRunConfig::single_worker());
    let report = runner
        .run_multi(MultiFileRunRequest {
            files: vec![
                SourceFile {
                    path: BatchPath(String::from("one.txt")),
                    source: BatchBytes(b"single".to_vec()),
                },
                SourceFile {
                    path: BatchPath(String::from("cr.txt")),
                    source: BatchBytes(b"x\ry".to_vec()),
                },
            ],
            hosted_tables: vec![hosted_limits_table(&[
                ("one.txt", 1_i64),
                ("cr.txt", 2_i64),
            ])],
            recording: ProfileRecording::Off,
            rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
        })
        .expect("hosted+files comparison succeeds");
    assert_eq!(report.rejected_files.len(), 0_usize);
    assert_eq!(report.completeness, ComparisonCompleteness::Complete);
    assert_eq!(report.compare_hits.len(), 2_usize);
    assert_eq!(
        report
            .compare_hits
            .iter()
            .map(|hit| (hit.file.as_str(), hit.cells.as_slice()))
            .collect::<Vec<_>>(),
        vec![
            (
                "cr.txt",
                &[(String::from("actual_lines"), HostedCell::Number(2_i64))][..],
            ),
            (
                "one.txt",
                &[(String::from("actual_lines"), HostedCell::Number(1_i64))][..],
            ),
        ],
        "built-in files.lines must match canonical Stage-1 count_logical_lines"
    );
}

#[test]
fn sdk_compare_only_validates_syntax_and_excludes_rejected_files() {
    let opens = Arc::new(AtomicUsize::new(0_usize));
    let provider = bound_demo("demo-provider", Arc::clone(&opens));
    let compiled = CompiledMultiFileQuery::compile(
        provider,
        &MultiFileQuerySpec {
            source: String::from(
                "compare f in files, lim in \"host.limits\"
                 where f.path = lim.path and f.lines >= lim.min_lines;
                 emit f.path (actual_lines = f.lines);",
            ),
            hosted_schemas: vec![hosted_limits_schema()],
            params: Vec::new(),
        },
    )
    .expect("compile compare-only query");
    let mut runner = ProviderRegistry::empty()
        .build_multi_file_runner(compiled, MultiFileRunConfig::single_worker());
    let req = MultiFileRunRequest {
        files: vec![
            SourceFile {
                path: BatchPath(String::from("empty.demo")),
                source: BatchBytes(Vec::new()),
            },
            SourceFile {
                path: BatchPath(String::from("valid.demo")),
                source: BatchBytes(b"fn ok { 1 }\nfn two { 2 }".to_vec()),
            },
            SourceFile {
                path: BatchPath(String::from("broken.demo")),
                source: BatchBytes(b"SYNTAX_ERROR".to_vec()),
            },
        ],
        hosted_tables: vec![hosted_limits_table(&[
            ("empty.demo", 0_i64),
            ("valid.demo", 2_i64),
            ("broken.demo", 1_i64),
        ])],
        recording: ProfileRecording::Off,
        rejected_policy: RejectedFilePolicy::ExcludeFromComparison,
    };

    let report = runner
        .run_multi(req.clone())
        .expect("compare-only excludes syntax-rejected files");
    assert_eq!(
        opens.load(Ordering::Relaxed),
        3_usize,
        "compare-only mode must validate every file"
    );
    assert_eq!(report.stats.files_rejected, 2_usize);
    assert_eq!(
        report.completeness,
        ComparisonCompleteness::PartialExcludedRejected {
            excluded_files: 2_usize
        }
    );
    let rejected: Vec<_> = report
        .rejected_files
        .iter()
        .map(|entry| {
            (
                entry.file_index,
                entry.path.0.as_str(),
                entry.diagnostics.len(),
            )
        })
        .collect();
    assert_eq!(
        rejected,
        vec![
            (FileIndex(0_usize), "empty.demo", 1_usize),
            (FileIndex(2_usize), "broken.demo", 1_usize)
        ]
    );
    let hits: Vec<_> = report
        .compare_hits
        .iter()
        .map(|hit| hit.file.as_str())
        .collect();
    assert_eq!(
        hits,
        vec!["valid.demo"],
        "syntax-rejected files must be excluded from files in compare-only mode"
    );

    let refused = runner.run_multi(MultiFileRunRequest {
        rejected_policy: RejectedFilePolicy::FailComparison,
        ..req
    });
    assert_eq!(refused, Err(RunError::IncompleteStageOne));
}

#[test]
fn sdk_rejects_empty_provider_identity_in_sealed_compile() {
    let empty_provider = BoundProvider::new(
        ProviderName(String::from("empty-id-provider")),
        DemoProvider::with_dialect(
            Arc::new(AtomicUsize::new(0_usize)),
            DemoDialect::EmptyIdentity,
        ),
    )
    .expect("valid provider name");

    let single_err = CompiledQuery::compile(
        empty_provider.clone(),
        &QueryPackSpec {
            rules: vec![RuleSource {
                name: String::from("r0"),
                source: String::from("match nm: ident; emit nm;"),
            }],
            settings: Vec::new(),
        },
    )
    .expect_err("empty provider_identity must be rejected by CompiledQuery::compile");
    assert!(
        matches!(single_err, RunError::Compile(_)),
        "expected RunError::Compile for empty provider_identity, got {single_err:?}"
    );

    let multi_err = CompiledMultiFileQuery::compile(empty_provider, &duplicate_body_spec())
        .expect_err("empty provider_identity must be rejected by CompiledMultiFileQuery::compile");
    assert!(
        matches!(multi_err, RunError::Compile(_)),
        "expected RunError::Compile for empty provider_identity, got {multi_err:?}"
    );
}

#[test]
fn sdk_rejects_blank_provider_name_and_disconnected_cartesian_compare() {
    let blank_err = BoundProvider::new(ProviderName(String::from("   ")), DemoProvider::default())
        .expect_err("blank provider name must fail");
    assert!(
        matches!(blank_err, RunError::InvalidSpec(_)),
        "blank provider name must return InvalidSpec"
    );

    let provider = bound_demo("demo-provider", Arc::new(AtomicUsize::new(0_usize)));
    let cartesian_spec = MultiFileQuerySpec {
        source: String::from(
            "
            compare a in files, b in files
            where a.lines > 0 and b.lines > 0;
            emit a.path;
            ",
        ),
        hosted_schemas: Vec::new(),
        params: Vec::new(),
    };
    let compile_err = validate_multi_file_query(&provider, &cartesian_spec, Off)
        .expect_err("disconnected Cartesian compare must be rejected at validation time");
    assert!(
        matches!(compile_err, RunError::Compile(_)),
        "disconnected Cartesian join must fail validate_multi_file_query"
    );
}
