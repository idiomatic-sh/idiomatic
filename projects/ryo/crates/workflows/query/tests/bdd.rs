//! Acceptance runner for `ryo_query` Cucumber features.

use ::cargo_metadata::{Error as MetadataError, MetadataCommand};
use ::cucumber::World;
use ::cucumber::feature::Ext;
use ::cucumber::gherkin::{Feature, GherkinEnv};
use ::cucumber::writer::Stats;
use ::std::path::PathBuf;
use bdd::BddRowsQueries;
use instrumentation::recording::Recorder;
use programs_load::IntegrationProgramsLoad;
use ryo_language::author::types::{Bytes, GivenProjectInventory};
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase as _;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, CorpusSelection, ExecutableMode, MaxRows, MemoryFile,
    MemorySelection, QueryBuildTag, QueryConfig, QueryDiagnostic, QueryHeadingsSelection,
    QueryMemoryBytes, QueryReport, QueryRow, RefusalAttribution, RefusalSelection, RunReport,
    RunRequest, SchedulerSelection,
};
use ryo_table::table::types::ColumnName;
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::{Arc, Mutex, PoisonError};
use tempfile::TempDir;

#[path = "support/bdd/fake.rs"]
mod bdd;
#[path = "support/catalog/factory.rs"]
mod catalog;
#[path = "support/cross_file_parts/factory.rs"]
mod cross_file_parts;
#[path = "support/integration/fake.rs"]
mod integration;
#[path = "support/language/fake.rs"]
mod language;
#[path = "support/plan/factory.rs"]
mod plan;
#[path = "support/programs_load/fake.rs"]
mod programs_load;
#[path = "../src/inbound/use_cases/query/acceptance.rs"]
mod query;
#[path = "support/snapshots/factory.rs"]
mod snapshots;
#[path = "support/tables/fake.rs"]
mod tables;
#[path = "support/visit/factory.rs"]
mod visit;

/// Scripted per-file scan mode for BDD scenarios.
#[derive(Clone, Copy, Debug, Default)]
enum BddScanMode {
    /// Emit one numeric row per scanned file carrying its byte length (or `rows_per_file` rows).
    #[default]
    EmitRows,
    /// Report `RuleAnswer::SyntaxRejected` on `a.txt` and a partial unknown on other files.
    SyntaxRejectedAndPartial,
}

/// Cucumber world shared across unified `query` acceptance steps.
#[derive(Debug, Default, World)]
struct Behavior {
    /// Staged batch query requests.
    query_requests: Vec<BatchQueryRequest>,
    /// Results returned from the last `QueryUseCase::query` call.
    query_results: Vec<Result<QueryReport, QueryError>>,
    /// Emitted rows captured during the cold priming run.
    cold_rows: Vec<QueryRow>,
    /// Shared temporary cache directory across cold and warm reruns.
    cache_dir: Option<TempDir>,
    /// Whether the cache adapter should fail every lookup/store call.
    unreadable_cache: bool,
    /// Whether the scheduler adapter should reject pool construction.
    fail_scheduler: bool,
    /// Optional spanned refusal returned by the refusal hook.
    spanned_refusal: Option<RefusalAttribution>,
    /// Scripted per-file scan behavior for the active scenario.
    scan_mode: BddScanMode,
    /// Number of program load calls observed during the last run.
    last_load_calls: usize,
    /// Number of per-file scan calls observed during the last run.
    last_scan_calls: usize,
    /// In-memory file paths staged for `QueryUseCase::rows`.
    rows_files: Vec<String>,
    /// Number of rows emitted per scanned file in `rows` scenarios.
    rows_per_file: usize,
    /// Scripted memory budget probe result for `rows` scenarios.
    rows_budget: Option<Result<u64, String>>,
    /// Scripted resident memory probe result for `rows` scenarios.
    rows_resident: Option<Result<u64, String>>,
    /// Staged queries for `QueryUseCase::rows`.
    rows_queries: BddRowsQueries,
    /// Scripted heading resolution outcomes for `rows` scenarios.
    rows_headings: Vec<Result<Vec<ColumnName>, String>>,
    /// Row display limit for `QueryUseCase::rows`.
    rows_limit: MaxRows,
    /// Result captured from `QueryUseCase::rows`.
    rows_result: Option<Result<RunReport, QueryError>>,
    /// Count of `query.rows.memory` point calls recorded during `rows`.
    rows_memory_budget_calls: usize,
}

