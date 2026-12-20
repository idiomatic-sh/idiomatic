//! End-to-end integration tests for `idiomatic-sh-ryo-sdk` (`ryo::query::*`).
use core::num::NonZeroUsize;
use fixtures::{
    DemoFunctionItem, DemoWalk, DemoWorker, NoopProjectEngine, OBSERVED_MANIFEST_PATH,
    PARTIAL_SYNTAX_MARKER, RecordingInstruments, RecordingReport,
};
use instrumentation::Off as InstrumentsOff;
use ryo::query::report::SessionReportBytes;
use ryo::query::{
    Attribution, BasisPoints, ByteOffset, CacheAdapter, CaseSource, Cell, ClosedInventory,
    ColumnName, Corpus, CorpusListing, ExecutablePermission, FilePath, GivenProjectInventory,
    HostCell, HostColumnName, HostKind, HostNumber, HostRelation, HostRelationName, HostRow,
    HostText, HostedColumn, LanguageBuild, LanguageName, LanguageRegistrations, Line, LineColumn,
    LintEntryServicePort, Linter, MemoryBudget, MemoryBytes, NamedQuery, ObservationBinding,
    ObservationName, OperatorName, PathList, Place, Port, ProducerSelection,
    ProjectAuthorityInputs, ProjectSearchScope, QueryApplicability, QueryBundleError,
    QueryBundleSchema, QueryCatalogSchema, QueryError, QueryModuleCatalog, QueryModuleSchema,
    QueryModuleSource, QueryRequest, QuerySpan, QueryTextSchema, QueryView, RefusalMessage,
    RefusedKind, RefusedQuery, RegistrationError, ReportAdapter, RepositorySource, RowLimit,
    RowsError, RuleId, RuleIdSchema, RunRequest, Runner, RyoQlQuery, SkipReason, Skipped, Slot,
    SourceLanguage, SourceText, StepCount, ValidateEntryServicePort as _, ValidateError,
    ValidateRequest, Validator, WorkerCount, WorkerPool, Workers,
};
use ryo::query::{LanguageBundle as _, LinterCache, LinterPool};
use ryo_validate::inbound::use_cases::validate::errors::ValidateError as CoreValidateError;
use ryo_validate::inbound::use_cases::validate::interface::ValidateUseCase;
use ryo_validate::inbound::use_cases::validate::types::{
    ValidateReport as CoreValidateReport, ValidateRequest as CoreValidateRequest,
};
use std::collections::BTreeMap;
#[cfg(unix)]
use std::ffi::OsStr;
#[cfg(windows)]
use std::ffi::OsString;
use std::fs;
use std::io::{Error as IoError, ErrorKind};
#[cfg(unix)]
use std::os::unix::ffi::OsStrExt as _;
#[cfg(windows)]
use std::os::windows::ffi::OsStringExt as _;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::Duration;

mod fixtures;

/// Builds a `RyoQlQuery` from raw source text.
fn query_of(text: &str) -> Result<RyoQlQuery, QueryBundleError> {
    RyoQlQuery::try_from(QueryTextSchema::from(String::from(text)))
}

/// Builds a `RuleId` from raw text.
fn rule_id(text: &str) -> Result<RuleId, String> {
    RuleId::try_from(RuleIdSchema::from(String::from(text))).map_err(|err| err.to_string())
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

/// Builds a single-rule in-memory `QueryRequest` with `sources`.
fn given_request(
    root: &Path,
    id: RuleId,
    query: RyoQlQuery,
    sources: Vec<CaseSource>,
) -> QueryRequest {
    let mut req = walked_request(root, id, query);
    req.corpus = Corpus::Given(sources);
    req
}

/// Query selecting every `function` row emitted by `DemoWalk` / `BetaWalk`.
const FUNCTION_QUERY: &str =
    "let f = select name, file, span from \"function\";\nemit f subject \"file\" key(\"span\");";

/// Query selecting every walked `filesystem.file` path.
const FILES_QUERY: &str =
    "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");";

/// Cross-file query selecting project `file-package` rows emitted by `ObservingProjectEngine`.
const FILE_PACKAGE_QUERY: &str =
    "let p = select path, package from \"file-package\";\nemit p subject \"path\" key(\"path\");";

#[test]
fn a_violation_is_reported_with_its_file_and_its_place() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("sample.demo"), "intro\n  fn_bad  other\n").expect("write demo");

    let linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo registrations"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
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
fn multi_worker_rayon_pool_is_deterministic_across_repeated_runs_and_matches_host_parallelism() {
    let dir = tempfile::tempdir().expect("tempdir");
    for idx in 0_usize..8_usize {
        fs::write(
            dir.path().join(format!("mod_{idx}.demo")),
            format!("fn_alpha_{idx}\nfn_beta_{idx}\n"),
        )
        .expect("write demo file");
    }

    let host_cpus = std::thread::available_parallelism().map_or(1_usize, NonZeroUsize::get);
    let host_expected = WorkerCount::from(u32::try_from(host_cpus).unwrap_or(u32::MAX));

    let default_worker_pool = WorkerPool::default_with(InstrumentsOff);
    default_worker_pool.verify().expect("default rayon pool");
    assert_eq!(
        default_worker_pool.workers(),
        host_expected,
        "default_with must report actual host parallelism"
    );

    let clamped_pool = WorkerPool::from(Workers(NonZeroUsize::new(4096_usize).expect("non-zero")));
    assert_eq!(
        clamped_pool.workers(),
        host_expected,
        "From<Workers> must clamp oversized counts to host CPU count"
    );

    let one = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::from(Workers(NonZeroUsize::new(1_usize).expect("non-zero"))),
        CacheAdapter::off(),
    );
    let four = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::from(Workers(NonZeroUsize::new(4_usize).expect("non-zero"))),
        CacheAdapter::off(),
    );
    let default_linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        default_worker_pool,
        CacheAdapter::off(),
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
    let report_default = default_linter.lint(vec![req.clone()])[0]
        .as_ref()
        .expect("default-pool report")
        .clone();

    assert_eq!(report_one.rows.len(), 16_usize);
    assert_eq!(report_one.rows, report_default.rows);

    // Run 10 consecutive rounds on the 4-worker pool to assert deterministic emission order.
    for round in 0_usize..10_usize {
        let report_four = four.lint(vec![req.clone()])[0]
            .as_ref()
            .expect("4-worker report")
            .clone();
        assert_eq!(
            report_four.rows, report_one.rows,
            "4-worker output diverged on round {round}"
        );
    }
}

