// tastemaker-ignore[idiomatic.arch/file-length]: the test data of the check, up and down use cases, which share one scenario over fakes and one measured product on disk; the use-case spec keeps a non-contract use case's fixtures in this one file (a `fixtures/` directory is refused by contract-only-files), so it cannot be split one fixture per file.
//! The test data of the use cases: a product over the fakes of every port, its one tool `lint` printing a SARIF log
//! of two violations in `src/a.rs`, its lock empty.

use std::sync::Arc;

use super::types::{Against, CheckPorts, CheckReport, CheckRequest, Fixing, Reuse};
use super::use_case::CheckUseCaseImpl;
use crate::application::accepted_state::service::AcceptedState;
use crate::application::cached_report::service::CachedReport;
use crate::outbound::bmf::fixtures::fake::BmfFake;
use crate::outbound::bmf::interface::BmfPort;
use crate::outbound::check_store::fixtures::fake::CheckStoreFake;
use crate::outbound::check_store::interface::CheckStorePort;
use crate::outbound::clock::fixtures::fake::ClockFake;
use crate::outbound::digest::fixtures::fake::DigestFake;
use crate::outbound::junit::fixtures::fake::JunitFake;
use crate::outbound::lock::fixtures::fake::LockFake;
use crate::outbound::lock::interface::LockPort;
use crate::outbound::manifest::fixtures::fake::ManifestFake;
use crate::outbound::matching::fixtures::fake::MatchingFake;
use crate::outbound::repository::fixtures::fake::RepositoryFake;
use crate::outbound::sarif::fixtures::fake::{SarifFake, ignored, reading, result};
use crate::outbound::sources::fixtures::fake::SourcesFake;
use crate::outbound::tools::fixtures::fake::ToolsFake;
use crate::outbound::tools::types::{Captured, Completion, Ending};
use asymptote_values::domain::manifest::types::{Argument, Argv, Fix, Group, Groups, ProductRoot};
use asymptote_values::domain::operations::types::PerfRecord;
use asymptote_values::domain::violations::types::{RepoPath, ToolId};

/// The product's root.
pub const ROOT: &str = "/repo/p";
/// What the tool prints, which the SARIF fake reads as the two violations.
pub const LOG: &str = "lint-log";

/// A product over fakes, each shared so a test reads what the use case did to it.
#[derive(Debug)]
pub struct Scenario {
    /// Its `asymptote.toml`.
    pub manifest: Arc<ManifestFake>,
    /// Its lock.
    pub lock: Arc<LockFake>,
    /// Its tools.
    pub tools: Arc<ToolsFake>,
    /// Their SARIF.
    pub sarif: Arc<SarifFake>,
    /// Their Bencher Metric Format.
    pub bmf: Arc<BmfFake>,
    /// Their `JUnit` reports.
    pub junit: Arc<JunitFake>,
    /// Its files.
    pub sources: Arc<SourcesFake>,
    /// Fingerprints and digests.
    pub digest: Arc<DigestFake>,
    /// Its cache.
    pub store: Arc<CheckStoreFake>,
    /// Its history.
    pub repository: Arc<RepositoryFake>,
    /// Today.
    pub clock: Arc<ClockFake>,
    /// Globs.
    pub matching: Arc<MatchingFake>,
}

/// The product: the tool `lint`, exiting 1 with the log of two violations, on lines 1 and 2 of `src/a.rs`.
#[must_use]
pub fn scenario() -> Scenario {
    Scenario {
        manifest: Arc::new(ManifestFake::of(ROOT, &["lint"])),
        lock: Arc::new(LockFake::default()),
        tools: Arc::new(ToolsFake::default().answering("lint", 1, LOG)),
        sarif: Arc::new(reading(
            LOG,
            vec![result("src/a.rs", 1), result("src/a.rs", 2)],
        )),
        bmf: Arc::new(BmfFake::default()),
        junit: Arc::new(JunitFake::default()),
        sources: Arc::new(SourcesFake::holding(&[(
            "src/a.rs",
            "fn a() {}\nfn b() {}\n",
        )])),
        digest: Arc::new(DigestFake),
        store: Arc::new(CheckStoreFake::default()),
        repository: Arc::new(RepositoryFake {
            files: vec![RepoPath("src/a.rs".into())],
            ..RepositoryFake::default()
        }),
        clock: Arc::new(ClockFake),
        matching: Arc::new(MatchingFake),
    }
}

