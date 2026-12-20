//! Integration proof that `ryo_query` enters and strictly balances every declared measuring point
//! through the public `ryo_query::factory::new` entry point.

use instrumentation::{Instruments, MeasurementCount, OutcomeName, PointName};
use points::SeededPointsRepo;
use query_fixture::QueryScenario;
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_query::inbound::use_cases::query::errors::QueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, CacheSelection, CorpusSelection, EmptyHeadings, MaxRows, MemorySelection,
    QueryBasisPoints, QueryBatchReport, QueryBuildIdentity, QueryBuildTag, QueryCacheKeepOutcome,
    QueryCacheSnapshot, QueryConfig, QueryHeadingsSelection, QueryMemoryBytes, QueryReport,
    QueryRow, QueryWorkers, RefusalSelection, RunReport, RunRequest, SchedulerSelection,
    SessionReportOutput, SessionReportSelection, UnspannedRefusal,
};
use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::Duration;
use std::{fs, thread};
use tempfile::TempDir;

#[path = "../support/catalog/factory.rs"]
mod catalog;
#[path = "../support/cross_file_parts/factory.rs"]
mod cross_file_parts;
#[path = "../support/integration/fake.rs"]
mod integration;
#[path = "../support/language/fake.rs"]
mod language;
#[path = "../support/loader/factory.rs"]
mod loader;
#[path = "../support/plan/factory.rs"]
mod plan;
#[path = "../support/points/fake.rs"]
mod points;
#[path = "../support/query/fixtures.rs"]
mod query_fixture;
#[path = "../support/snapshots/factory.rs"]
mod snapshots;
#[path = "../support/tables/fake.rs"]
mod tables;
#[path = "../support/visit/factory.rs"]
mod visit;

/// Witness wrapper implementing [`QueryUseCase`] for `entry-traits-witnessed`.
struct Measured<U>(U);

impl<U: QueryUseCase> QueryUseCase for Measured<U> {
    fn query(&self, request: BatchQueryRequest) -> Result<QueryReport, QueryError> {
        self.0.query(request)
    }

    fn query_batch(
        &self,
        requests: ryo_query::inbound::use_cases::query::types::BatchQueryRequests,
    ) -> ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes {
        self.0.query_batch(requests)
    }

    fn query_batch_with_tally(
        &self,
        requests: ryo_query::inbound::use_cases::query::types::BatchQueryRequests,
    ) -> QueryBatchReport<QueryError> {
        self.0.query_batch_with_tally(requests)
    }

    fn rows(&self, request: RunRequest) -> Result<RunReport, QueryError> {
        self.0.rows(request)
    }

    fn check_budget(&self) -> Result<BudgetCheck, QueryError> {
        self.0.check_budget()
    }