#[test]
fn worker_pool_executes_scan_and_cross_file_jobs_with_exact_counts() {
    let scan_dir = tempfile::tempdir().expect("tempdir");
    fs::write(scan_dir.path().join("a.demo"), "fn_one").expect("write a");
    fs::write(scan_dir.path().join("b.demo"), "fn_two").expect("write b");

    // Per-file scan with exact owner and spread call counts.
    let scan_kit = RecordingInstruments::default();
    let pool = WorkerPool::with_workers(
        Workers(NonZeroUsize::new(2_usize).expect("non-zero")),
        scan_kit.clone(),
    );
    let linter = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::new(scan_kit.clone())).expect("demo"),
        pool,
        CacheAdapter::off(),
        ReportAdapter::off(),
    );
    let mut req = walked_request(
        scan_dir.path(),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    if let Some(rule) = req.rules.values_mut().next() {
        rule.include
            .push(fixtures::glob_of("**/*.demo").expect("valid glob"));
    }
    let answers = linter.lint(vec![req]);
    let report = answers[0].as_ref().expect("lint succeeds");
    assert_eq!(report.rows.len(), 2_usize);
    assert_eq!(
        scan_kit.count_completed("scheduler.on_owner"),
        1_usize,
        "exact owner call count for one round"
    );
    assert_eq!(
        scan_kit.count_completed("scheduler.spread"),
        1_usize,
        "exact spread call count for file scan"
    );
    assert_eq!(
        scan_kit.count_completed("scheduler.job"),
        2_usize,
        "exact job count for two claimed files"
    );

    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.demo"), "fn_one").expect("write a");
    fs::write(dir.path().join("b.demo"), "fn_two").expect("write b");
    fs::create_dir_all(dir.path().join("pkg")).expect("mkdir pkg");
    let manifest_path = dir.path().join(OBSERVED_MANIFEST_PATH);
    if let Some(parent) = manifest_path.parent() {
        fs::create_dir_all(parent).expect("create manifest dir");
    }
    fs::write(manifest_path, "manifest").expect("write manifest");

    // Closed cross-file query with two independent groups: `CacheAdapter::off()` fans out across
    // both workers (`shards_in == 2`), while `CacheAdapter::at()` caps `closed_workers` to 1
    // (`shards_in == 1`) on the exact same 2-worker Rayon pool.
    let cf_kit = RecordingInstruments::default();
    let cf_linter = Linter::instrumented(
        fixtures::observing_demo_registrations(cf_kit.clone()).expect("observing demo"),
        WorkerPool::with_workers(
            Workers(NonZeroUsize::new(2_usize).expect("non-zero")),
            cf_kit.clone(),
        ),
        CacheAdapter::off(),
        ReportAdapter::off(),
    );
    let mut cf_req = walked_request(
        dir.path(),
        rule_id("pkg-files").expect("rule id"),
        query_of(FILE_PACKAGE_QUERY).expect("query"),
    );
    let _old = cf_req.rules.insert(
        rule_id("pkg-files-filtered").expect("rule id"),
        NamedQuery {
            query: query_of(
                "let p = select path, package from \"file-package\" where package != \"none\";\nemit p subject \"path\" key(\"path\");",
            )
            .expect("filtered cross-file query"),
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: vec![fixtures::glob_of("**/*.demo").expect("glob")],
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );
    let cf_report = cf_linter.lint(vec![cf_req.clone()])[0]
        .as_ref()
        .expect("cross-file lint succeeds")
        .clone();
    assert_eq!(cf_report.rows.len(), 4_usize);
    assert_eq!(
        cf_kit.count_completed("scheduler.on_owner"),
        1_usize,
        "exact owner call count for cross-file round"
    );
    assert_eq!(
        cf_kit.count_completed("scheduler.spread"),
        2_usize,
        "pooled cross-file spread must run both scan and cross-file spreads"
    );
    assert_eq!(
        cf_kit.sum_count("query.spread.cross_file", "shards_in"),
        2_u64,
        "CacheAdapter::off() allows 2 cross-file shards on a 2-worker pool"
    );

    // With `CacheAdapter::at`, cross-file lint persists, caps closed-project shards to 1, and
    // produces identical findings.
    let disk_kit = RecordingInstruments::default();
    let disk_store = dir.path().join(".ryo-disk-cache");
    let disk_linter = Linter::instrumented(
        fixtures::observing_demo_registrations(disk_kit.clone()).expect("observing demo"),
        WorkerPool::with_workers(
            Workers(NonZeroUsize::new(2_usize).expect("non-zero")),
            disk_kit.clone(),
        ),
        CacheAdapter::at(disk_store),
        ReportAdapter::off(),
    );
    let disk_report = disk_linter.lint(vec![cf_req])[0]
        .as_ref()
        .expect("disk-cached cross-file lint succeeds")
        .clone();
    assert_eq!(disk_report.rows.len(), 4_usize);
    assert_eq!(
        disk_kit.count_completed("scheduler.on_owner"),
        1_usize,
        "disk-cached round must still enter owner once"
    );
    assert_eq!(
        disk_kit.sum_count("query.spread.cross_file", "shards_in"),
        1_u64,
        "DiskStore limits closed_workers to 1 even with 2 cross-file groups on a 2-worker pool"
    );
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
        rule.include
            .push(fixtures::glob_of("**/*.demo").expect("valid glob"));
    }

    let cold_kit = RecordingInstruments::default();
    let cold_tally = RecordingReport::default();
    let first = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::new(cold_kit.clone())).expect("demo"),
        WorkerPool::current_thread(cold_kit.clone()),
        CacheAdapter::at_with(store_dir.clone(), cold_kit.clone()),
        ReportAdapter::custom(cold_tally.clone()),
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
    let cold_outcomes = cold_kit.take_outcomes();
    assert!(
        cold_outcomes.contains(&(String::from("query.query.kept"), String::from("missing"))),
        "cold run must miss cache: {cold_outcomes:?}"
    );
    assert_eq!(
        usize::from(cold_tally.snapshot()[0].files),
        1_usize,
        "cold run must parse 1 file"
    );

    // Publication finished synchronously before `lint` returned: a second linter sees the warm
    // store while `first` is still alive, with ZERO files parsed and `cache.read=loaded`,
    // `query.kept=found`. This test FAILS if `CacheAdapter::off()` is substituted.
    let warm_kit = RecordingInstruments::default();
    let warm_tally = RecordingReport::default();
    let second = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::new(warm_kit.clone())).expect("demo"),
        WorkerPool::current_thread(warm_kit.clone()),
        CacheAdapter::at_with(store_dir, warm_kit.clone()),
        ReportAdapter::custom(warm_tally.clone()),
    );
    let warm = second.lint(vec![req.clone()])[0]
        .as_ref()
        .expect("warm lint")
        .clone();
    assert_eq!(warm.rows, cold.rows);
    let warm_outcomes = warm_kit.take_outcomes();
    assert!(
        warm_outcomes.contains(&(String::from("cache.read"), String::from("loaded"))),
        "warm run must load findings from disk cache: {warm_outcomes:?}"
    );
    assert!(
        warm_outcomes.contains(&(String::from("query.query.kept"), String::from("found"))),
        "warm run must hit cache: {warm_outcomes:?}"
    );
    assert_eq!(
        usize::from(warm_tally.snapshot()[0].files),
        0_usize,
        "warm cache hit must parse 0 files"
    );
    drop(first);

    // With `CacheAdapter::off()`, nothing skips `.ryo-cache`, so both files are listed and scanned.
    let uncached = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let all = uncached.lint(vec![req])[0]
        .as_ref()
        .expect("uncached lint")
        .clone();
    assert_eq!(all.rows.len(), 2_usize);
}

#[cfg(unix)]
#[test]
fn cache_at_skips_store_dir_when_root_is_a_symlink() {
    let base = tempfile::tempdir().expect("tempdir");
    let real_root = base.path().join("real_repo");
    let store_dir = real_root.join(".ryo-cache");
    fs::create_dir_all(&store_dir).expect("mkdir cache");
    fs::write(real_root.join("real.demo"), "fn_real").expect("write real");
    fs::write(store_dir.join("inside_cache.demo"), "fn_hidden").expect("write hidden");

    let symlink_root = base.path().join("link_repo");
    std::os::unix::fs::symlink(&real_root, &symlink_root).expect("create symlink");

    // Store passed via real path, lint request root passed via symlink (like macOS /tmp -> /private/tmp).
    let linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::at(store_dir),
    );
    let report = linter.lint(vec![walked_request(
        &symlink_root,
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    )])[0]
        .as_ref()
        .expect("symlinked walk succeeds")
        .clone();
    assert_eq!(
        report.rows.len(),
        1_usize,
        "symlinked root walk must skip canonical store directory"
    );
    assert_eq!(
        report.rows[0].subject,
        Slot::Value(Cell::File(FilePath::from(String::from("real.demo"))))
    );
}

/// Verifies B1 create/delete `observe_entry` invalidation on one reused `Linter` (memory or disk).
fn assert_b1_create_delete_invalidation(
    dir: &Path,
    pkg_req: &QueryRequest,
    use_disk_cache: bool,
) -> Result<(), String> {
    let manifest = dir.join(OBSERVED_MANIFEST_PATH);
    if manifest.exists() {
        fs::remove_file(&manifest).map_err(|err| format!("clean manifest: {err}"))?;
    }
    let kit = RecordingInstruments::default();
    let store_dir = dir.join(".ryo-b1-cache");
    if store_dir.exists() {
        fs::remove_dir_all(&store_dir).map_err(|err| format!("clean store: {err}"))?;
    }
    if use_disk_cache {
        let linter = Linter::instrumented(
            fixtures::observing_demo_registrations(kit.clone())
                .map_err(|err| format!("observing demo: {err}"))?,
            WorkerPool::current_thread(kit.clone()),
            CacheAdapter::at_with(store_dir, kit.clone()),
            ReportAdapter::off(),
        );
        check_manifest_rounds(&linter, &kit, &manifest, pkg_req, use_disk_cache)
    } else {
        let linter = Linter::instrumented(
            fixtures::observing_demo_registrations(kit.clone())
                .map_err(|err| format!("observing demo: {err}"))?,
            WorkerPool::current_thread(kit.clone()),
            CacheAdapter::memory_with(kit.clone()),
            ReportAdapter::off(),
        );
        check_manifest_rounds(&linter, &kit, &manifest, pkg_req, use_disk_cache)
    }
}

fn check_manifest_rounds(
    linter: &Linter<impl LintEntryServicePort>,
    kit: &RecordingInstruments,
    manifest: &Path,
    pkg_req: &QueryRequest,
    use_disk_cache: bool,
) -> Result<(), String> {
    // Round 1: manifest missing -> 0 rows, cache miss.
    let a1 = linter.lint(vec![pkg_req.clone()]);
    let r1 = a1
        .first()
        .ok_or_else(|| String::from("missing round 1 answer"))?
        .as_ref()
        .map_err(|err| format!("round 1: {err}"))?;
    assert_eq!(
        r1.rows.len(),
        0_usize,
        "round 1 must emit 0 rows before manifest creation (disk={use_disk_cache})"
    );
    let o1 = kit.take_outcomes();
    assert!(
        o1.contains(&(String::from("query.query.kept"), String::from("missing"))),
        "round 1 must miss cache (disk={use_disk_cache}): {o1:?}"
    );

    // Round 2: unchanged -> warm cache hit!
    let a2 = linter.lint(vec![pkg_req.clone()]);
    let r2 = a2
        .first()
        .ok_or_else(|| String::from("missing round 2 answer"))?
        .as_ref()
        .map_err(|err| format!("round 2: {err}"))?;
    assert_eq!(
        r2.rows.len(),
        0_usize,
        "round 2 must replay 0 rows when unchanged (disk={use_disk_cache})"
    );
    let o2 = kit.take_outcomes();
    assert!(
        o2.contains(&(String::from("query.query.kept"), String::from("found"))),
        "round 2 must hit cache when disk is unchanged (disk={use_disk_cache}): {o2:?}"
    );

    // Create pkg/manifest.cfg between rounds on the SAME reused Linter!
    let parent = manifest
        .parent()
        .ok_or_else(|| String::from("manifest missing parent dir"))?;
    fs::create_dir_all(parent).map_err(|err| format!("mkdir pkg: {err}"))?;
    fs::write(manifest, "created").map_err(|err| format!("create manifest: {err}"))?;

    // Round 3: entry creation MUST invalidate cached findings and emit 1 row!
    let a3 = linter.lint(vec![pkg_req.clone()]);
    let r3 = a3
        .first()
        .ok_or_else(|| String::from("missing round 3 answer"))?
        .as_ref()
        .map_err(|err| format!("round 3: {err}"))?;
    assert_eq!(
        r3.rows.len(),
        1_usize,
        "creating observed entry must produce fresh findings (disk={use_disk_cache})"
    );
    let o3 = kit.take_outcomes();
    assert!(
        o3.contains(&(String::from("query.query.kept"), String::from("missing"))),
        "creating observed entry must invalidate cache hit (disk={use_disk_cache}): {o3:?}"
    );

    // Delete pkg/manifest.cfg between rounds on the SAME reused Linter!
    fs::remove_file(manifest).map_err(|err| format!("delete manifest: {err}"))?;

    // Round 4: entry deletion MUST invalidate cached findings and drop back to 0 rows!
    let a4 = linter.lint(vec![pkg_req.clone()]);
    let r4 = a4
        .first()
        .ok_or_else(|| String::from("missing round 4 answer"))?
        .as_ref()
        .map_err(|err| format!("round 4: {err}"))?;
    assert_eq!(
        r4.rows.len(),
        0_usize,
        "deleting observed entry must produce fresh findings (disk={use_disk_cache})"
    );
    let o4 = kit.take_outcomes();
    assert!(
        o4.contains(&(String::from("query.query.kept"), String::from("missing"))),
        "deleting observed entry must invalidate cache hit (disk={use_disk_cache}): {o4:?}"
    );
    Ok(())
}