/// The product of [`scenario`] whose tool has a fix command, `lint-fix`, that ends as `ending`, saying `said` on
/// stderr.
#[must_use]
pub fn fixing(ending: Ending, said: &str) -> Scenario {
    let mut manifest = ManifestFake::of(ROOT, &["lint"]);
    for tool in &mut manifest.manifest.tools {
        tool.fix = Fix::Command(Argv(vec![Argument("lint-fix".into())]));
    }
    let mut tools = ToolsFake::default().answering("lint", 1, LOG);
    tools.answers.extend([(
        Argument("lint-fix".into()),
        Completion {
            ending,
            stdout: Captured::default(),
            stderr: Captured(said.into()),
        },
    )]);
    Scenario {
        manifest: Arc::new(manifest),
        tools: Arc::new(tools),
        ..scenario()
    }
}

/// The product of [`scenario`], each of its two violations suppressed by an in-source ignore.
#[must_use]
pub fn ignoring() -> Scenario {
    with_sarif(
        scenario(),
        reading(LOG, vec![ignored("src/a.rs", 1), ignored("src/a.rs", 2)]),
    )
}

/// `check` over the scenario's fakes.
#[must_use]
pub fn use_case(scenario: &Scenario) -> CheckUseCaseImpl {
    use_case_with(
        scenario,
        Arc::clone(&scenario.lock),
        Arc::clone(&scenario.store),
        Arc::clone(&scenario.bmf),
    )
}

/// Use the scenario's commands with the selected persistence adapters and metric reader.
pub(crate) fn use_case_with<L, S, B>(
    scenario: &Scenario,
    lock: Arc<L>,
    store: Arc<S>,
    bmf: Arc<B>,
) -> CheckUseCaseImpl
where
    L: LockPort + 'static,
    S: CheckStorePort + 'static,
    B: BmfPort + 'static,
{
    CheckUseCaseImpl::new(CheckPorts {
        manifest: Arc::<ManifestFake>::clone(&scenario.manifest),
        accepted: AcceptedState::new(
            Arc::<L>::clone(&lock),
            Arc::<RepositoryFake>::clone(&scenario.repository),
        ),
        tools: Arc::<ToolsFake>::clone(&scenario.tools),
        sarif: Arc::<SarifFake>::clone(&scenario.sarif),
        bmf,
        junit: Arc::<JunitFake>::clone(&scenario.junit),
        lock,
        sources: Arc::<SourcesFake>::clone(&scenario.sources),
        digest: Arc::<DigestFake>::clone(&scenario.digest),
        store,
        repository: Arc::<RepositoryFake>::clone(&scenario.repository),
    })
}

/// The request of a plain check of the scenario's product, against its lock.
#[must_use]
pub fn request() -> CheckRequest {
    CheckRequest {
        start: ProductRoot(ROOT.into()),
        against: Against::Lock,
        fixing: Fixing::Report,
        groups: Groups::All,
        tools: Vec::new(),
        writing: crate::domain::ratchet::types::Writing::Write,
        mode: super::types::CheckMode::Run,
        jobs: super::types::Concurrency::Manifest,
    }
}

/// The scenario with its SARIF fake replaced.
#[must_use]
pub fn with_sarif(scenario: Scenario, sarif: SarifFake) -> Scenario {
    Scenario {
        sarif: Arc::new(sarif),
        ..scenario
    }
}

/// `up` over the scenario's fakes.
#[must_use]
pub fn up(scenario: &Scenario) -> crate::inbound::use_cases::up::use_case::UpUseCaseImpl {
    up_with(
        scenario,
        Arc::clone(&scenario.lock),
        Arc::clone(&scenario.store),
    )
}

/// Use the scenario's commands, history, clock and digests with the selected persistence adapters.
pub(crate) fn up_with<L, S>(
    scenario: &Scenario,
    lock: Arc<L>,
    store: Arc<S>,
) -> crate::inbound::use_cases::up::use_case::UpUseCaseImpl
where
    L: LockPort + 'static,
    S: CheckStorePort + 'static,
{
    crate::inbound::use_cases::up::use_case::UpUseCaseImpl::new(
        crate::inbound::use_cases::up::use_case::UpPorts {
            accepted: AcceptedState::new(
                Arc::<L>::clone(&lock),
                Arc::<RepositoryFake>::clone(&scenario.repository),
            ),
            report: CachedReport::new(Arc::<SourcesFake>::clone(&scenario.sources)),
            manifest: Arc::<ManifestFake>::clone(&scenario.manifest),
            lock,
            store,
            repository: Arc::<RepositoryFake>::clone(&scenario.repository),
            clock: Arc::<ClockFake>::clone(&scenario.clock),
            matching: Arc::<MatchingFake>::clone(&scenario.matching),
        },
    )
}