    fn session_report(&self) -> SessionReportOutput {
        self.0.session_report()
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, QueryError> {
        self.0.cache_read()
    }

    fn cache_keep(
        &self,
        scopes: ryo_query::inbound::use_cases::query::types::QueryKeptScopes,
    ) -> Result<QueryCacheKeepOutcome, QueryError> {
        self.0.cache_keep(scopes)
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, QueryError> {
        self.0.cache_build_identity()
    }

    fn verify_scheduler(&self) -> Result<(), QueryError> {
        self.0.verify_scheduler()
    }
}

/// Recorded instrumentation event.
#[derive(Clone, Debug, PartialEq, Eq)]
enum RecordedEvent {
    Entered(PointName),
    Left(PointName),
    Answered(PointName, OutcomeName),
}

/// Shared internal recording state with per-thread LIFO nesting validation.
#[derive(Default)]
struct RecordingState {
    events: Vec<RecordedEvent>,
    stacks: Vec<(ThreadId, Vec<PointName>)>,
}

/// Shared recording measurement kit verifying per-thread LIFO nesting for every point.
#[derive(Clone, Default)]
struct TestInstruments(Arc<Mutex<RecordingState>>);

impl TestInstruments {
    /// Returns a snapshot of all recorded events and asserts every thread's stack is empty.
    fn snapshot(&self) -> Vec<RecordedEvent> {
        let guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        for (tid, stack) in &guard.stacks {
            assert!(
                stack.is_empty(),
                "unclosed spans remain on thread {tid:?}: {stack:?}"
            );
        }
        guard.events.clone()
    }
}

impl Instruments for TestInstruments {
    type Start = (ThreadId, PointName);

    fn enter(&self, point: PointName) -> Self::Start {
        let tid = thread::current().id();
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        if let Some((_, stack)) = guard.stacks.iter_mut().find(|(id, _)| *id == tid) {
            stack.push(point);
        } else {
            guard.stacks.push((tid, vec![point]));
        }
        guard.events.push(RecordedEvent::Entered(point));
        (tid, point)
    }

    fn leave(&self, start: Self::Start, _counts: &[MeasurementCount]) {
        let (expected_tid, point) = start;
        let current_tid = thread::current().id();
        assert_eq!(
            current_tid, expected_tid,
            "span {point:?} entered on {expected_tid:?} but left on {current_tid:?}"
        );
        let mut guard = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let top = guard
            .stacks
            .iter_mut()
            .find(|(id, _)| *id == current_tid)
            .and_then(|(_, stack)| stack.pop());
        assert_eq!(
            top,
            Some(point),
            "LIFO nesting violated on {current_tid:?}: expected {point:?}, popped {top:?}"
        );
        guard.events.push(RecordedEvent::Left(point));
    }

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .events
            .push(RecordedEvent::Answered(point, outcome));
    }
}

#[test]
fn unknown_query_mode_cannot_measure_a_different_graph() {
    for mode in ["", "cross_file_glob"] {
        let result = QueryScenario::<(), ()>::prepare(
            mode,
            |_| panic!("unexpected single query"),
            |_| panic!("unexpected query pair"),
        );
        let Err(error) = result else {
            panic!("unexpected query scenario");
        };
        assert_eq!(
            error.to_string(),
            format!("unknown query replay mode {mode:?}")
        );
    }
}

#[test]
fn query_modes_bind_the_expected_recording_graphs() {
    let prepare = |mode| {
        QueryScenario::prepare(mode, std::convert::identity, |label| [label; 2])
            .unwrap_or_else(|err| panic!("known query mode failed: {err}"))
    };
    assert!(matches!(
        prepare("warm_cache"),
        QueryScenario::WarmCache(["replay-warm", "replay-warm"])
    ));
    assert!(matches!(
        prepare("edit_invalidation"),
        QueryScenario::EditInvalidation(["replay-edit", "replay-edit"])
    ));
    assert!(matches!(
        prepare("refusal"),
        QueryScenario::Refusal("replay-refusal")
    ));
    assert!(matches!(
        prepare("cross_file_globs"),
        QueryScenario::CrossFileGlobs("replay-cross")
    ));
}

/// Builds a disk-backed `QueryUseCase` wired through `ryo_query::factory::new` sharing `kit`.
fn build_query_use_case(
    repo_dir: &Path,
    cache_dir: &Path,
    build: &str,
    memory: MemorySelection,
    kit: &TestInstruments,
) -> Measured<impl QueryUseCase> {
    let config = QueryConfig {
        cache: CacheSelection::FileExplicit {
            directory: cache_dir.to_path_buf(),
            build: QueryBuildTag(build.to_owned()),
        },
        corpus: CorpusSelection::Disk {
            root: points::root_path(repo_dir),
            beside: Vec::new(),
            skipped_directories: Vec::new(),
        },
        memory,
        scheduler: SchedulerSelection::Rayon(QueryWorkers(2_u32)),
        session_report: SessionReportSelection::CheckSessionLine,
        ..QueryConfig::default()
    };
    let (uc, _scans) = integration::build_scripted_use_case(
        loader::load(kit.clone()),
        true,
        |path, len| {
            // Brief pause lets a second Rayon worker claim its shard off the owner thread
            // deterministically so `scheduler.off_owner_job` is always exercised under CPU load.
            thread::sleep(Duration::from_millis(5));
            integration::byte_length_answer(path, len)
        },
        config,
        RefusalSelection::from(UnspannedRefusal),
        QueryHeadingsSelection::from(EmptyHeadings),
        kit.clone(),
    );
    Measured(uc)
}

/// Exercises `QueryUseCase::rows` on both within-budget and over-budget paths.
fn exercise_rows_points(
    repo_dir: &Path,
    cache_dir: &Path,
    seeded: &SeededPointsRepo,
    kit: &TestInstruments,
) {
    let rows_ok_uc = build_query_use_case(
        repo_dir,
        cache_dir,
        "points-rows-build",
        MemorySelection::SysinfoFractionBps(QueryBasisPoints(9999_u16)),
        kit,
    );
    assert!(
        matches!(rows_ok_uc.check_budget(), Ok(BudgetCheck::Fits)),
        "resident memory fits under 99.99% host budget"
    );
    let rows_ok = rows_ok_uc.rows(seeded.local_rows_request(repo_dir, MaxRows::from(2_usize)));
    assert!(rows_ok.is_ok(), "rows within budget succeeds");

    let rows_over_uc = build_query_use_case(
        repo_dir,
        cache_dir,
        "points-rows-over",
        MemorySelection::Fixed {
            budget: Ok(QueryMemoryBytes(100_u64)),
            resident: Ok(QueryMemoryBytes(500_u64)),
        },
        kit,
    );
    let over_err = rows_over_uc.rows(seeded.local_rows_request(repo_dir, MaxRows::from(5_usize)));
    assert!(
        matches!(over_err, Err(QueryError::MemoryBudgetExceeded { .. })),
        "rows over budget returns MemoryBudgetExceeded"
    );
}

/// Collects every `const *POINT*` byte-string literal declared under `src/**/constants.rs`.
fn discover_declared_point_literals() -> Result<BTreeSet<String>, String> {
    fn walk(dir: &Path, out: &mut BTreeSet<String>) -> Result<(), String> {
        let entries = fs::read_dir(dir)
            .map_err(|err| format!("read src directory {}: {err}", dir.display()))?;
        for entry in entries {
            let entry = entry.map_err(|err| format!("dir entry: {err}"))?;
            let path = entry.path();
            if path.is_dir() {
                walk(&path, out)?;
            } else if path.file_name().and_then(|name| name.to_str()) == Some("constants.rs") {
                let text = fs::read_to_string(&path)
                    .map_err(|err| format!("read {}: {err}", path.display()))?;
                for stmt in text.split(';') {
                    let compact = stmt.replace('\n', " ");
                    let Some((_, after_const)) = compact.split_once("const ") else {
                        continue;
                    };
                    let Some((ident, rhs)) = after_const.split_once(':') else {
                        continue;
                    };
                    let name = ident.trim();
                    if (name.starts_with("POINT_") || name.ends_with("_POINT"))
                        && let Some((_, after_b)) = rhs.split_once("b\"")
                        && let Some((literal, _)) = after_b.split_once('"')
                    {
                        let _inserted = out.insert(literal.to_owned());
                    }
                }
            } else {
                // Non-constants source file; skip.
            }
        }
        Ok(())
    }
    let src_dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut found = BTreeSet::new();
    walk(&src_dir, &mut found)?;
    assert!(
        !found.is_empty(),
        "must discover declared POINT constants under src/"
    );
    Ok(found)
}

/// Verifies every declared measuring point was entered and strictly balanced (LIFO per thread).
fn assert_all_points_entered_and_balanced(kit: &TestInstruments) -> Result<(), String> {
    let expected_points = discover_declared_point_literals()?;
    let events = kit.snapshot();
    let mut enters: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut leaves: BTreeMap<&'static str, usize> = BTreeMap::new();
    for event in &events {
        match *event {
            RecordedEvent::Entered(point) => {
                *enters.entry(<&'static str>::from(point)).or_insert(0_usize) += 1_usize;
            }
            RecordedEvent::Left(point) => {
                *leaves.entry(<&'static str>::from(point)).or_insert(0_usize) += 1_usize;
            }
            RecordedEvent::Answered(_, _) => {}
        }
    }

    for name in &expected_points {
        let entered = enters.get(name.as_str()).copied().unwrap_or(0_usize);
        let left = leaves.get(name.as_str()).copied().unwrap_or(0_usize);
        assert!(
            entered > 0_usize,
            "declared measuring point {name:?} was never entered"
        );
        assert_eq!(
            entered, left,
            "measuring point {name:?} had unbalanced enter ({entered}) vs leave ({left})"
        );
    }
    for (point, entered) in &enters {
        let left = leaves.get(point).copied().unwrap_or(0_usize);
        assert_eq!(
            *entered, left,
            "recorded measuring point {point:?} had unbalanced enter ({entered}) vs leave ({left})"
        );
    }
    Ok(())
}

/// Verifies warm cache replay outcomes (`cache.read=loaded`, `query.query.kept=found`, zero `query.query.job`).
fn assert_warm_cache_hit_outcomes(
    repo_dir: &Path,
    cache_dir: &Path,
    seeded: &SeededPointsRepo,
    cold_rows: &[QueryRow],
) -> Result<(), String> {
    let warm_kit = TestInstruments::default();
    let uc2 = build_query_use_case(
        repo_dir,
        cache_dir,
        "points-test-build",
        MemorySelection::SysinfoUnbounded,
        &warm_kit,
    );
    let warm_report = uc2
        .query(seeded.valid_disk_request(repo_dir))
        .map_err(|err| format!("warm query must succeed: {err}"))?;
    assert_eq!(
        warm_report.rows, cold_rows,
        "warm query must return exact same rows as cold query"
    );
    let warm_events = warm_kit.snapshot();
    let calls = |name: &str| {
        warm_events
            .iter()
            .filter(|ev| {
                matches!(ev, RecordedEvent::Entered(point) if <&'static str>::from(*point) == name)
            })
            .count()
    };
    assert_eq!(
        calls("query.merge_overlays"),
        1_usize,
        "warm hits still resolve the file inventory"
    );
    for point in ["query.project_digest", "query.scope_key"] {
        assert_eq!(
            calls(point),
            1_usize,
            "warm cache lookup must derive {point} once"
        );
    }
    for point in [
        "query.partition_compatible_groups",
        "query.build_routed_shards_with_keeping",
        "query.decode_slot_answers",
    ] {
        assert_eq!(calls(point), 0_usize, "warm cache hit must bypass {point}");
    }
    assert!(
        warm_events.iter().any(|ev| matches!(
            ev,
            RecordedEvent::Answered(point, outcome)
                if <&'static str>::from(*point) == "cache.read"
                    && <&'static str>::from(*outcome) == "loaded"
        )),
        "warm hit must record cache.read=loaded"
    );
    assert!(
        warm_events.iter().any(|ev| matches!(
            ev,
            RecordedEvent::Answered(point, outcome)
                if <&'static str>::from(*point) == "query.query.kept"
                    && <&'static str>::from(*outcome) == "found"
        )),
        "warm hit must record query.query.kept=found"
    );
    assert!(
        !warm_events.iter().any(|ev| matches!(
            ev,
            RecordedEvent::Entered(point) if <&'static str>::from(*point) == "query.query.job"
        )),
        "warm hit must enter zero query.query.job spans"
    );
    Ok(())
}

#[test]
fn every_declared_measuring_point_is_entered_and_strictly_balanced() -> Result<(), String> {
    let kit = TestInstruments::default();
    let repo_dir = TempDir::new().map_err(|err| format!("repo tempdir: {err}"))?;
    let cache_dir = TempDir::new().map_err(|err| format!("cache tempdir: {err}"))?;
    let seeded = points::seed_points_repo(repo_dir.path())?;

    let uc1 = build_query_use_case(
        repo_dir.path(),
        cache_dir.path(),
        "points-test-build",
        MemorySelection::SysinfoUnbounded,
        &kit,
    );
    let cold_report = uc1
        .query(seeded.valid_disk_request(repo_dir.path()))
        .map_err(|err| format!("cold query failed: {err}"))?;
    assert!(!cold_report.rows.is_empty(), "cold query emits rows");
    assert!(
        matches!(uc1.session_report(), SessionReportOutput::Line(_)),
        "check_session_line emits a cumulative session report line"
    );

    assert_warm_cache_hit_outcomes(
        repo_dir.path(),
        cache_dir.path(),
        &seeded,
        &cold_report.rows,
    )?;

    fs::write(repo_dir.path().join("b.txt"), "edited file content!\n")
        .map_err(|err| format!("write edited b.txt: {err}"))?;
    let uc3 = build_query_use_case(
        repo_dir.path(),
        cache_dir.path(),
        "points-test-build",
        MemorySelection::SysinfoUnbounded,
        &kit,
    );
    let edited_report = uc3
        .query(seeded.valid_disk_request(repo_dir.path()))
        .map_err(|err| format!("edited query succeeds: {err}"))?;
    assert_ne!(
        edited_report.rows, cold_report.rows,
        "edited file must recompute updated rows"
    );

    let listed = uc3.query(seeded.listed_glob_request(
        repo_dir.path(),
        vec!["a.txt", "b.txt"],
        vec!["*.txt".to_owned()],
    ));
    assert!(
        listed.is_ok(),
        "listed + glob request exercises corpus.stat and path_globs.{{parse,compile,select}}"
    );

    assert!(
        matches!(
            uc3.query(seeded.broken_disk_request(repo_dir.path())),
            Err(QueryError::Unrunnable { .. })
        ),
        "broken rule refuses via RefusalOutboundPort"
    );

    exercise_rows_points(repo_dir.path(), cache_dir.path(), &seeded, &kit);
    assert_all_points_entered_and_balanced(&kit)
}