#[test]
fn b1_reused_linter_invalidates_cache_on_entry_create_delete_and_file_edit() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("sample.demo"), "fn_one").expect("write sample");

    // Use `CorpusListing::Listed(["sample.demo"])` so the scope key stays IDENTICAL across
    // creating and deleting `pkg/manifest.cfg` — proving `observe_entry` cache invalidation
    // directly (with the B1 bug, stale `observe_entry` memoization replayed wrong cached rows!).
    let mut pkg_req = walked_request(
        dir.path(),
        rule_id("pkg-check").expect("rule id"),
        query_of(FILE_PACKAGE_QUERY).expect("query"),
    );
    pkg_req.corpus = Corpus::Disk(CorpusListing::Listed(PathList::from(vec![FilePath::from(
        String::from("sample.demo"),
    )])));

    for use_disk_cache in [false, true] {
        assert_b1_create_delete_invalidation(dir.path(), &pkg_req, use_disk_cache)
            .expect("b1 create/delete invalidation");
    }

    // Content edit invalidation on reused Linter with `CacheAdapter::memory_with`.
    let edit_kit = RecordingInstruments::default();
    let edit_linter = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::new(edit_kit.clone())).expect("demo"),
        WorkerPool::current_thread(edit_kit.clone()),
        CacheAdapter::memory_with(edit_kit.clone()),
        ReportAdapter::off(),
    );
    let fn_req = walked_request(
        dir.path(),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    let before = edit_linter.lint(vec![fn_req.clone()])[0]
        .as_ref()
        .expect("before edit")
        .clone();
    assert_eq!(before.rows.len(), 1_usize);
    drop(edit_kit.take_outcomes());

    fs::write(dir.path().join("sample.demo"), "fn_one fn_two").expect("edit file");
    let after = edit_linter.lint(vec![fn_req])[0]
        .as_ref()
        .expect("after edit")
        .clone();
    assert_eq!(after.rows.len(), 2_usize);
    let edit_outcomes = edit_kit.take_outcomes();
    assert!(
        edit_outcomes.contains(&(String::from("query.query.kept"), String::from("missing"))),
        "content edit must invalidate cache: {edit_outcomes:?}"
    );
}

/// Verifies canonical root aliasing (`z_repo` + `z_repo/.`) crosses `QueryUseCase::query` once.
fn assert_single_crossing_canonical_aliases(
    z_repo: &Path,
    id: &RuleId,
    query: &RyoQlQuery,
) -> Result<(), String> {
    let same_root_tally = RecordingReport::default();
    let canon_linter = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::default()).map_err(|err| format!("demo: {err}"))?,
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
        ReportAdapter::custom(same_root_tally.clone()),
    );
    let alias_batch = vec![
        walked_request(z_repo, id.clone(), query.clone()),
        walked_request(&z_repo.join("."), id.clone(), query.clone()),
    ];
    let alias_answers = canon_linter.lint(alias_batch);
    assert_eq!(
        alias_answers.len(),
        2_usize,
        "alias batch must return two answers"
    );
    let alias_first = alias_answers
        .first()
        .ok_or_else(|| String::from("missing alias 0"))?
        .as_ref()
        .map_err(|err| format!("alias 0: {err}"))?;
    let alias_second = alias_answers
        .get(1)
        .ok_or_else(|| String::from("missing alias 1"))?
        .as_ref()
        .map_err(|err| format!("alias 1: {err}"))?;
    assert_eq!(alias_first.rows.len(), 1_usize, "alias 0 must return 1 row");
    assert_eq!(
        alias_second.rows.len(),
        1_usize,
        "alias 1 must return 1 row"
    );
    let alias_rounds = same_root_tally.snapshot();
    assert_eq!(
        alias_rounds.len(),
        1_usize,
        "equivalent root spellings must execute in a single QueryUseCase::query call"
    );
    let alias_round = alias_rounds
        .first()
        .ok_or_else(|| String::from("missing alias round"))?;
    assert_eq!(
        usize::from(alias_round.calls),
        2_usize,
        "single canonical round must report 2 calls"
    );
    Ok(())
}

/// Verifies multi-root `Corpus::Given` batches cross `QueryUseCase::query` once (`rounds == 1`).
fn assert_single_crossing_given_batch(
    z_repo: &Path,
    a_repo: &Path,
    id: &RuleId,
    query: &RyoQlQuery,
) -> Result<(), String> {
    let given_tally = RecordingReport::default();
    let given_linter = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::default()).map_err(|err| format!("demo: {err}"))?,
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
        ReportAdapter::custom(given_tally.clone()),
    );
    let given_batch = vec![
        given_request(
            z_repo,
            id.clone(),
            query.clone(),
            vec![CaseSource {
                path: FilePath::from(String::from("z.demo")),
                text: SourceText::from(String::from("fn_z")),
                executable: ExecutablePermission::PosixNotExecutable,
            }],
        ),
        given_request(
            a_repo,
            id.clone(),
            query.clone(),
            vec![CaseSource {
                path: FilePath::from(String::from("a.demo")),
                text: SourceText::from(String::from("fn_a1 fn_a2")),
                executable: ExecutablePermission::PosixNotExecutable,
            }],
        ),
    ];
    let given_answers = given_linter.lint(given_batch);
    let given_z = given_answers
        .first()
        .ok_or_else(|| String::from("missing given z"))?
        .as_ref()
        .map_err(|err| format!("given z: {err}"))?;
    let given_a = given_answers
        .get(1)
        .ok_or_else(|| String::from("missing given a"))?
        .as_ref()
        .map_err(|err| format!("given a: {err}"))?;
    assert_eq!(given_z.rows.len(), 1_usize, "given z must emit 1 row");
    assert_eq!(given_a.rows.len(), 2_usize, "given a must emit 2 rows");
    let given_rounds = given_tally.snapshot();
    assert_eq!(
        given_rounds.len(),
        1_usize,
        "multi-root Corpus::Given batch must cross QueryUseCase::query once"
    );
    let given_round = given_rounds
        .first()
        .ok_or_else(|| String::from("missing given round"))?;
    assert_eq!(
        usize::from(given_round.calls),
        2_usize,
        "single Corpus::Given round must report 2 calls"
    );
    Ok(())
}

/// Verifies canonical root aliasing (`z_repo` + `z_repo/.`) and multi-root `Corpus::Given`
/// batches each cross `QueryUseCase::query` exactly once (`rounds == 1`, `calls == 2`).
fn assert_single_crossing_canonical_and_given_batches(
    z_repo: &Path,
    a_repo: &Path,
    id: &RuleId,
    query: &RyoQlQuery,
) -> Result<(), String> {
    assert_single_crossing_canonical_aliases(z_repo, id, query)?;
    assert_single_crossing_given_batch(z_repo, a_repo, id, query)
}