/// `down` over the scenario's fakes.
#[must_use]
pub fn down(scenario: &Scenario) -> crate::inbound::use_cases::down::use_case::DownUseCaseImpl {
    crate::inbound::use_cases::down::use_case::DownUseCaseImpl::new(
        crate::inbound::use_cases::down::use_case::DownPorts {
            accepted: AcceptedState::new(
                Arc::<LockFake>::clone(&scenario.lock),
                Arc::<RepositoryFake>::clone(&scenario.repository),
            ),
            report: CachedReport::new(Arc::<SourcesFake>::clone(&scenario.sources)),
            manifest: Arc::<ManifestFake>::clone(&scenario.manifest),
            lock: Arc::<LockFake>::clone(&scenario.lock),
            store: Arc::<CheckStoreFake>::clone(&scenario.store),
            repository: Arc::<RepositoryFake>::clone(&scenario.repository),
            clock: Arc::<ClockFake>::clone(&scenario.clock),
        },
    )
}

/// The request of `up` with `selectors` and the reason `why`.
#[must_use]
pub fn up_request(
    selectors: asymptote_values::domain::selection::types::Selectors,
) -> crate::inbound::use_cases::up::types::UpRequest {
    crate::inbound::use_cases::up::types::UpRequest {
        start: ProductRoot(ROOT.into()),
        reason: asymptote_values::domain::operations::types::Reason("why".into()),
        selectors,
        writing: crate::domain::ratchet::types::Writing::Write,
    }
}

/// The request of `down`.
#[must_use]
pub fn down_request() -> crate::inbound::use_cases::down::types::DownRequest {
    crate::inbound::use_cases::down::types::DownRequest {
        start: ProductRoot(ROOT.into()),
        tools: Vec::new(),
        writing: crate::domain::ratchet::types::Writing::Write,
    }
}

/// The product the group and perf scenarios check, on disk: `lint` (SARIF, nothing found), `bench` (Bencher Metric
/// Format, group `perf`, `wall-ms` allowed 5% over its best) and `unit` (group `test`, exiting `unit_exit`), in a git repository, so its inputs are listed.
///
/// # Errors
///
/// When the directory cannot be written or git refuses to make it a repository.
pub fn measured_product(bench: &str, unit_exit: i32) -> std::io::Result<tempfile::TempDir> {
    let product = tempfile::tempdir()?;
    let root = product.path();
    std::fs::write(
        root.join("lint.sarif"),
        r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"lint","rules":[]}},"results":[]}]}"#,
    )?;
    std::fs::write(root.join("bench.json"), bench)?;
    std::fs::write(
        root.join("asymptote.toml"),
        format!(
            "[[tools]]\nid=\"lint\"\nrun=[\"sh\",\"-c\",\"cat lint.sarif\"]\ngroups=[\"lint\"]\noutput=\"sarif\"\n\n[[tools]]\nid=\"bench\"\nrun=[\"sh\",\"-c\",\"cat bench.json\"]\ngroups=[\"perf\"]\noutput=\"bmf\"\ntolerance-percent={{wall-ms=5}}\n\n[[tools]]\nid=\"unit\"\nrun=[\"sh\",\"-c\",\"exit {unit_exit}\"]\ngroups=[\"test\"]\n"
        ),
    )?;
    for arguments in [["init", "-q"], ["add", "-A"]] {
        let git = std::process::Command::new("git")
            .args(arguments)
            .current_dir(root)
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .env_remove("GIT_INDEX_FILE")
            .output()?;
        if !git.status.success() {
            return Err(std::io::Error::other(format!(
                "git {} failed: {}",
                arguments.join(" "),
                String::from_utf8_lossy(&git.stderr)
            )));
        }
    }
    Ok(product)
}

/// A perf record of tool `bench`, benchmark `c`, at `measure`: best `best`.
#[must_use]
pub fn perf_record(measure: &str, best: f64) -> PerfRecord {
    use asymptote_values::domain::operations::types::{
        BenchmarkName, MeasureName, Number, PerfKey,
    };
    PerfRecord {
        key: PerfKey {
            tool: ToolId("bench".into()),
            benchmark: BenchmarkName("c".into()),
            measure: MeasureName(measure.into()),
        },
        best: Number(best),
        reasons: vec![asymptote_values::domain::operations::types::Reason(
            "seeded".into(),
        )],
    }
}

/// Writes `records` to the lock of the product at `root` in one operation.
///
/// # Errors
///
/// When the lock cannot be written.
pub fn seed_lock(
    root: &std::path::Path,
    records: Vec<PerfRecord>,
) -> Result<(), crate::outbound::lock::errors::LockError> {
    use asymptote_values::domain::operations::types::Operation;
    // The new operation's id is not needed: a scenario reads the lock back from disk.
    crate::outbound::lock::factory::toml(ProductRoot(root.display().to_string().into())).append(
        &Operation {
            parents: Vec::new(),
            covers: Vec::new(),
            accepted: Vec::new(),
            removed: Vec::new(),
            perf: records,
            perf_removed: Vec::new(),
        },
    )?;
    Ok(())
}