/// Runs `world.query_requests` through a freshly built `QueryUseCase` via `ryo_query::factory::new`.
fn bdd_query_run(world: &mut Behavior) -> Result<(), String> {
    let rec = Recorder::default();
    if world.cache_dir.is_none() {
        world.cache_dir = Some(TempDir::new().map_err(|err| format!("bdd cache dir: {err}"))?);
    }
    let cache_dir = world
        .cache_dir
        .as_ref()
        .ok_or_else(|| "bdd cache dir missing".to_owned())?;
    let cache = if world.unreadable_cache {
        CacheSelection::FileUnavailable {
            directory: cache_dir.path().to_path_buf(),
            failure: QueryDiagnostic("cache store unreadable".to_owned()),
        }
    } else {
        CacheSelection::FileExplicit {
            directory: cache_dir.path().to_path_buf(),
            build: QueryBuildTag("bdd-cache-build".to_owned()),
        }
    };
    let scheduler = if world.fail_scheduler {
        SchedulerSelection::Unavailable(QueryDiagnostic("scheduler unavailable".to_owned()))
    } else {
        SchedulerSelection::Sequential
    };
    let refusal_attr = world
        .spanned_refusal
        .clone()
        .unwrap_or(RefusalAttribution::Unspanned);
    let refusal = if world.spanned_refusal.is_some() {
        RefusalSelection::Custom
    } else {
        RefusalSelection::Unspanned
    };
    let config = QueryConfig {
        cache,
        scheduler,
        refusal,
        ..QueryConfig::default()
    };
    let mode = world.scan_mode;
    let loader = IntegrationProgramsLoad::new();
    let loads = Arc::clone(&loader.calls);
    let (uc, scans) = integration::build_scripted_use_case(
        loader,
        false,
        move |path, len| match mode {
            BddScanMode::EmitRows => integration::byte_length_answer(path, len),
            BddScanMode::SyntaxRejectedAndPartial => bdd::syntax_or_partial_answer(path, len),
        },
        config,
        move |_, _| refusal_attr.clone(),
        |_| Ok(Vec::new()),
        rec,
    );
    world.query_results = uc.query_batch(world.query_requests.clone());
    world.last_load_calls = loads.load(Ordering::SeqCst);
    world.last_scan_calls = scans.load(Ordering::SeqCst);
    Ok(())
}

/// Runs `world.rows_queries` through a freshly built `QueryUseCase` via `ryo_query::factory::new`.
fn bdd_rows_run(world: &mut Behavior) -> Result<(), String> {
    let rec = Recorder::default();
    let rows_per_file = world.rows_per_file;
    let files: Vec<MemoryFile> = world
        .rows_files
        .iter()
        .map(|path| MemoryFile {
            path: bdd::file_path(path),
            data: Bytes::from(b"hello\n".to_vec()),
            permission: ExecutableMode::PosixNotExecutable,
        })
        .collect();
    let memory = MemorySelection::Fixed {
        budget: world
            .rows_budget
            .clone()
            .unwrap_or_else(|| Err("unset".to_owned()))
            .map(QueryMemoryBytes)
            .map_err(QueryDiagnostic),
        resident: world
            .rows_resident
            .clone()
            .unwrap_or(Ok(0_u64))
            .map(QueryMemoryBytes)
            .map_err(QueryDiagnostic),
    };
    let headings = Mutex::new(VecDeque::from(
        world
            .rows_headings
            .iter()
            .cloned()
            .map(|res| res.map_err(QueryDiagnostic))
            .collect::<Vec<_>>(),
    ));
    let config = QueryConfig {
        cache: CacheSelection::Memory,
        corpus: CorpusSelection::Memory {
            files,
            inventory: GivenProjectInventory::default(),
        },
        memory,
        headings: QueryHeadingsSelection::Custom,
        ..QueryConfig::default()
    };
    let (uc, _scans) = integration::build_scripted_use_case(
        IntegrationProgramsLoad::new(),
        false,
        move |_path, _len| bdd::fixed_rows_answer(rows_per_file),
        config,
        |_, _| RefusalAttribution::Unspanned,
        move |_| {
            headings
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .pop_front()
                .unwrap_or(Ok(Vec::new()))
        },
        rec.clone(),
    );
    let result = uc.rows(RunRequest {
        root: PathBuf::from("/repo"),
        queries: world.rows_queries.0.clone(),
        limit: world.rows_limit,
    });
    let snapshot = rec
        .snapshot()
        .map_err(|err| format!("balanced bdd spans: {err:?}"))?;
    let mem_calls: u64 = snapshot
        .threads
        .values()
        .filter_map(|thread| thread.points.get("query.rows.memory"))
        .map(|point| point.calls)
        .sum();
    world.rows_memory_budget_calls = usize::try_from(mem_calls).unwrap_or(usize::MAX);
    world.rows_result = Some(result);
    Ok(())
}