#[test]
fn cache_memory_reuses_and_multi_root_batch_deterministically_reorders_and_canonicalizes() {
    let base = tempfile::tempdir().expect("base");
    let z_repo = base.path().join("z_repo");
    let a_repo = base.path().join("a_repo");
    fs::create_dir_all(&z_repo).expect("mkdir z_repo");
    fs::create_dir_all(&a_repo).expect("mkdir a_repo");
    fs::write(z_repo.join("only_z.demo"), "fn_z").expect("write z");
    fs::write(a_repo.join("only_a1.demo"), "fn_a1").expect("write a1");
    fs::write(a_repo.join("only_a2.demo"), "fn_a2").expect("write a2");

    let kit = RecordingInstruments::default();
    let tally = RecordingReport::default();
    let linter = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::new(kit.clone())).expect("demo"),
        WorkerPool::current_thread(kit.clone()),
        CacheAdapter::memory_with(kit.clone()),
        ReportAdapter::custom(tally.clone()),
    );
    let id = rule_id("fns").expect("rule id");
    let query = query_of(FUNCTION_QUERY).expect("query");

    // Put `z_repo` BEFORE `a_repo` so lexicographical sorting ALWAYS triggers scatter/reorder!
    let batch = vec![
        walked_request(&z_repo, id.clone(), query.clone()),
        walked_request(&a_repo, id.clone(), query.clone()),
    ];
    let first = linter.lint(batch.clone());
    drop(kit.take_outcomes());
    let rounds_after_first = tally.snapshot().len();
    let second = linter.lint(batch);
    let warm_outcomes = kit.take_outcomes();
    let rounds_after_second = tally.snapshot();

    assert_eq!(first.len(), 2_usize);
    assert_eq!(first[0].as_ref().expect("z_repo").rows.len(), 1_usize);
    assert_eq!(first[1].as_ref().expect("a_repo").rows.len(), 2_usize);
    assert_eq!(
        first[0].as_ref().expect("z_repo").rows,
        second[0].as_ref().expect("z_repo repeat").rows
    );
    assert_eq!(
        first[1].as_ref().expect("a_repo").rows,
        second[1].as_ref().expect("a_repo repeat").rows
    );
    let found_hits = warm_outcomes
        .iter()
        .filter(|(pt, out)| pt == "query.query.kept" && out == "found")
        .count();
    assert_eq!(
        found_hits, 2_usize,
        "second round must hit in-memory cache for both roots: {warm_outcomes:?}"
    );
    let warm_parsed_files: usize = rounds_after_second[rounds_after_first..]
        .iter()
        .map(|round| usize::from(round.files))
        .sum();
    assert_eq!(
        warm_parsed_files, 0_usize,
        "warm memory hit must parse 0 files"
    );

    assert_single_crossing_canonical_and_given_batches(&z_repo, &a_repo, &id, &query)
        .expect("single-crossing canonical and given batches");
}

#[test]
fn b2_nested_lint_inside_same_rayon_pool_never_deadlocks() {
    let base = tempfile::tempdir().expect("base");
    let mut roots = Vec::new();
    for idx in 0_usize..4_usize {
        let repo = base.path().join(format!("repo_{idx}"));
        fs::create_dir_all(&repo).expect("mkdir repo");
        for file_idx in 0_usize..=idx {
            fs::write(
                repo.join(format!("f_{file_idx}.demo")),
                format!("fn_r{idx}_{file_idx}"),
            )
            .expect("write demo");
        }
        roots.push(repo);
    }
    let id = rule_id("fns").expect("rule id");
    let query = query_of(FUNCTION_QUERY).expect("query");
    let (tx, rx) = mpsc::channel();
    let outer_dir = tempfile::tempdir().expect("outer dir");
    for idx in 0_usize..4_usize {
        fs::write(
            outer_dir.path().join(format!("trigger_{idx}.demo")),
            format!("fn_outer_{idx}"),
        )
        .expect("write outer");
    }
    let outer_path = outer_dir.path().to_path_buf();
    let driver = std::thread::spawn(move || {
        let nested_counts = Arc::new(Mutex::new(vec![0_usize; 4_usize]));
        let pool = LinterPool::Workers(Workers(NonZeroUsize::new(2_usize).expect("non-zero")));
        let nested = fixtures::demo_registrations(DemoWalk::default())
            .expect("nested demo")
            .into_bundle()
            .build_linter(pool.clone(), MemoryBudget::Unbounded, LinterCache::Memory);
        let requests: Vec<_> = roots
            .iter()
            .map(|repo| walked_request(repo, id.clone(), query.clone()))
            .collect();
        let hook_counts = Arc::clone(&nested_counts);
        let hook = move |path: &str| {
            if let Some(stem) = path
                .strip_prefix("trigger_")
                .and_then(|rest| rest.strip_suffix(".demo"))
                && let Ok(idx) = stem.parse::<usize>()
            {
                let ans = nested.lint(vec![requests[idx].clone()]);
                let rows = ans[0]
                    .as_ref()
                    .expect("nested lint inside same Rayon pool")
                    .rows
                    .len();
                hook_counts.lock().unwrap_or_else(PoisonError::into_inner)[idx] = rows;
            }
        };
        let reentrant_linter =
            fixtures::demo_registrations_inner(DemoWalk::default(), Some(Arc::new(hook)))
                .expect("reentrant demo")
                .into_bundle()
                .build_linter(pool, MemoryBudget::Unbounded, LinterCache::Memory);
        let outer_answers = reentrant_linter.lint(vec![walked_request(&outer_path, id, query)]);
        let outer_report = outer_answers
            .first()
            .expect("outer reply")
            .as_ref()
            .expect("outer lint with nested same-pool reentrancy");
        assert_eq!(outer_report.rows.len(), 4_usize);
        let observed = nested_counts
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone();
        tx.send(observed).expect("send results");
    });

    let nested_counts = rx
        .recv_timeout(Duration::from_secs(10))
        .expect("nested lint inside the same Rayon pool must not deadlock");
    driver.join().expect("driver joined");
    assert_eq!(nested_counts, vec![1_usize, 2_usize, 3_usize, 4_usize]);
}

#[test]
fn b2_concurrent_lint_across_threads_and_inside_rayon_pool_never_deadlocks() {
    let base = tempfile::tempdir().expect("base");
    let mut roots = Vec::new();
    for idx in 0_usize..4_usize {
        let repo = base.path().join(format!("repo_{idx}"));
        fs::create_dir_all(&repo).expect("mkdir repo");
        for file_idx in 0_usize..=idx {
            fs::write(
                repo.join(format!("f_{file_idx}.demo")),
                format!("fn_r{idx}_{file_idx}"),
            )
            .expect("write demo");
        }
        roots.push(repo);
    }

    let pool = WorkerPool::from(Workers(NonZeroUsize::new(2_usize).expect("non-zero")));
    let linter = Arc::new(Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        pool,
        CacheAdapter::memory(),
    ));
    let id = rule_id("fns").expect("rule id");
    let query = query_of(FUNCTION_QUERY).expect("query");

    // Concurrent `Linter::lint` across 4 OS threads (both distinct roots and repeated shared root).
    let mut handles = Vec::new();
    for (idx, repo) in roots.iter().cloned().enumerate() {
        let shared_linter = Arc::clone(&linter);
        let id = id.clone();
        let query = query.clone();
        handles.push(std::thread::spawn(move || {
            for _ in 0_usize..3_usize {
                let answers =
                    shared_linter.lint(vec![walked_request(&repo, id.clone(), query.clone())]);
                let report = answers[0].as_ref().expect("concurrent lint succeeds");
                assert_eq!(report.rows.len(), idx + 1_usize);
            }
        }));
    }
    for handle in handles {
        handle
            .join()
            .expect("worker thread completed without panic");
    }
}