/// The best the lock holds for `wall-ms` of tool `bench`, and how many operations it holds.
///
/// # Errors
///
/// When the lock cannot be read or folded.
pub fn lock_state(
    root: &std::path::Path,
) -> Result<String, crate::inbound::use_cases::check::errors::CheckError> {
    let operations =
        crate::outbound::lock::factory::toml(ProductRoot(root.display().to_string().into()))
            .read()?
            .0;
    let folded = asymptote_values::domain::operations::service::fold(&operations)?;
    let best = folded
        .perf
        .iter()
        .find(|record| &*record.key.measure.0 == "wall-ms")
        .map_or_else(|| "-".to_owned(), |record| record.best.0.to_string());
    Ok(format!("best {best}; operations {}", operations.len()))
}

/// What a measured scenario runs, and what `up` is asked after it.
#[derive(Debug)]
pub struct Scene {
    /// What `bench` prints.
    pub bench: String,
    /// The exit of `unit`.
    pub unit: i32,
    /// The lock's perf records.
    pub records: Vec<PerfRecord>,
    /// The groups it selects.
    pub groups: Groups,
    /// Whether each tool's fix runs first.
    pub fixing: Fixing,
    /// The tools `up` is asked for.
    pub tools: Vec<ToolId>,
    /// The groups of the checks made first, each after the one before it.
    pub before: Vec<Groups>,
}

/// A scene whose `bench` prints `bench`: with every group, an empty lock and nothing asked of `up`.
fn base(bench: String) -> Scene {
    Scene {
        bench,
        unit: 0,
        records: Vec::new(),
        groups: Groups::All,
        fixing: Fixing::Report,
        tools: Vec::new(),
        before: Vec::new(),
    }
}