/// The colocated acceptance features of this crate, sorted.
fn features() -> Result<Vec<PathBuf>, MetadataError> {
    let tests = MetadataCommand::new()
        .manifest_path(::std::concat!(
            ::std::env!("CARGO_MANIFEST_DIR"),
            "/Cargo.toml"
        ))
        .no_deps()
        .other_options(::std::vec!["--offline".into(), "--locked".into()])
        .exec()?
        .workspace_root
        .join(::std::file!())
        .with_file_name("");
    let inbound = tests.with_file_name("src").join("inbound");
    let mut features = Vec::new();
    for namespace in ["use_cases", "contracts"] {
        let owners = inbound.join(namespace);
        if !owners.is_dir() {
            continue;
        }
        for owner in std::fs::read_dir(owners)? {
            let owner = owner?.path();
            if owner.is_dir() {
                features.push(owner.join("acceptance.feature"));
            }
        }
    }
    features.retain(|path| {
        path.extension()
            .is_some_and(|extension| extension == "feature")
    });
    features.sort();
    Ok(features)
}

/// Fails unless every feature parses, every scenario and outline carries exactly one case word,
/// and the features state a success and a refusal.
fn check(features: &[PathBuf]) -> Vec<usize> {
    ::std::assert!(!features.is_empty(), "no acceptance features discovered");
    let parsed = features
        .iter()
        .map(|feature| Feature::parse_path(feature, GherkinEnv::default()).map_err(Box::new))
        .collect::<Result<Vec<_>, _>>();
    ::std::assert!(parsed.is_ok(), "every feature parses");
    let scenarios = parsed
        .iter()
        .flatten()
        .flat_map(|feature| {
            feature
                .scenarios
                .iter()
                .chain(feature.rules.iter().flat_map(|rule| rule.scenarios.iter()))
        })
        .collect::<Vec<_>>();
    ::std::assert!(
        scenarios.iter().all(|scenario| !scenario.steps.is_empty()),
        "every scenario has executable steps"
    );
    ::std::assert!(
        scenarios.iter().all(|scenario| {
            (!::std::matches!(
                scenario.keyword.as_str(),
                "Scenario Outline" | "Scenario Template"
            ) || !scenario.examples.is_empty())
                && scenario.examples.iter().all(|examples| {
                    examples
                        .table
                        .as_ref()
                        .is_some_and(|table| table.rows.len() > 1)
                })
        }),
        "every outline and Examples table has a data row"
    );
    let words = ["succeeds", "refuses", "fails", "rejects"];
    let one_word_each = scenarios.iter().all(|scenario| {
        scenario
            .tags
            .iter()
            .filter(|tag| words.contains(&tag.as_str()))
            .count()
            == 1
    });
    ::std::assert!(
        one_word_each,
        "every scenario and outline carries exactly one of @succeeds, @refuses, @fails, @rejects"
    );
    for word in ["succeeds", "refuses"] {
        let stated = scenarios
            .iter()
            .any(|scenario| scenario.tags.iter().any(|tag| tag == word));
        ::std::assert!(stated, "the features have a @{word} scenario");
    }
    parsed
        .iter()
        .flatten()
        .map(|source| {
            let expanded = Ext::expand_examples(source.clone());
            ::std::assert!(expanded.is_ok(), "every outline expands");
            expanded
                .iter()
                .map(|feature| {
                    let background = feature
                        .background
                        .as_ref()
                        .map_or(0, |setup| setup.steps.len());
                    let direct: usize = feature
                        .scenarios
                        .iter()
                        .map(|scenario| scenario.steps.len() + background)
                        .sum();
                    let rules: usize = feature
                        .rules
                        .iter()
                        .map(|rule| {
                            let rule_background = background
                                + rule
                                    .background
                                    .as_ref()
                                    .map_or(0, |setup| setup.steps.len());
                            rule.scenarios
                                .iter()
                                .map(|scenario| scenario.steps.len() + rule_background)
                                .sum::<usize>()
                        })
                        .sum();
                    ::std::assert!(direct + rules > 0, "every feature has executable scenarios");
                    direct + rules
                })
                .sum()
        })
        .collect()
}

/// Runs one feature, failing on a skipped step, on a failed step and when no step passed.
async fn run(feature: PathBuf, expected_steps: usize) {
    let result = <Behavior as World>::cucumber()
        .with_default_cli()
        .fail_on_skipped()
        .run(feature)
        .await;
    let failed = Stats::<Behavior>::execution_has_failed(&result);
    let some_passed = Stats::<Behavior>::passed_steps(&result) != 0;
    ::std::assert!(!failed, "a step failed or was skipped");
    ::std::assert!(some_passed, "no step passed");
    ::std::assert_eq!(
        Stats::<Behavior>::passed_steps(&result),
        expected_steps,
        "every discovered scenario and example must execute"
    );
}

#[::tokio::main(flavor = "current_thread")]
async fn main() -> Result<(), MetadataError> {
    let features = features()?;
    let expected = check(&features);
    for (feature, expected_steps) in features.into_iter().zip(expected) {
        run(feature, expected_steps).await;
    }
    Ok(())
}