#[test]
fn multi_language_registrations_and_unclaimed_files_work_together() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("alpha.demo"), "fn_from_demo").expect("write demo");
    fs::write(dir.path().join("gamma.beta"), "beta_from_beta").expect("write beta");
    fs::write(dir.path().join("readme.txt"), "unclaimed text").expect("write txt");

    let langs = fixtures::multi_language_registrations().expect("two languages");
    // Duplicate language name must be refused cleanly.
    let dup = langs.clone().with_walk(
        LanguageName::from(String::from("demo")),
        LanguageBuild::from(String::from("0.2.0")),
        |_, dictionaries| {
            let words = dictionaries.clone();
            move || DemoWorker {
                walk: DemoWalk::default(),
                function: DemoFunctionItem {
                    instruments: InstrumentsOff,
                    dictionaries: words.clone(),
                },
                on_walk: None::<Arc<fn(&str)>>,
            }
        },
        |_| NoopProjectEngine,
    );
    assert!(matches!(
        dup,
        Err(RegistrationError::DuplicateLanguage { name }) if name.as_ref() == "demo"
    ));

    let linter = Linter::new(
        langs,
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );

    let fn_report = linter.lint(vec![walked_request(
        dir.path(),
        rule_id("all-fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    )])[0]
        .as_ref()
        .expect("multi-lang function lint succeeds")
        .clone();
    assert_eq!(
        fn_report.rows.len(),
        2_usize,
        "both ordinal 0 (.demo) and ordinal 1 (.beta) must emit function rows"
    );

    let files_report = linter.lint(vec![walked_request(
        dir.path(),
        rule_id("all-files").expect("rule id"),
        query_of(FILES_QUERY).expect("query"),
    )])[0]
        .as_ref()
        .expect("filesystem.file lint succeeds")
        .clone();
    assert_eq!(
        files_report.rows.len(),
        3_usize,
        "unclaimed readme.txt must be listed alongside claimed .demo and .beta files"
    );
}

#[test]
fn distinct_native_cache_directories_and_configuration_identities_stay_isolated() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("code.demo"), "plain fn_one").expect("write code");
    let store_a = dir.path().join("store-a");
    let store_b = dir.path().join("store-b");
    let root = fixtures::root_path(dir.path());

    let cache_a = CacheAdapter::at(store_a);
    let cache_b = CacheAdapter::at(store_b);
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
        fixtures::demo_registrations(DemoWalk {
            kit: InstrumentsOff,
            config: b"demo-v1",
            include_plain: false,
            uses_project: false,
        })
        .expect("demo v1"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::at(shared_store.clone()),
    );
    let linter_v2 = Linter::new(
        fixtures::demo_registrations(DemoWalk {
            kit: InstrumentsOff,
            config: b"demo-v2",
            include_plain: true,
            uses_project: false,
        })
        .expect("demo v2"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::at(shared_store),
    );
    let mut req = walked_request(
        dir.path(),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    if let Some(rule) = req.rules.values_mut().next() {
        rule.include
            .push(fixtures::glob_of("**/*.demo").expect("valid glob"));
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
    let session = ReportAdapter::check_session_line_with(kit.clone());
    let linter = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::new(kit.clone())).expect("demo"),
        WorkerPool::current_thread(kit.clone()),
        CacheAdapter::memory_with(kit.clone()),
        session.clone(),
    );
    let mut req = walked_request(
        dir.path(),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    if let Some(rule) = req.rules.values_mut().next() {
        rule.include
            .push(fixtures::glob_of("**/*.demo").expect("valid glob"));
    }
    let answers = linter.lint(vec![req.clone()]);
    let _report = answers[0].as_ref().expect("instrumented lint succeeds");

    // Also run an unanswered request (missing directory) so `QueryRoundTally.reasons` flows into
    // the rendered `CHECK_SESSION` `UNANSWERED` summary.
    let missing_req = walked_request(
        &dir.path().join("does-not-exist"),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    let missing_answers = linter.lint(vec![missing_req]);
    assert!(
        missing_answers[0].is_err(),
        "missing root must return an error recorded in session reasons"
    );

    let mut rendered = SessionReportBytes::default();
    session.write(&mut rendered).expect("write session lines");
    let text = String::from_utf8(rendered.0).expect("utf8");
    assert!(text.contains("CHECK_SESSION live"));
    assert!(text.contains("calls=2"));
    assert!(text.contains("requests=2"));
    assert!(
        text.contains("UNANSWERED"),
        "expected typed QueryRoundTally reasons in CHECK_SESSION output, got:\n{text}"
    );

    let event_kit = RecordingInstruments::default();
    let events_linter = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::new(event_kit.clone())).expect("demo"),
        WorkerPool::current_thread(event_kit.clone()),
        CacheAdapter::off(),
        ReportAdapter::node_counters_event_with(event_kit.clone()),
    );
    let _events_report = events_linter.lint(vec![req])[0]
        .as_ref()
        .expect("node_counters_event lint succeeds");
    let event_outcomes = event_kit.take_outcomes();
    assert!(
        event_outcomes.contains(&(
            String::from("session_report.round"),
            String::from("emitted")
        )),
        "node_counters_event_with must record emitted outcome: {event_outcomes:?}"
    );
}

#[test]
fn refused_rule_in_linter_is_attributed_with_exact_validate_span() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("one.demo"), "fn_one").expect("write one");

    let linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let bad_query =
        "let x = select id from \"unknown-relation\";\nemit x subject \"id\" key(\"id\");";
    let expected_start = bad_query
        .find("\"unknown-relation\"")
        .expect("relation literal offset");
    let expected_end = expected_start + "\"unknown-relation\"".len();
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
            assert_eq!(
                error.span,
                QuerySpan {
                    start: ByteOffset::from(expected_start),
                    end: ByteOffset::from(expected_end),
                },
                "refused rule must carry exact validate span"
            );
        }
        other => panic!("expected QueryError::Rule, got {other:?}"),
    }
}

#[test]
fn invalid_parent_steps_are_refused_per_disk_slot_only() {
    let dir = tempfile::tempdir().expect("tempdir");
    let existing = dir.path().join("existing");
    fs::create_dir_all(existing.join("subdir")).expect("create subdir");
    fs::write(existing.join("one.demo"), "fn_one").expect("write demo");
    let invalid = dir.path().join("missing/../existing");
    let nested = dir.path().join("missing/sub/../../existing");
    let valid = existing.join("subdir/..");
    let disk = |root: &Path| {
        walked_request(
            root,
            rule_id("fns").expect("id"),
            query_of(FUNCTION_QUERY).expect("query"),
        )
    };
    let mut repository = disk(&existing);
    repository.project_inputs.repository = RepositorySource::Disk(invalid.clone());
    let given = given_request(
        &invalid,
        rule_id("fns").expect("id"),
        query_of(FUNCTION_QUERY).expect("query"),
        vec![CaseSource {
            path: FilePath::from(String::from("memory.demo")),
            text: SourceText::from(String::from("fn_memory")),
            executable: ExecutablePermission::default(),
        }],
    );
    let mut multi_rule_invalid = disk(&invalid);
    let extra_rule = multi_rule_invalid
        .rules
        .values()
        .next()
        .cloned()
        .expect("rule");
    let _prev = multi_rule_invalid
        .rules
        .insert(rule_id("fns_two").expect("id"), extra_rule);
    let session = ReportAdapter::check_session_line();
    let linter = Linter::instrumented(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
        session.clone(),
    );
    let answers = linter.lint(vec![
        multi_rule_invalid,
        given,
        disk(&nested),
        disk(&valid),
        repository,
    ]);
    let missing = IoError::from(ErrorKind::NotFound).to_string();
    assert_eq!(answers.len(), 5);
    for index in [0, 2, 4] {
        assert!(
            matches!(&answers[index], Err(QueryError::Io { what: Port::Corpus, reason })
            if reason.as_ref() == missing),
            "slot {index}: {answers:?}"
        );
    }
    assert_eq!(
        answers[1]
            .as_ref()
            .expect("given ignores disk root")
            .rows
            .len(),
        1
    );
    assert_eq!(answers[3].as_ref().expect("existing parent").rows.len(), 1);
    let mut rendered = SessionReportBytes::default();
    session.write(&mut rendered).expect("write session lines");
    let text = String::from_utf8(rendered.0).expect("utf8");
    assert!(
        text.contains("calls=5") && text.contains("requests=6") && text.contains("failed_calls=3"),
        "expected exact per-slot and per-rule refusal counters in CHECK_SESSION, got:\n{text}"
    );
    assert!(
        text.contains("UNANSWERED\t3\t"),
        "expected 3 refusal reason occurrences in CHECK_SESSION, got:\n{text}"
    );

    let runner = Runner::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        MemoryBudget::Unbounded,
    );
    let result = runner.run(RunRequest {
        root: invalid,
        queries: vec![query_of(FUNCTION_QUERY).expect("query")],
        limit: RowLimit::default(),
    });
    assert!(matches!(result, Err(RowsError::Io { what, reason })
        if Port::from(what) == Port::Corpus && reason.0 == missing));
}

#[test]
fn invalid_roots_are_refused_with_typed_errors() {
    let dir = tempfile::tempdir().expect("tempdir");
    let file_path = dir.path().join("not_a_dir.demo");
    fs::write(&file_path, "fn_one").expect("write file");
    let missing_path = dir.path().join("does_not_exist");

    let linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let id = rule_id("fns").expect("rule id");
    let query = query_of(FUNCTION_QUERY).expect("query");

    let missing_ans = linter.lint(vec![walked_request(
        &missing_path,
        id.clone(),
        query.clone(),
    )]);
    assert!(
        matches!(
            missing_ans.as_slice(),
            [Err(QueryError::Io {
                what: Port::Corpus,
                ..
            })]
        ),
        "missing root must fail with Io(Corpus): {missing_ans:?}"
    );

    let file_ans = linter.lint(vec![walked_request(&file_path, id.clone(), query.clone())]);
    assert!(
        matches!(
            file_ans.as_slice(),
            [Err(QueryError::Io {
                what: Port::Corpus,
                ..
            })]
        ),
        "file-not-directory root must fail with Io(Corpus): {file_ans:?}"
    );

    #[cfg(any(unix, windows))]
    {
        #[cfg(unix)]
        let non_utf8 = PathBuf::from(OsStr::from_bytes(b"/tmp/ryo-\xff-invalid"));
        #[cfg(unix)]
        let non_utf8_dotdot =
            PathBuf::from(OsStr::from_bytes(b"/tmp/ryo-\xff-invalid/../existing"));
        // An unpaired surrogate is valid in a Windows path but cannot be represented as UTF-8.
        #[cfg(windows)]
        let non_utf8 = PathBuf::from(OsString::from_wide(&[0xd800]));
        #[cfg(windows)]
        let non_utf8_dotdot = PathBuf::from(OsString::from_wide(&[0xd800])).join("..\\existing");
        let utf8_ans = linter.lint(vec![
            walked_request(&non_utf8, id.clone(), query.clone()),
            walked_request(&non_utf8_dotdot, id, query),
        ]);
        assert!(
            matches!(
                utf8_ans.as_slice(),
                [
                    Err(QueryError::PathNotText { .. }),
                    Err(QueryError::PathNotText { .. })
                ]
            ),
            "non-UTF-8 roots (including with missing parent '..') must fail with PathNotText: {utf8_ans:?}"
        );
    }
}