/// The scene a scenario's input names, or the input when none is.
///
/// # Errors
///
/// The input.
pub fn scene(input: &str) -> Result<Scene, String> {
    let wall = |value: &str| format!(r#"{{"c": {{"wall-ms": {{"value": {value}}}}}}}"#);
    let held = || vec![perf_record("wall-ms", 100.0)];
    let against_held = |value: &str| Scene {
        records: held(),
        ..base(wall(value))
    };
    let only = |group: &str| Groups::Only(vec![Group(group.into())]);
    let many = "\"m0\": {\"value\": 0}, \"m1\": {\"value\": 1}, \"m2\": {\"value\": 2}, \"m3\": {\"value\": 3}, \"m4\": {\"value\": 4}, \"m5\": {\"value\": 5}, \"m6\": {\"value\": 6}, \"m7\": {\"value\": 7}, \"m8\": {\"value\": 8}, \"m9\": {\"value\": 9}, \"m10\": {\"value\": 10}, \"m11\": {\"value\": 11}, \"m12\": {\"value\": 12}";
    Ok(match input {
        "unseeded" | "seed" => base(wall("100")),
        "regressed" | "raise" => against_held("120"),
        "improved" => against_held("70"),
        "held" => against_held("100"),
        // Over its best of 100 by less than, and by more than, the 5% the product's `asymptote.toml` states for `wall-ms`.
        "tolerated" => against_held("104"),
        "beyond-tolerance" => against_held("106"),
        "resolved" => Scene {
            records: vec![perf_record("wall-ms", 100.0), perf_record("cpu-ms", 100.0)],
            ..base(r#"{"c": {"cpu-ms": {"value": 100}}}"#.to_owned())
        },
        "lint-group" => Scene {
            unit: 1,
            records: held(),
            groups: only("lint"),
            ..base(wall("500"))
        },
        "perf-group" => Scene {
            unit: 1,
            records: held(),
            groups: only("perf"),
            ..base(wall("120"))
        },
        "two-groups" => Scene {
            unit: 1,
            groups: Groups::Only(vec![Group("lint".into()), Group("perf".into())]),
            ..base(wall("100"))
        },
        "failing-test" => Scene {
            unit: 1,
            records: held(),
            ..base(wall("100"))
        },
        "all-then-lint" => Scene {
            before: vec![Groups::All, only("lint")],
            ..base(wall("100"))
        },
        "test-group" => Scene {
            unit: 1,
            groups: only("test"),
            ..base(wall("500"))
        },
        "improved-fixing" => Scene {
            fixing: Fixing::Fix,
            ..against_held("70")
        },
        "seed-tool" => Scene {
            tools: vec![ToolId("bench".into())],
            ..base(wall("100"))
        },
        "many" => base(format!("{{\"c\": {{{many}}}}}")),
        "other-tool" => Scene {
            tools: vec![ToolId("lint".into())],
            ..base(wall("100"))
        },
        other => return Err(format!("unknown measured case: {other}")),
    })
}

/// The scenario after a commit: the same product, files, cache and lock, under another head.
#[must_use]
pub fn after_a_commit(scenario: Scenario) -> Scenario {
    Scenario {
        repository: Arc::new(RepositoryFake {
            head: asymptote_values::domain::renames::types::Head::Commit(
                asymptote_values::domain::operations::types::Revision("another-head".into()),
            ),
            files: vec![RepoPath("src/a.rs".into())],
            ..RepositoryFake::default()
        }),
        ..scenario
    }
}

/// The product whose one tool reads the git range `origin/main..HEAD`.
#[must_use]
pub fn reading_a_range() -> Scenario {
    let mut fake = ManifestFake::of(ROOT, &["lint"]);
    for tool in &mut fake.manifest.tools {
        tool.run = Argv(vec![
            Argument("lint".into()),
            Argument("origin/main..HEAD".into()),
        ]);
    }
    Scenario {
        manifest: Arc::new(fake),
        ..scenario()
    }
}

/// The product with a second tool, `docs`, beside `lint`: `lint` reads `src/` and `docs` reads `docs/`, each
/// printing the log of [`scenario`].
#[must_use]
pub fn two_tools() -> Scenario {
    let fake = ManifestFake::of(ROOT, &["lint", "docs"]);
    Scenario {
        manifest: Arc::new(fake),
        tools: Arc::new(
            ToolsFake::default()
                .answering("lint", 1, LOG)
                .answering("docs", 1, LOG),
        ),
        sources: Arc::new(SourcesFake::holding(&[
            ("src/a.rs", "fn a() {}\nfn b() {}\n"),
            ("docs/guide.md", "# Guide\n"),
        ])),
        repository: Arc::new(RepositoryFake {
            files: vec![
                RepoPath("docs/guide.md".into()),
                RepoPath("src/a.rs".into()),
            ],
            ..RepositoryFake::default()
        }),
        ..scenario()
    }
}

/// The product with a perf tool `bench` beside `lint`: its median of `wall-ms` is 70.
#[must_use]
pub fn improving() -> Scenario {
    use asymptote_values::domain::manifest::types::{Output, Seconds, Tool};
    let mut fake = ManifestFake::of(ROOT, &["lint"]);
    fake.manifest.tools.push(Tool {
        target: asymptote_values::domain::manifest::types::Target::Always,
        id: ToolId("bench".into()),
        run: Argv(vec![Argument("bench".into())]),
        fix: Fix::Absent,
        output: Output::Bmf,
        groups: vec![Group("perf".into())],
        timeout: Seconds(60),
        tolerance: std::collections::BTreeMap::new(),
        direction: std::collections::BTreeMap::new(),
        isolation: asymptote_values::domain::manifest::types::Isolation::Shared,
    });
    Scenario {
        manifest: Arc::new(fake),
        tools: Arc::new(ToolsFake::default().answering("lint", 1, LOG).answering(
            "bench",
            0,
            "bench-log",
        )),
        bmf: Arc::new(crate::outbound::bmf::fixtures::fake::reading(
            "bench-log",
            vec![crate::outbound::bmf::fixtures::fake::measurement(
                "c", "wall-ms", 70.0,
            )],
        )),
        ..scenario()
    }
}

/// A check of the `improving` product, whose lock holds a best of 100 for the measure: what it judged, whether it
/// rewrote the lock, and how many operations the lock holds after.
///
/// # Errors
///
/// When the lock cannot be written or the check cannot be made.
pub fn improved(
    fixing: Fixing,
    against: Against,
    scenario: &Scenario,
) -> Result<String, crate::inbound::use_cases::check::errors::CheckError> {
    use crate::inbound::use_cases::check::interface::CheckUseCase as _;
    use asymptote_values::domain::operations::types::Operation;
    scenario.lock.append(&Operation {
        parents: Vec::new(),
        covers: Vec::new(),
        accepted: Vec::new(),
        removed: Vec::new(),
        perf: vec![perf_record("wall-ms", 100.0)],
        perf_removed: Vec::new(),
    })?;
    let report = use_case(scenario).check(CheckRequest {
        against,
        fixing,
        ..request()
    })?;
    Ok(format!(
        "improved {} {:?}; operations {}",
        report.perf.improved.len(),
        report.perf.rewriting,
        scenario.lock.held().len()
    ))
}

/// A real command records the literal braces it received on each execution.
///
/// # Errors
///
/// Returns the filesystem or Git error when the temporary checkout cannot be created.
pub fn literal_product() -> std::io::Result<tempfile::TempDir> {
    let product = tempfile::tempdir()?;
    let root = product.path();
    std::fs::write(
        root.join("asymptote.toml"),
        r#"[[tools]]
id = "unit"
groups = ["check"]
run = ["git", "config", "--file", ".git/calls", "--add", "probe.argument", "{area}"]
fix = ["git", "config", "--file", ".git/calls", "--add", "probe.argument", "{fix}"]
"#,
    )?;
    let git = std::process::Command::new("git")
        .args(["init", "-q"])
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()?;
    if !git.status.success() {
        return Err(std::io::Error::other(format!(
            "git init failed: {}",
            String::from_utf8_lossy(&git.stderr)
        )));
    }
    Ok(product)
}

/// The complete observable result of the declared SARIF fixture, independent of any cached answer.
#[must_use]
pub fn expected_report(root: ProductRoot, has_finding: bool) -> CheckReport {
    use super::types::ToolRun;
    use asymptote_values::domain::judgement::types::{Inventory, Judgement, Run, Status, Verdict};
    use asymptote_values::domain::violations::types::{
        Fingerprint, Fingerprinted, Level, LineNumber, MessageText, Place, RuleId, Suppression,
        Violation,
    };
    let new = if has_finding {
        vec![Violation {
            path: RepoPath("src/a.rs".into()),
            place: Place::Line(LineNumber(1)),
            tool: ToolId("lint".into()),
            rule: RuleId("r".into()),
            level: Level::Warning,
            suppression: Suppression::Unsuppressed,
            message: MessageText("finding".into()),
            // The production digest fingerprints the source line, replacing the tool-supplied hash.
            fingerprint: Fingerprinted::Known(Fingerprint(2_039_020_613_143_530_717)),
        }]
    } else {
        Vec::new()
    };
    CheckReport {
        root,
        runs: vec![ToolRun {
            failure_output: asymptote_values::domain::reports::types::FailureOutput::Unavailable,
            run: Run {
                tool: ToolId("lint".into()),
                status: Status::Completed,
                inventory: Inventory::Declared([RuleId("r".into())].into()),
                reported: if has_finding {
                    [RuleId("r".into())].into()
                } else {
                    std::collections::BTreeSet::default()
                },
            },
            reuse: Reuse::Ran,
        }],
        outcome: Judgement {
            new,
            ..Judgement::default()
        },
        verdict: if has_finding {
            Verdict::Changed
        } else {
            Verdict::Pass
        },
        against: Against::Lock,
        perf: asymptote_values::domain::perf::types::PerfOutcome::default(),
        failed_fixes: Vec::new(),
        planned: Vec::new(),
    }
}

/// Runs `git` with `arguments` in `root`, failing if git exits nonzero.
fn run_git(root: &std::path::Path, arguments: &[&str]) -> std::io::Result<()> {
    let output = std::process::Command::new("git")
        .args(arguments)
        .current_dir(root)
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .env_remove("GIT_INDEX_FILE")
        .output()?;
    if !output.status.success() {
        return Err(std::io::Error::other(format!(
            "git {} failed: {}",
            arguments.join(" "),
            String::from_utf8_lossy(&output.stderr)
        )));
    }
    Ok(())
}

/// Builds a real Git repository adapter bound to `product`.
fn disk_repo(
    product: &ProductRoot,
) -> Arc<dyn crate::outbound::repository::interface::RepositoryPort> {
    use crate::outbound::repository;
    use crate::outbound::repository::interface::RepositoryPort as _;
    let lister =
        repository::factory::git(product.clone(), Ok(repository::types::Worktree::default()));
    Arc::new(repository::factory::git(product.clone(), lister.worktree()))
}

/// Builds a real-adapter `check` use case bound to `root`.
fn disk_check(root: &std::path::Path) -> CheckUseCaseImpl {
    use crate::outbound::{bmf, check_store, digest, junit, lock, manifest, sarif, sources, tools};
    let product = ProductRoot(root.display().to_string().into());
    let repo = disk_repo(&product);
    CheckUseCaseImpl::new(CheckPorts {
        manifest: Arc::new(manifest::factory::toml()),
        accepted: AcceptedState::new(
            Arc::new(lock::factory::toml(product.clone())),
            Arc::clone(&repo),
        ),
        tools: Arc::new(tools::factory::subprocess(
            tools::factory::ToolsConnection::default(),
        )),
        sarif: Arc::new(sarif::factory::serde_sarif()),
        bmf: Arc::new(bmf::factory::json()),
        junit: Arc::new(junit::factory::xml()),
        lock: Arc::new(lock::factory::toml(product.clone())),
        sources: Arc::new(sources::factory::disk(product)),
        digest: Arc::new(digest::factory::blake3()),
        store: Arc::new(check_store::factory::postcard(
            check_store::fixtures::fake::kept_beneath(root),
        )),
        repository: repo,
    })
}

/// Runs real `up` over the product at `root`, accepting all findings from the last check.
fn disk_up(root: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    use crate::inbound::use_cases::up::interface::UpUseCase as _;
    use crate::inbound::use_cases::up::types::UpRequest;
    use crate::inbound::use_cases::up::use_case::{UpPorts, UpUseCaseImpl};
    use crate::outbound::{check_store, clock, lock, manifest, matching, sources};
    let product = ProductRoot(root.display().to_string().into());
    let repo = disk_repo(&product);
    let service = UpUseCaseImpl::new(UpPorts {
        accepted: AcceptedState::new(
            Arc::new(lock::factory::toml(product.clone())),
            Arc::clone(&repo),
        ),
        report: CachedReport::new(Arc::new(sources::factory::disk(product.clone()))),
        manifest: Arc::new(manifest::factory::toml()),
        lock: Arc::new(lock::factory::toml(product)),
        store: Arc::new(check_store::factory::postcard(
            check_store::fixtures::fake::kept_beneath(root),
        )),
        repository: repo,
        clock: Arc::new(clock::factory::system()),
        matching: Arc::new(matching::factory::globset()),
    });
    let _report = service.up(UpRequest {
        start: ProductRoot(root.display().to_string().into()),
        reason: asymptote_values::domain::operations::types::Reason("accepted".into()),
        selectors: asymptote_values::domain::selection::types::Selectors::default(),
        writing: crate::domain::ratchet::types::Writing::Write,
    })?;
    Ok(())
}

/// Runs real `down` over the product at `root`, draining resolved records from the last check.
fn disk_down(root: &std::path::Path) -> Result<(), Box<dyn std::error::Error>> {
    use crate::inbound::use_cases::down::interface::DownUseCase as _;
    use crate::inbound::use_cases::down::types::DownRequest;
    use crate::inbound::use_cases::down::use_case::{DownPorts, DownUseCaseImpl};
    use crate::outbound::{check_store, clock, lock, manifest, sources};
    let product = ProductRoot(root.display().to_string().into());
    let repo = disk_repo(&product);
    let service = DownUseCaseImpl::new(DownPorts {
        accepted: AcceptedState::new(
            Arc::new(lock::factory::toml(product.clone())),
            Arc::clone(&repo),
        ),
        report: CachedReport::new(Arc::new(sources::factory::disk(product.clone()))),
        manifest: Arc::new(manifest::factory::toml()),
        lock: Arc::new(lock::factory::toml(product)),
        store: Arc::new(check_store::factory::postcard(
            check_store::fixtures::fake::kept_beneath(root),
        )),
        repository: repo,
        clock: Arc::new(clock::factory::system()),
    });
    let _report = service.down(DownRequest {
        start: ProductRoot(root.display().to_string().into()),
        tools: Vec::new(),
        writing: crate::domain::ratchet::types::Writing::Write,
    })?;
    Ok(())
}

/// Sets up a real Git repository with two targeted SARIF tools (`alpha` on `alpha/**`, `beta` on `beta/**`),
/// branching `pr` off `main` as named by `input`, ready for `check --diff main`.
///
/// # Errors
///
/// When filesystem, Git, or ratchet setup fails.
pub fn diff_product(input: &str) -> Result<tempfile::TempDir, Box<dyn std::error::Error>> {
    use crate::inbound::use_cases::check::interface::CheckUseCase as _;
    use asymptote_values::domain::operations::types::{
        Count, Day, Operation, Provenance, Reason, Record,
    };
    use asymptote_values::domain::violations::types::{
        Fingerprint, Key, Level, MessageText, RuleId, Standing,
    };
    let clean = r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"lint"}},"results":[]}]}"#;
    let found = r#"{"version":"2.1.0","runs":[{"tool":{"driver":{"name":"lint"}},"results":[{"ruleId":"r1","level":"error","message":{"text":"finding"},"locations":[{"physicalLocation":{"artifactLocation":{"uri":"alpha/a.rs"},"region":{"startLine":1}}}]}]}]}"#;
    let product = tempfile::tempdir()?;
    let root = product.path();
    std::fs::create_dir_all(root.join("alpha"))?;
    std::fs::create_dir_all(root.join("beta"))?;
    std::fs::write(
        root.join("asymptote.toml"),
        "[[tools]]\nid=\"alpha\"\ngroups=[\"ci\"]\ntarget=\"alpha/**\"\nrun=[\"sh\",\"-c\",\"cat alpha/lint.sarif\"]\noutput=\"sarif\"\n\n[[tools]]\nid=\"beta\"\ngroups=[\"ci\"]\ntarget=\"beta/**\"\nrun=[\"sh\",\"-c\",\"cat beta/lint.sarif\"]\noutput=\"sarif\"\n",
    )?;
    std::fs::write(root.join("alpha/a.rs"), "fn a() {}\n")?;
    std::fs::write(root.join("beta/b.rs"), "fn b() {}\n")?;
    let seeded_finding = matches!(input, "unresolved-stale" | "ratcheted-down");
    std::fs::write(
        root.join("alpha/lint.sarif"),
        if seeded_finding { found } else { clean },
    )?;
    std::fs::write(root.join("beta/lint.sarif"), clean)?;
    run_git(root, &["init", "-q", "-b", "main"])?;
    run_git(root, &["config", "user.email", "test@example.com"])?;
    run_git(root, &["config", "user.name", "Test"])?;
    run_git(root, &["add", "."])?;
    run_git(root, &["commit", "-qm", "base"])?;
    let plain = CheckRequest {
        start: ProductRoot(root.display().to_string().into()),
        ..request()
    };
    if seeded_finding {
        let _report = disk_check(root).check(plain.clone())?;
        disk_up(root)?;
        run_git(root, &["add", ".asymptote/operations"])?;
        run_git(root, &["commit", "-qm", "seed lock"])?;
    }
    run_git(root, &["switch", "-qc", "pr"])?;
    match input {
        "target-scoped" => {
            std::fs::write(root.join("alpha/a.rs"), "fn a() { let x = 1; }\n")?;
            run_git(root, &["add", "alpha/a.rs"])?;
            run_git(root, &["commit", "-qm", "edit alpha"])?;
        }
        "unratcheted" => {
            std::fs::write(root.join("alpha/a.rs"), "fn bad() {}\n")?;
            std::fs::write(root.join("alpha/lint.sarif"), found)?;
            run_git(root, &["add", "alpha"])?;
            run_git(root, &["commit", "-qm", "introduce finding"])?;
        }
        "ratcheted-up" => {
            std::fs::write(root.join("alpha/a.rs"), "fn bad() {}\n")?;
            std::fs::write(root.join("alpha/lint.sarif"), found)?;
            run_git(root, &["add", "alpha"])?;
            run_git(root, &["commit", "-qm", "introduce finding"])?;
            let _report = disk_check(root).check(plain)?;
            disk_up(root)?;
            run_git(root, &["add", ".asymptote/operations"])?;
            run_git(root, &["commit", "-qm", "ratchet up"])?;
        }
        "unresolved-stale" => {
            std::fs::write(root.join("alpha/a.rs"), "fn fixed() {}\n")?;
            std::fs::write(root.join("alpha/lint.sarif"), clean)?;
            run_git(root, &["add", "alpha"])?;
            run_git(root, &["commit", "-qm", "fix finding without down"])?;
        }
        "ratcheted-down" => {
            std::fs::write(root.join("alpha/a.rs"), "fn fixed() {}\n")?;
            std::fs::write(root.join("alpha/lint.sarif"), clean)?;
            run_git(root, &["add", "alpha"])?;
            run_git(root, &["commit", "-qm", "fix finding"])?;
            let _report = disk_check(root).check(plain)?;
            disk_down(root)?;
            run_git(root, &["add", ".asymptote/operations"])?;
            run_git(root, &["commit", "-qm", "ratchet down"])?;
        }
        "lock-only-edit" => {
            let lock = crate::outbound::lock::factory::toml(ProductRoot(
                root.display().to_string().into(),
            ));
            let key = Key {
                tool: ToolId("alpha".into()),
                rule: RuleId("r1".into()),
                path: RepoPath("alpha/a.rs".into()),
                level: Level::Error,
                standing: Standing::Reported,
                fingerprint: Fingerprint(42),
            };
            let bogus = Record {
                id: lock.id(&key),
                key,
                count: Count(1),
                message: MessageText("phantom".into()),
                since_rev: Provenance::Unknown,
                since: Day("2026-12-10".into()),
                reasons: vec![Reason("bogus".into())],
            };
            lock.append(&Operation {
                parents: Vec::new(),
                covers: Vec::new(),
                accepted: vec![bogus],
                removed: Vec::new(),
                perf: Vec::new(),
                perf_removed: Vec::new(),
            })?;
            run_git(root, &["add", ".asymptote/operations"])?;
            run_git(root, &["commit", "-qm", "edit lock only"])?;
        }
        other => return Err(format!("unknown diff case: {other}").into()),
    }
    Ok(product)
}