#[test]
fn query_run_executes_over_demo_language_truncates_by_limit_and_enforces_budget() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("a.demo"), "fn_first fn_second").expect("write a");
    fs::create_dir_all(dir.path().join("pkg")).expect("mkdir pkg");
    let manifest_path = dir.path().join(OBSERVED_MANIFEST_PATH);
    if let Some(parent) = manifest_path.parent() {
        fs::create_dir_all(parent).expect("create manifest dir");
    }
    fs::write(manifest_path, "manifest").expect("write manifest");

    let pool = WorkerPool::current_thread(InstrumentsOff);
    let demo_runner = Runner::new(
        fixtures::demo_registrations::<InstrumentsOff>(DemoWalk::default()).expect("demo"),
        pool.clone(),
        MemoryBudget::Unbounded,
    );
    let table = demo_runner
        .run(RunRequest {
            root: dir.path().to_path_buf(),
            queries: vec![query_of(FUNCTION_QUERY).expect("query")],
            limit: RowLimit::from(1_usize),
        })
        .expect("Runner::run succeeds");

    let cols: Vec<&str> = table.columns.iter().map(AsRef::as_ref).collect();
    assert_eq!(cols, vec!["name", "file", "span", "line", "column"]);
    assert_eq!(usize::from(table.total), 2_usize);
    assert_eq!(table.rows.len(), 1_usize);

    // Cross-file project query through `Runner::run`!
    let cf_runner = Runner::new(
        fixtures::observing_demo_registrations(InstrumentsOff).expect("observing"),
        pool.clone(),
        MemoryBudget::Unbounded,
    );
    let cf_table = cf_runner
        .run(RunRequest {
            root: dir.path().to_path_buf(),
            queries: vec![query_of(FILE_PACKAGE_QUERY).expect("query")],
            limit: RowLimit::default(),
        })
        .expect("cross-file Runner::run succeeds");
    assert_eq!(usize::from(cf_table.total), 1_usize);

    // Empty queries rejected by RunRequestSchema!
    let empty_err = demo_runner
        .run(RunRequest {
            root: dir.path().to_path_buf(),
            queries: Vec::new(),
            limit: RowLimit::default(),
        })
        .expect_err("0 queries must be refused");
    assert!(matches!(empty_err, RowsError::Query { .. }));

    let budget_runner = Runner::new(
        fixtures::demo_registrations::<InstrumentsOff>(DemoWalk::default()).expect("demo"),
        pool,
        MemoryBudget::Bytes(MemoryBytes::from(1_u64)),
    );
    let budget_err = budget_runner
        .run(RunRequest {
            root: dir.path().to_path_buf(),
            queries: vec![query_of(FILES_QUERY).expect("query")],
            limit: RowLimit::default(),
        })
        .expect_err("1-byte budget must be refused");
    assert!(matches!(budget_err, RowsError::MemoryBudgetExceeded { .. }));
}

#[test]
fn validation_factory_uses_the_supplied_workflow_and_recorder_for_each_dispatch() {
    struct Scripted(StepCount);

    impl ValidateUseCase for Scripted {
        fn validate(
            &self,
            request: CoreValidateRequest,
        ) -> Result<CoreValidateReport, CoreValidateError> {
            assert_eq!(request.text, query_of(FILES_QUERY).expect("query").into());
            Ok(CoreValidateReport {
                steps: self.0,
                relations: Vec::new(),
                operators: Vec::new(),
            })
        }
    }

    let request = ValidateRequest {
        text: query_of(FILES_QUERY).expect("query"),
        hosted: Vec::new(),
        observations: Vec::new(),
        named: Vec::new(),
    };
    for steps in [3_u64, 7] {
        let kit = RecordingInstruments::default();
        let entry = ryo::factory::new(Scripted(StepCount::from(steps)), kit.clone());
        for _ in 0_usize..2_usize {
            let report = entry.validate(request.clone()).expect("accepted");
            assert_eq!(u64::from(report.steps), steps);
        }
        assert_eq!(
            *kit.completed.lock().expect("dispatch log"),
            ["sdk.validate.dispatch", "sdk.validate.dispatch"]
        );
    }
}

#[test]
fn blank_roots_are_rejected_before_a_validation_request_can_be_built() {
    let blank = " \t\n";
    assert_eq!(query_of(blank), Err(QueryBundleError::BlankQuery));
    assert_eq!(
        RyoQlQuery::try_from(blank),
        Err(QueryBundleError::BlankQuery)
    );
    let catalog =
        QueryModuleCatalog::try_from(QueryCatalogSchema(Vec::new())).expect("empty module catalog");
    assert_eq!(
        RyoQlQuery::try_from(QueryBundleSchema {
            id: QueryView::from("root"),
            text: QueryView::from(blank),
            catalog: &catalog,
        }),
        Err(QueryBundleError::BlankRootText)
    );
}

#[test]
fn validation_factory_preserves_and_measures_a_workflow_refusal() {
    struct Refusing(RefusedQuery);

    impl ValidateUseCase for Refusing {
        fn validate(
            &self,
            request: CoreValidateRequest,
        ) -> Result<CoreValidateReport, CoreValidateError> {
            assert_eq!(request.text, query_of("?").expect("nonblank root").into());
            Err(CoreValidateError::Refused {
                error: self.0.clone(),
            })
        }
    }

    let error = RefusedQuery {
        kind: RefusedKind::Syntax,
        message: RefusalMessage::from(String::from("unexpected question mark")),
        span: QuerySpan {
            start: ByteOffset::from(0_usize),
            end: ByteOffset::from(1_usize),
        },
        origin: Attribution::Unlocated,
    };
    let kit = RecordingInstruments::default();
    let entry = ryo::factory::new(Refusing(error.clone()), kit.clone());
    let result = entry.validate(ValidateRequest {
        text: query_of("?").expect("nonblank root"),
        hosted: Vec::new(),
        observations: Vec::new(),
        named: Vec::new(),
    });
    assert_eq!(result, Err(ValidateError::Refused { error }));
    assert_eq!(
        *kit.completed.lock().expect("dispatch log"),
        ["sdk.validate.dispatch"]
    );
}

#[test]
fn validate_accepts_operator_examples_and_refuses_invalid_queries() {
    let kit = RecordingInstruments::default();
    let languages = fixtures::demo_registrations(DemoWalk::new(kit.clone())).expect("demo");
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

    let inst_validator = Validator::instrumented(languages.clone());
    for (idx, text) in examples.iter().enumerate() {
        let report = inst_validator
            .validate(ValidateRequest {
                text: query_of(text).expect("non-blank example"),
                hosted: Vec::new(),
                observations: Vec::new(),
                named: Vec::new(),
            })
            .unwrap_or_else(|err| panic!("example {idx} failed validation: {err:?}"));
        assert!(u64::from(report.steps) >= 1_u64);
    }

    let validator =
        Validator::new(fixtures::demo_registrations(DemoWalk::default()).expect("demo"));
    let syn_err = validator
        .validate(ValidateRequest {
            text: query_of("let = ;").expect("non-blank"),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect_err("syntax error");
    assert!(matches!(
        syn_err,
        ValidateError::Refused { error } if error.kind == RefusedKind::Syntax
    ));

    let kind_err = validator
        .validate(ValidateRequest {
            text: query_of(
                "let bad = select id, file, span from \"syntax-tree\" where kind = \"nonexistent-kind\";\nemit bad subject \"file\" key(\"span\");",
            )
            .expect("non-blank"),
            hosted: Vec::new(),
            observations: Vec::new(),
            named: Vec::new(),
        })
        .expect_err("unknown kind");
    assert!(matches!(kind_err, ValidateError::UnknownKind { .. }));

    assert_eq!(
        <&str>::from(Validator::operator_word(OperatorName::Select)),
        "select"
    );
    assert_eq!(
        <&str>::from(Validator::operator_word(OperatorName::Union)),
        "union"
    );
    assert_eq!(
        <&str>::from(Validator::operator_word(OperatorName::Antijoin)),
        "antijoin"
    );
}

#[test]
fn pass_rule_policies() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("clean.demo"), "fn_clean").expect("write clean");
    fs::write(
        dir.path().join("broken.demo"),
        format!("fn_broken {PARTIAL_SYNTAX_MARKER}"),
    )
    .expect("write broken");

    let always_id = rule_id("rule-always").expect("rule id");
    let accepted_id = rule_id("rule-accepted").expect("rule id");
    let query = query_of(FUNCTION_QUERY).expect("query");

    let mut rules = BTreeMap::new();
    let _old1 = rules.insert(
        always_id.clone(),
        NamedQuery {
            observations: Vec::new(),
            query: query.clone(),
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: vec![fixtures::glob_of("**/*.demo").expect("valid glob")],
            exclude: Vec::new(),
        },
    );
    let _old2 = rules.insert(
        accepted_id.clone(),
        NamedQuery {
            observations: Vec::new(),
            query,
            applicability: QueryApplicability::AcceptedSyntax,
            parameters: BTreeMap::new(),
            include: vec![fixtures::glob_of("**/*.demo").expect("valid glob")],
            exclude: Vec::new(),
        },
    );

    let linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let report = linter.lint(vec![QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: dir.path().to_path_buf(),
        project_search_scope: ProjectSearchScope::default(),
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    }])[0]
        .as_ref()
        .expect("lint succeeds")
        .clone();

    let always_rows = report
        .rows
        .iter()
        .filter(|row| row.rule == always_id)
        .count();
    let accepted_rows = report
        .rows
        .iter()
        .filter(|row| row.rule == accepted_id)
        .count();
    assert_eq!(
        always_rows, 2_usize,
        "QueryApplicability::Always must run on both clean.demo and broken.demo"
    );
    assert_eq!(
        accepted_rows, 1_usize,
        "QueryApplicability::AcceptedSyntax must emit only on clean.demo"
    );
    assert_eq!(
        report.skipped,
        vec![Skipped {
            rule: accepted_id,
            path: FilePath::from(String::from("broken.demo")),
            reason: SkipReason::SyntaxError,
        }],
        "AcceptedSyntax rule must record SkipReason::SyntaxError on partial-syntax file"
    );
}

#[test]
fn sdk_reexports_modules_host_cell_and_path_list() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("mod_case.demo"), "fn_bad\n").expect("write demo");

    let module_source: QueryModuleSource = QueryModuleSource::try_from(QueryModuleSchema {
        id: QueryView::from("helper/funcs"),
        text: QueryView::from(
            "output relation<file: file, span: span>;\nlet f = select file, span from \"function\";\nreturn f;",
        ),
    })
    .expect("module source builds via ryo::query");
    let catalog: QueryModuleCatalog =
        QueryModuleCatalog::try_from(QueryCatalogSchema(vec![module_source]))
            .expect("module catalog builds");
    let bundled = RyoQlQuery::try_from(QueryBundleSchema {
        id: QueryView::from("rules/use-helper"),
        text: QueryView::from(
            "import helper from \"helper/funcs\";\nlet h = helper();\nlet cfg = select tag from \"host.tags\";\nlet joined = select l.file as file, l.span as span, r.tag as tag from h as l join cfg as r on l.file = l.file;\nemit joined subject \"file\" key(\"span\");",
        ),
        catalog: &catalog,
    })
    .expect("bundled query builds via QueryBundleSchema");

    let host = HostRelation {
        name: HostRelationName::from(String::from("host.tags")),
        columns: vec![
            HostedColumn {
                name: HostColumnName::from(String::from("tag")),
                kind: HostKind::Text,
            },
            HostedColumn {
                name: HostColumnName::from(String::from("weight")),
                kind: HostKind::Number,
            },
            HostedColumn {
                name: HostColumnName::from(String::from("origin")),
                kind: HostKind::File,
            },
        ],
        rows: vec![HostRow {
            cells: vec![
                HostCell::Text(HostText::from("active")),
                HostCell::Number(HostNumber::from(1_i64)),
                HostCell::File(FilePath::from(String::from("mod_case.demo"))),
            ],
        }],
    };
    let listed = PathList::from(vec![FilePath::from(String::from("mod_case.demo"))]);

    let id = rule_id("sdk-reexports").expect("rule id");
    let mut req = walked_request(dir.path(), id.clone(), bundled);
    req.hosted = vec![host];
    req.corpus = Corpus::Disk(CorpusListing::Listed(listed));

    let linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo registrations"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let answers = linter.lint(vec![req]);
    let report = answers[0]
        .as_ref()
        .expect("lint with modules, HostCell, and PathList succeeds");
    assert_eq!(report.rows.len(), 1_usize);
    assert_eq!(report.rows[0].rule, id);
}

#[test]
fn multi_rule_pack_project_rule_after_file_rules_avoids_missing_input() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("app.demo"), "fn_bad\n").expect("write demo");
    let manifest_path = dir.path().join(OBSERVED_MANIFEST_PATH);
    if let Some(parent) = manifest_path.parent() {
        fs::create_dir_all(parent).expect("create manifest dir");
    }
    fs::write(&manifest_path, "pkg = \"app\"\n").expect("write manifest");

    let mut rules = BTreeMap::new();
    let local_id = rule_id("A001-local").expect("local id");
    let project_id = rule_id("Z001-project").expect("project id");
    let _old1 = rules.insert(
        local_id.clone(),
        NamedQuery {
            query: query_of(FUNCTION_QUERY).expect("local query"),
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );
    let _old2 = rules.insert(
        project_id.clone(),
        NamedQuery {
            query: query_of(FILE_PACKAGE_QUERY).expect("project query"),
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );

    let registrations =
        fixtures::observing_demo_registrations(InstrumentsOff).expect("observing demo");
    let linter = Linter::new(
        registrations,
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let req = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: dir.path().to_path_buf(),
        project_search_scope: ProjectSearchScope::default(),
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    };
    let answers = linter.lint(vec![req]);
    let report = answers[0]
        .as_ref()
        .expect("multi-rule pack with ProjectOnly rule must succeed without MissingInput");
    assert_eq!(
        report
            .rows
            .iter()
            .filter(|row| row.rule == local_id)
            .count(),
        1_usize
    );
    assert_eq!(
        report
            .rows
            .iter()
            .filter(|row| row.rule == project_id)
            .count(),
        1_usize,
        "ProjectOnly rule reading pack-wide RelationInput(1) must emit its row"
    );
}

#[test]
fn observation_binding_wires_distinct_producer_output_to_consumer_name() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("obs.demo"), "fn_bad\n").expect("write demo");

    let producer_id = rule_id("PROD001").expect("producer id");
    let consumer_id = rule_id("RUF100").expect("consumer id");
    let producer_query = query_of(
        "let f = select name, file, span from \"function\";\nlet ruf100_used = select file, span, name as code from f;\nobserve ruf100_used as noqa_matches;\nemit f subject \"file\" key(\"span\");",
    )
    .expect("producer query");
    let consumer_query = query_of(
        "let hits = select file, span, code from suppression_matches;\nemit hits subject \"file\" key(\"span\");",
    )
    .expect("consumer query");

    let mut rules = BTreeMap::new();
    let _old1 = rules.insert(
        producer_id.clone(),
        NamedQuery {
            query: producer_query,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );
    let _old2 = rules.insert(
        consumer_id.clone(),
        NamedQuery {
            query: consumer_query,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: vec![ObservationBinding {
                name: ObservationName::from(String::from("suppression_matches")),
                output: ObservationName::from(String::from("noqa_matches")),
                columns: vec![
                    ColumnName::from(String::from("file")),
                    ColumnName::from(String::from("span")),
                    ColumnName::from(String::from("code")),
                ],
                producers: ProducerSelection::Named(vec![producer_id.clone()]),
            }],
        },
    );

    let linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo registrations"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let req = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: dir.path().to_path_buf(),
        project_search_scope: ProjectSearchScope::default(),
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    };
    let answers = linter.lint(vec![req]);
    let report = answers[0]
        .as_ref()
        .expect("consumer referencing suppression_matches bound to noqa_matches must succeed");
    assert_eq!(
        report
            .rows
            .iter()
            .filter(|row| row.rule == producer_id)
            .count(),
        1_usize
    );
    assert_eq!(
        report
            .rows
            .iter()
            .filter(|row| row.rule == consumer_id)
            .count(),
        1_usize,
        "consumer must receive and emit producer's noqa_matches rows via suppression_matches"
    );
}

#[test]
fn filesystem_executable_rules_emit_for_both_true_and_false() {
    let dir = tempfile::tempdir().expect("tempdir");
    let exe_id = rule_id("EXE002-true").expect("exe true id");
    let non_exe_id = rule_id("EXE001-false").expect("exe false id");

    let q_true = query_of(
        "let e = select path as file from \"filesystem.executable\" where executable = \"true\";\nemit e subject \"file\" key(\"file\");",
    )
    .expect("exe true query");
    let q_false = query_of(
        "let e = select path as file from \"filesystem.executable\" where executable = \"false\";\nemit e subject \"file\" key(\"file\");",
    )
    .expect("exe false query");

    let mut rules = BTreeMap::new();
    let _old1 = rules.insert(
        exe_id.clone(),
        NamedQuery {
            query: q_true,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );
    let _old2 = rules.insert(
        non_exe_id.clone(),
        NamedQuery {
            query: q_false,
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );

    let sources = vec![
        CaseSource {
            path: FilePath::from(String::from("run.demo")),
            text: SourceText::from(String::from("fn_bad\n")),
            executable: ExecutablePermission::PosixExecutable,
        },
        CaseSource {
            path: FilePath::from(String::from("lib.demo")),
            text: SourceText::from(String::from("fn_bad\n")),
            executable: ExecutablePermission::PosixNotExecutable,
        },
    ];

    let linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo registrations"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let req = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: dir.path().to_path_buf(),
        project_search_scope: ProjectSearchScope::default(),
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Given(sources),
        beside: Vec::new(),
    };
    let answers = linter.lint(vec![req]);
    let report = answers[0]
        .as_ref()
        .expect("filesystem.executable rules must succeed");

    let true_files: Vec<&Slot> = report
        .rows
        .iter()
        .filter(|row| row.rule == exe_id)
        .map(|row| &row.subject)
        .collect();
    let false_files: Vec<&Slot> = report
        .rows
        .iter()
        .filter(|row| row.rule == non_exe_id)
        .map(|row| &row.subject)
        .collect();

    assert_eq!(
        true_files,
        vec![&Slot::Value(Cell::File(FilePath::from(String::from(
            "run.demo"
        ))))],
        "executable = true rule must emit only run.demo"
    );
    assert_eq!(
        false_files,
        vec![&Slot::Value(Cell::File(FilePath::from(String::from(
            "lib.demo"
        ))))],
        "executable = false rule must emit only lib.demo"
    );
}

#[test]
fn proved_per_file_project_rule_executes_in_scan_with_zero_handover_and_exact_findings() {
    let dir = tempfile::tempdir().expect("tempdir");
    let query_text = "let raw_ids = select file, \"module-name\" as name from \"module-identity\";\nlet ids = select file from raw_ids where name = \"BadMod\";\nlet nodes = select id, file, span from \"function\";\nlet hits = select l.id as id, l.file as file, l.span as span from nodes as l join ids as r on l.file = r.file;\nemit hits subject file key(id);";
    let id = rule_id("bad_mod_fn").expect("rule id");
    let mut rules = BTreeMap::new();
    let _prev = rules.insert(
        id,
        NamedQuery {
            query: query_of(query_text).expect("query parses"),
            applicability: QueryApplicability::Always,
            parameters: BTreeMap::new(),
            include: Vec::new(),
            exclude: Vec::new(),
            observations: Vec::new(),
        },
    );
    let sources = vec![
        CaseSource {
            path: FilePath::from(String::from("pkg/bad.demo")),
            text: SourceText::from(String::from("fn_alpha\n")),
            executable: ExecutablePermission::PosixNotExecutable,
        },
        CaseSource {
            path: FilePath::from(String::from("pkg/good.demo")),
            text: SourceText::from(String::from("fn_beta\n")),
            executable: ExecutablePermission::PosixNotExecutable,
        },
    ];
    let instruments = RecordingInstruments::default();
    let linter = Linter::instrumented(
        fixtures::module_id_demo_registrations(instruments.clone())
            .expect("module_id demo registrations"),
        WorkerPool::current_thread(instruments.clone()),
        CacheAdapter::off(),
        ReportAdapter::off(),
    );
    let req = QueryRequest {
        project_inputs: ProjectAuthorityInputs {
            repository: RepositorySource::FromCorpus,
            inventory: ClosedInventory::FromCorpus,
        },
        given_project_inventory: GivenProjectInventory::default(),
        source_language: SourceLanguage::Recognized,
        root: dir.path().to_path_buf(),
        project_search_scope: ProjectSearchScope::default(),
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Given(sources),
        beside: Vec::new(),
    };
    let answers = linter.lint(vec![req]);
    let report = answers[0]
        .as_ref()
        .expect("FileSlice module-identity rule must succeed");
    assert_eq!(report.rows.len(), 1_usize);
    assert_eq!(
        report.rows[0].subject,
        Slot::Value(Cell::File(FilePath::from(String::from("pkg/bad.demo"))))
    );
    let completed = instruments
        .completed
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    assert!(
        !completed.iter().any(|name| name == "execute.carry.gather"),
        "Proved FileSlice rule must run 100% during Scan with zero carry gathers; completed={completed:?}"
    );
}

#[test]
fn single_probe_budget_on_cross_file_runner_verify_and_strict_root_canonicalization() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("alpha.demo"), "fn_alpha").expect("write alpha");
    fs::write(dir.path().join("beta.demo"), "fn_beta").expect("write beta");
    let manifest_path = dir.path().join(OBSERVED_MANIFEST_PATH);
    if let Some(parent) = manifest_path.parent() {
        fs::create_dir_all(parent).expect("create manifest dir");
    }
    fs::write(manifest_path, "manifest").expect("write manifest");

    // 1. `WorkerPool::verify()` dispatches a real probe on the pool's recorded instruments.
    let verify_kit = RecordingInstruments::default();
    let pool = WorkerPool::with_workers(
        Workers(NonZeroUsize::new(2_usize).expect("non-zero")),
        verify_kit.clone(),
    );
    pool.verify().expect("2-worker Rayon pool verifies cleanly");
    assert_eq!(
        verify_kit.count_completed("scheduler.on_owner"),
        1_usize,
        "WorkerPool::verify() must execute an owner probe on the pool kit"
    );
    assert_eq!(
        verify_kit.count_completed("scheduler.spread"),
        1_usize,
        "WorkerPool::verify() must execute a spread probe on the pool kit"
    );

    // 2. Cross-file `Runner::instrumented` probes `memory.budget` exactly once per run across
    //    pre-run, cross-file evaluation, and publish gates.
    let cf_kit = RecordingInstruments::default();
    let runner = Runner::instrumented(
        fixtures::observing_demo_registrations(cf_kit.clone()).expect("observing demo"),
        WorkerPool::current_thread(cf_kit.clone()),
        MemoryBudget::FractionOfTotal(BasisPoints(10_000_u16)),
    );
    let report = runner
        .run(RunRequest {
            root: dir.path().to_path_buf(),
            queries: vec![query_of(FILE_PACKAGE_QUERY).expect("cross-file query")],
            limit: RowLimit::default(),
        })
        .expect("cross-file runner succeeds");
    assert_eq!(report.rows.len(), 2_usize);
    assert_eq!(
        cf_kit.count_completed("memory.budget"),
        1_usize,
        "cross-file Runner::run must probe host memory.budget() exactly once"
    );

    // 3. `/repo/missing/../existing` must NEVER lexically collapse into `/repo/existing`.
    let linter = Linter::new(
        fixtures::observing_demo_registrations(InstrumentsOff).expect("observing demo"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let non_existent_dotdot = dir
        .path()
        .join("does-not-exist")
        .join("..")
        .join("alpha.demo");
    let dotdot_answers = linter.lint(vec![walked_request(
        &non_existent_dotdot,
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    )]);
    assert!(
        matches!(
            dotdot_answers.as_slice(),
            [Err(QueryError::Io {
                what: Port::Corpus,
                ..
            })]
        ),
        "non-existent parent with `..` must fail with Io(Corpus), got {dotdot_answers:?}"
    );

    // 4. `RepositorySource::Disk(path)` canonicalizes consistently with `request.root` across symlinks.
    #[cfg(unix)]
    {
        let link_parent = tempfile::tempdir().expect("link parent");
        let symlink_root = link_parent.path().join("repo-link");
        std::os::unix::fs::symlink(dir.path(), &symlink_root).expect("symlink repo");
        let mut req = walked_request(
            &symlink_root,
            rule_id("pkg-files").expect("rule id"),
            query_of(FILE_PACKAGE_QUERY).expect("query"),
        );
        req.project_inputs.repository = RepositorySource::Disk(dir.path().to_path_buf());
        let answers = linter.lint(vec![req]);
        let sym_report = answers[0]
            .as_ref()
            .expect("symlinked request.root matching canonical RepositorySource::Disk succeeds");
        assert_eq!(sym_report.rows.len(), 2_usize);
    }
}

#[test]
fn given_isolation_empty_listed_root_and_unidentified_session_tally() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("alpha.demo"), "fn_alpha").expect("write alpha");

    // 1. `Corpus::Given` with `CacheAdapter::at(dir)` performs ZERO disk I/O in the cache dir.
    let given_cache_dir = tempfile::tempdir().expect("given cache dir");
    let given_linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::at(given_cache_dir.path().to_path_buf()),
    );
    let given_answers = given_linter.lint(vec![given_request(
        Path::new("virtual-root"),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
        vec![CaseSource {
            path: FilePath::from(String::from("in_mem.demo")),
            text: SourceText::from(String::from("fn_mem")),
            executable: ExecutablePermission::default(),
        }],
    )]);
    let given_report = given_answers[0]
        .as_ref()
        .expect("Corpus::Given succeeds with CacheAdapter::at");
    assert_eq!(given_report.rows.len(), 1_usize);
    assert_eq!(
        fs::read_dir(given_cache_dir.path())
            .expect("read cache dir")
            .count(),
        0_usize,
        "Corpus::Given must write zero files into CacheAdapter::at directory"
    );

    // 2. Empty disk root `""` is rejected with `Io(Corpus)` even with `CorpusListing::Listed`.
    let linter = Linter::new(
        fixtures::demo_registrations(DemoWalk::default()).expect("demo"),
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
    );
    let mut empty_listed_req = walked_request(
        Path::new(""),
        rule_id("fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    );
    empty_listed_req.corpus = Corpus::Disk(CorpusListing::Listed(PathList(vec![FilePath::from(
        String::from("Cargo.toml"),
    )])));
    let empty_answers = linter.lint(vec![empty_listed_req]);
    assert!(
        matches!(
            empty_answers.as_slice(),
            [Err(QueryError::Io {
                what: Port::Corpus,
                ..
            })]
        ),
        "empty root with CorpusListing::Listed must fail with Io(Corpus), got {empty_answers:?}"
    );
}

#[test]
fn with_provider_with_connections_and_custom_report_work_end_to_end() {
    let dir = tempfile::tempdir().expect("tempdir");
    fs::write(dir.path().join("alpha.demo"), "fn_via_provider").expect("write demo");

    let (regs, first_num) = LanguageRegistrations::instrumented(InstrumentsOff)
        .with_provider(|wiring| fixtures::build_demo_connection(&wiring, "demo"))
        .expect("with_provider registration succeeds");
    assert_eq!(u32::from(first_num), 0_u32);

    // Chaining `with_connections` with an additional connection works and assigns ordinal 1.
    let (regs, extra_nums) = regs
        .with_connections(|wiring| {
            Ok(vec![fixtures::build_demo_connection(
                &wiring,
                "demo-extra",
            )?])
        })
        .expect("with_connections succeeds");
    assert_eq!(
        extra_nums
            .iter()
            .map(|num| u32::from(*num))
            .collect::<Vec<_>>(),
        vec![1_u32]
    );

    // Duplicate language name via `with_provider` is rejected.
    let dup = regs
        .clone()
        .with_provider(|wiring| fixtures::build_demo_connection(&wiring, "demo"));
    assert!(matches!(
        dup,
        Err(RegistrationError::DuplicateLanguage { name }) if name.as_ref() == "demo"
    ));

    // Custom `ReportAdapter::custom` captures the round tally alongside real lint rows.
    let recorder = RecordingReport::default();
    let linter = Linter::instrumented(
        regs,
        WorkerPool::current_thread(InstrumentsOff),
        CacheAdapter::off(),
        ReportAdapter::custom(recorder.clone()),
    );
    let answers = linter.lint(vec![walked_request(
        dir.path(),
        rule_id("provider-fns").expect("rule id"),
        query_of(FUNCTION_QUERY).expect("query"),
    )]);
    let report = answers[0]
        .as_ref()
        .expect("lint with with_provider + with_connections succeeds");
    assert_eq!(report.rows.len(), 1_usize);
    assert_eq!(
        recorder.snapshot().len(),
        1_usize,
        "ReportAdapter::custom must receive the completed round tally"
    );
}
