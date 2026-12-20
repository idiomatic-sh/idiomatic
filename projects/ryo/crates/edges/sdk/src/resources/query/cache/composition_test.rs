//! Composition tests for `store_skip` (all 8 baseline cases plus sibling-prefix, trailing-slash,
//! empty-path, and real symlink canonicalization cases) and REQ-SDK-9 unidentified-build semantics.
use super::super::lint::errors::LintError as QueryError;
use super::super::lint::types::{
    ClosedInventory, Corpus, CorpusListing, Linter, NamedQuery, ProjectAuthorityInputs,
    QueryApplicability, QueryRequest, RepositorySource, RuleId, RuleIdSchema, SourceLanguage,
};
use super::super::report::types::{ReportAdapter, SessionReportBytes};
use super::super::run::types::{LanguageRegistrations, WorkerPool};
use super::super::validate::types::QueryTextSchema;
use super::connections;
use super::errors::CacheError;
use super::interface::CacheEntryServicePort as _;
use super::types::{
    BuildIdentity, CacheAdapter, CacheBuild, CacheFailure, CachePersistence, CacheStoreSpec, Kept,
    KeptEntry, KeptKey, KeptScope, PackCachePolicy,
};
use crate::cases::{Case, CaseName, Expect, Word};
use crate::domain::query::types::RyoQlQuery;
use instrumentation::recording::Recorder;
use instrumentation::{
    Instruments, MeasurementCount, Off as InstrumentsOff, OutcomeName, PointName,
};
use ryo_engine::rule_budget::types::BudgetCheck;
use ryo_language::author::types::{FilePath, GivenProjectInventory, ProjectSearchScope, RootPath};
use ryo_query::inbound::use_cases::query::errors::QueryError as CoreQueryError;
use ryo_query::inbound::use_cases::query::interface::QueryUseCase;
use ryo_query::inbound::use_cases::query::types::{
    BatchQueryRequest, QueryBatchReport, QueryBuildIdentity, QueryCacheKeepOutcome,
    QueryCachePersistence, QueryCacheSnapshot, QueryDiagnostic, QueryKeptScope,
    QueryReport as CoreQueryReport, RunReport as CoreRunReport, RunRequest as CoreRunRequest,
    SessionReportOutput,
};
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

/// Input for one composition test row.
#[derive(Clone, Debug)]
enum CompositionInput {
    /// Compare store construction and a subsequent read on one recorder.
    StoreTiming,
    /// Observe repository skips and the pack cache when the path is empty.
    EmptyDirectoryPolicy,
    /// Pair `(store, root)` for `store_skip`.
    StoreSkip {
        /// Store directory path.
        store: PathBuf,
        /// Repository root path.
        root: PathBuf,
    },
    /// Real symlinked root tested against a real store directory (both existing and non-existing).
    SymlinkedRootSkip,
    /// Unidentified build identity passed into `CacheAdapter::at_with_build` and `Linter::new` with a real
    /// rule, verifying REQ-SDK-9 (`QueryError::Execution` on runnable requests, empty on empty).
    UnidentifiedBuild,
    /// Empty path passed into `CacheAdapter::at(PathBuf::new())`, verifying `CacheDirectorySchema` refusal.
    EmptyCacheDirectory,
    /// End-to-end cold run populating `.ryopack` -> delete `findings.bin` -> second `Linter` hits
    /// `.ryopack` and produces identical findings.
    PackCacheColdToWarm,
    /// Caller-supplied instrumentation on the discard store.
    InstrumentedDiscard,
}

/// Output observed by one composition test row.
#[derive(Clone, Debug, PartialEq, Eq)]
enum CompositionOutcome {
    /// Cumulative construction counts and the memory store's initial contents.
    StoreTiming {
        /// After discard, disk, memory, and the first memory read.
        calls: [u64; 4],
        /// Complete snapshot from the first memory read.
        snapshot: Kept,
    },
    /// Policy selected by an empty cache path.
    DirectoryPolicy {
        /// Repository paths excluded from the scan.
        skipped: Vec<FilePath>,
        /// Compiled rule pack retention.
        packs: PackCachePolicy,
    },
    /// Counts of empty reads and ignored writes on the injected observer.
    DiscardOutcomes {
        /// Reads that returned an empty snapshot.
        empty: usize,
        /// Writes that left the store unchanged.
        unchanged: usize,
    },
    /// Computed skip path (or `None` when not beneath root).
    Skip(Option<&'static str>),
    /// Observed symlinked-root skip pairs.
    SymlinkSkip {
        /// Store under real path, root via symlink (store exists on disk).
        existing_store_via_symlink_root: Option<&'static str>,
        /// Store under symlink (does NOT exist on disk yet), root via real path.
        missing_store_via_real_root: Option<&'static str>,
    },
    /// Observed REQ-SDK-9 unidentified-build behavior with a real rule.
    UnidentifiedBehavior {
        /// `CacheOutboundPort::read()` returned `Err(CacheError::Unidentified)` preserving the diagnostic.
        read_unidentified: bool,
        /// `CacheOutboundPort::keep()` returned `Err(CacheError::Unidentified)` preserving the diagnostic.
        keep_unidentified: bool,
        /// Empty batch answer length.
        empty_len: usize,
        /// Count of runnable requests refused with `QueryError::Execution` matching the store text.
        execution_refusals: usize,
    },
    /// Observed end-to-end `.ryopack` cold-miss -> warm-hit parity behavior.
    PackCacheParity {
        /// `load.group` miss count on the first (cold) run.
        first_misses: usize,
        /// `load.group` hit count on the first (cold) run.
        first_hits: usize,
        /// Whether at least one `.ryopack` file existed under `<cache>/packs/` after run 1.
        pack_created: bool,
        /// `load.group` miss count on the second run (after deleting `findings.bin`).
        second_misses: usize,
        /// `load.group` hit count on the second run (after deleting `findings.bin`).
        second_hits: usize,
        /// Whether findings emitted by run 1 and run 2 matched identically.
        findings_identical: bool,
        /// Number of findings emitted by both runs.
        finding_count: usize,
    },
}

/// Input to each storage policy regression.
type PolicyInput = CompositionInput;
/// Expected storage policy.
type PolicyValue = CompositionOutcome;
/// Storage policy error.
type PolicyFailure = &'static str;

/// Store timing, path skips, pack caching and REQ-SDK-9 behavior for unidentified builds.
const POLICY_CASES: &[Case<PolicyInput, PolicyValue, PolicyFailure>] = &[
    Case {
        name: CaseName("only the memory store records memory construction"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreTiming,
        expect: Expect::Value(CompositionOutcome::StoreTiming {
            calls: [0, 0, 1, 1],
            snapshot: Kept { scopes: Vec::new() },
        }),
    },
    Case {
        name: CaseName("an empty directory skips no sources and disables pack caching"),
        word: Word::Succeeds,
        input: || CompositionInput::EmptyDirectoryPolicy,
        expect: Expect::Value(CompositionOutcome::DirectoryPolicy {
            skipped: Vec::new(),
            packs: PackCachePolicy::Disabled,
        }),
    },
    Case {
        name: CaseName("discard store reports empty reads and unchanged writes to the caller"),
        word: Word::Succeeds,
        input: || CompositionInput::InstrumentedDiscard,
        expect: Expect::Value(CompositionOutcome::DiscardOutcomes {
            empty: 1,
            unchanged: 1,
        }),
    },
    Case {
        name: CaseName("a store beneath the current directory root is skipped"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from(".ryo-cache"),
            root: PathBuf::from("."),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("a store and a root spelled differently name the same directory"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("./repo/.ryo-cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("a store with a parent component names the directory it reaches"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo/sub/../.ryo-cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("an absolute store beneath a relative root is skipped"),
        word: Word::Succeeds,
        input: || {
            let cwd = std::env::current_dir().expect("cwd");
            CompositionInput::StoreSkip {
                store: cwd.join("repo").join(".ryo-cache"),
                root: PathBuf::from("repo"),
            }
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("a store deeper beneath the root is skipped by its whole path"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo/target/ryo/cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./target/ryo/cache"))),
    },
    Case {
        name: CaseName("a store outside the root is skipped from nothing"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("other/.ryo-cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("a store above the root is skipped from nothing"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo"),
            root: PathBuf::from("repo/sub"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("a store that is the root is skipped from nothing"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("a sibling directory sharing a name prefix is not skipped"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo-2/.ryo-cache"),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("trailing slashes on root and store normalize identically"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::from("repo/.ryo-cache/"),
            root: PathBuf::from("repo/"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(Some("./.ryo-cache"))),
    },
    Case {
        name: CaseName("empty store path produces no skip"),
        word: Word::Succeeds,
        input: || CompositionInput::StoreSkip {
            store: PathBuf::new(),
            root: PathBuf::from("repo"),
        },
        expect: Expect::Value(CompositionOutcome::Skip(None)),
    },
    Case {
        name: CaseName("symlinked root canonicalizes both existing and not-yet-created stores"),
        word: Word::Succeeds,
        input: || CompositionInput::SymlinkedRootSkip,
        expect: Expect::Value(CompositionOutcome::SymlinkSkip {
            existing_store_via_symlink_root: Some("./.ryo-cache"),
            missing_store_via_real_root: Some("./.ryo-future"),
        }),
    },
    Case {
        name: CaseName(
            "REQ-SDK-9: unidentified build returns Execution for each runnable request with a real rule",
        ),
        word: Word::Succeeds,
        input: || CompositionInput::UnidentifiedBuild,
        expect: Expect::Value(CompositionOutcome::UnidentifiedBehavior {
            read_unidentified: true,
            keep_unidentified: true,
            empty_len: 0_usize,
            execution_refusals: 2_usize,
        }),
    },
    Case {
        name: CaseName(
            "CacheAdapter::at(empty path) is refused by CacheDirectorySchema as CacheError::Unidentified",
        ),
        word: Word::Succeeds,
        input: || CompositionInput::EmptyCacheDirectory,
        expect: Expect::Value(CompositionOutcome::UnidentifiedBehavior {
            read_unidentified: true,
            keep_unidentified: true,
            empty_len: 0_usize,
            execution_refusals: 1_usize,
        }),
    },
    Case {
        name: CaseName(
            "cold Linter populates .ryopack and second Linter hits it with identical findings",
        ),
        word: Word::Succeeds,
        input: || CompositionInput::PackCacheColdToWarm,
        expect: Expect::Value(CompositionOutcome::PackCacheParity {
            first_misses: 1_usize,
            first_hits: 0_usize,
            pack_created: true,
            second_misses: 0_usize,
            second_hits: 1_usize,
            findings_identical: true,
            finding_count: 2_usize,
        }),
    },
];

/// Builds a runnable `QueryRequest` with one real `filesystem.file` rule over `root`.
fn real_rule_request(root: PathBuf) -> QueryRequest {
    let mut rules = BTreeMap::new();
    let id = RuleId::try_from(RuleIdSchema::from(String::from("list-files"))).expect("rule id");
    let query = RyoQlQuery::try_from(QueryTextSchema::from(String::from(
        "let f = select path from \"filesystem.file\";\nemit f subject \"path\" key(\"path\");",
    )))
    .expect("valid query");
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
        root,
        project_search_scope: ProjectSearchScope::default(),
        rules,
        files: Vec::new(),
        hosted: Vec::new(),
        corpus: Corpus::Disk(CorpusListing::Walked),
        beside: Vec::new(),
    }
}

/// Maps a skip path string into the closed static set expected by `POLICY_CASES`.
fn classify_skip(actual: Option<&str>) -> Result<Option<&'static str>, PolicyFailure> {
    match actual {
        None => Ok(None),
        Some("./.ryo-cache") => Ok(Some("./.ryo-cache")),
        Some("./.ryo-future") => Ok(Some("./.ryo-future")),
        Some("./target/ryo/cache") => Ok(Some("./target/ryo/cache")),
        Some(_) => Err("unexpected store_skip output"),
    }
}

/// Evaluates the symlinked-root canonicalization case.
fn eval_symlinked_root_skip() -> Result<PolicyValue, PolicyFailure> {
    let base = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
    let real_root = base.path().join("real-repo");
    let existing_store = real_root.join(".ryo-cache");
    fs::create_dir_all(&existing_store).map_err(|_err| "mkdir failed")?;
    let link_root = base.path().join("link-repo");
    #[cfg(unix)]
    std::os::unix::fs::symlink(&real_root, &link_root).map_err(|_err| "symlink failed")?;
    #[cfg(not(unix))]
    let link_root = real_root.clone();

    let connections = connections::connect();
    let existing_via_link = connections
        .store_skip(&existing_store, &link_root)
        .map(|path| path.as_ref().to_owned());
    let missing_via_real = connections
        .store_skip(&link_root.join(".ryo-future"), &real_root)
        .map(|path| path.as_ref().to_owned());
    Ok(CompositionOutcome::SymlinkSkip {
        existing_store_via_symlink_root: classify_skip(existing_via_link.as_deref())?,
        missing_store_via_real_root: classify_skip(missing_via_real.as_deref())?,
    })
}

/// Evaluates REQ-SDK-9 unidentified-build behavior over a real rule.
fn eval_unidentified_build() -> Result<PolicyValue, PolicyFailure> {
    let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
    fs::write(dir.path().join("hello.txt"), "hello").map_err(|_err| "write failed")?;
    let failure = CacheFailure::from("missing binary build id");
    let expected_msg = CacheError::Unidentified {
        reason: QueryDiagnostic::from(failure.0.clone()),
    }
    .to_string();
    // Verify Given-only on a FRESH Linter backed by a FRESH unavailable store before any
    // `read()`/`keep()` call has touched the store.
    let fresh_store = CacheAdapter::at_with_build(
        dir.path().join(".ryo-cache-fresh"),
        CacheBuild::Unavailable(failure.clone()),
        InstrumentsOff,
    );
    let fresh_linter = Linter::new(
        LanguageRegistrations::instrumented(InstrumentsOff),
        WorkerPool::current_thread(InstrumentsOff),
        fresh_store,
    );
    let mut fresh_given_req = real_rule_request(PathBuf::from("virtual-root"));
    fresh_given_req.corpus = Corpus::Given(Vec::new());
    if !matches!(fresh_linter.lint(vec![fresh_given_req]).as_slice(), [Ok(_)]) {
        return Err("fresh Linter running Corpus::Given must not probe disk cache build identity");
    }

    let store = CacheAdapter::at_with_build(
        dir.path().join(".ryo-cache"),
        CacheBuild::Unavailable(failure),
        InstrumentsOff,
    );
    let read_unidentified = matches!(
        store.read(),
        Err(CacheError::Unidentified { reason }) if reason.as_ref() == "missing binary build id"
    );
    let keep_unidentified = matches!(
        store.keep(&Kept::default()),
        Err(CacheError::Unidentified { reason }) if reason.as_ref() == "missing binary build id"
    );
    let session = ReportAdapter::check_session_line();
    let linter = Linter::instrumented(
        LanguageRegistrations::instrumented(InstrumentsOff),
        WorkerPool::current_thread(InstrumentsOff),
        store,
        session.clone(),
    );
    let empty_len = linter.lint(Vec::new()).len();
    let answers = linter.lint(vec![
        real_rule_request(dir.path().to_path_buf()),
        real_rule_request(dir.path().to_path_buf()),
    ]);
    let mut rendered_bytes = SessionReportBytes::default();
    session
        .write(&mut rendered_bytes)
        .map_err(|_err| "write session report failed")?;
    let rendered = String::from_utf8(rendered_bytes.0).map_err(|_err| "non-utf8 session report")?;
    let has_exact_failed_calls = rendered.lines().any(|line| {
        line.starts_with("CHECK_SESSION live ")
            && line
                .split_whitespace()
                .any(|token| token == "failed_calls=2")
    });
    let unanswered_lines: Vec<&str> = rendered
        .lines()
        .filter(|line| line.starts_with("UNANSWERED\t"))
        .collect();
    let expected_unanswered = format!(
        "UNANSWERED\t2\t{}",
        CoreQueryError::Execution {
            reason: String::from("missing binary build id"),
        }
    );
    if !(has_exact_failed_calls && unanswered_lines == vec![expected_unanswered.as_str()]) {
        return Err(
            "unidentified build-ID refusal did not record exact failed_calls=2 and single reason",
        );
    }
    let execution_refusals = answers
        .iter()
        .filter(|answer| {
            matches!(
                answer,
                Err(QueryError::Execution { reason })
                    if reason.as_ref() == expected_msg || reason.as_ref() == "missing binary build id"
            )
        })
        .count();
    Ok(CompositionOutcome::UnidentifiedBehavior {
        read_unidentified,
        keep_unidentified,
        empty_len,
        execution_refusals,
    })
}

/// Evaluates `CacheAdapter::at(PathBuf::new())` schema refusal behavior.
fn eval_empty_cache_directory() -> Result<PolicyValue, PolicyFailure> {
    let dir = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
    fs::write(dir.path().join("hello.txt"), "hello").map_err(|_err| "write failed")?;
    let store = CacheAdapter::at(PathBuf::new());
    let read_unidentified = matches!(
        store.read(),
        Err(CacheError::Unidentified { reason }) if reason.as_ref().contains("must not be empty")
    );
    let keep_unidentified = matches!(
        store.keep(&Kept::default()),
        Err(CacheError::Unidentified { reason }) if reason.as_ref().contains("must not be empty")
    );
    let linter = Linter::new(
        LanguageRegistrations::instrumented(InstrumentsOff),
        WorkerPool::current_thread(InstrumentsOff),
        store,
    );
    let empty_len = linter.lint(Vec::new()).len();
    let answers = linter.lint(vec![real_rule_request(dir.path().to_path_buf())]);
    let execution_refusals = answers
        .iter()
        .filter(|answer| {
            matches!(
                answer,
                Err(QueryError::Execution { reason }) if reason.as_ref().contains("must not be empty")
            )
        })
        .count();
    Ok(CompositionOutcome::UnidentifiedBehavior {
        read_unidentified,
        keep_unidentified,
        empty_len,
        execution_refusals,
    })
}

/// Minimal [`Instruments`] spy capturing `(point, outcome)` pairs.
#[derive(Clone, Default)]
struct OutcomeSpy {
    /// Recorded `(point_name, outcome_name)` pairs.
    outcomes: Arc<Mutex<Vec<(&'static str, &'static str)>>>,
}

impl OutcomeSpy {
    /// Counts occurrences of `(point, outcome)`.
    fn count(&self, point: &'static str, outcome: &'static str) -> usize {
        self.outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .iter()
            .filter(|(seen_point, seen_outcome)| *seen_point == point && *seen_outcome == outcome)
            .count()
    }
}

impl Instruments for OutcomeSpy {
    type Start = ();

    fn enter(&self, _point: PointName) -> Self::Start {}

    fn leave(&self, _start: Self::Start, _counts: &[MeasurementCount]) {}

    fn outcome(&self, point: PointName, outcome: OutcomeName) {
        self.outcomes
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push((point.into(), outcome.into()));
    }
}

/// Evaluates end-to-end `.ryopack` cold miss -> delete `findings.bin` -> warm hit parity.
fn eval_pack_cache_cold_to_warm() -> Result<PolicyValue, PolicyFailure> {
    let workspace = tempfile::tempdir().map_err(|_err| "tempdir failed")?;
    let repo = workspace.path().join("repo");
    let cache_dir = workspace.path().join("cache");
    fs::create_dir_all(&repo).map_err(|_err| "mkdir repo failed")?;
    fs::write(repo.join("alpha.txt"), "alpha").map_err(|_err| "write alpha failed")?;
    fs::write(repo.join("beta.txt"), "beta").map_err(|_err| "write beta failed")?;

    let build = CacheBuild::Explicit(BuildIdentity::from(String::from("sdk-e2e-build-v1")));

    let spy_one = OutcomeSpy::default();
    let store_one = CacheAdapter::at_with_build(cache_dir.clone(), build.clone(), spy_one.clone());
    let linter_one = Linter::instrumented(
        LanguageRegistrations::instrumented(spy_one.clone()),
        WorkerPool::current_thread(spy_one.clone()),
        store_one,
        ReportAdapter::off(),
    );
    let first_answers = linter_one.lint(vec![real_rule_request(repo.clone())]);
    let first_report = first_answers
        .into_iter()
        .next()
        .ok_or("missing first report")?
        .map_err(|_err| "first lint failed")?;

    let pack_created = fs::read_dir(cache_dir.join("packs"))
        .map_err(|_err| "missing packs dir")?
        .flatten()
        .any(|entry| {
            entry
                .file_name()
                .to_str()
                .is_some_and(|name| name.ends_with(".ryopack"))
        });

    // Clear the findings cache so the second Linter must execute rules from scratch,
    // while keeping `<cache>/packs/*.ryopack` warm.
    let findings_bin = cache_dir.join("findings.bin");
    if findings_bin.exists() {
        fs::remove_file(&findings_bin).map_err(|_err| "remove findings.bin failed")?;
    }

    let spy_two = OutcomeSpy::default();
    let store_two = CacheAdapter::at_with_build(cache_dir, build, spy_two.clone());
    let linter_two = Linter::instrumented(
        LanguageRegistrations::instrumented(spy_two.clone()),
        WorkerPool::current_thread(spy_two.clone()),
        store_two,
        ReportAdapter::off(),
    );
    let second_answers = linter_two.lint(vec![real_rule_request(repo)]);
    let second_report = second_answers
        .into_iter()
        .next()
        .ok_or("missing second report")?
        .map_err(|_err| "second lint failed")?;

    let first_findings = first_report
        .rows
        .iter()
        .map(|row| format!("{row:?}"))
        .collect::<Vec<_>>();
    let second_findings = second_report
        .rows
        .iter()
        .map(|row| format!("{row:?}"))
        .collect::<Vec<_>>();

    Ok(CompositionOutcome::PackCacheParity {
        first_misses: spy_one.count("load.group", "miss"),
        first_hits: spy_one.count("load.group", "hit"),
        pack_created,
        second_misses: spy_two.count("load.group", "miss"),
        second_hits: spy_two.count("load.group", "hit"),
        findings_identical: first_findings == second_findings,
        finding_count: first_findings.len(),
    })
}

/// Keep all four observations on the recorder supplied to every store.
fn store_timing() -> Result<PolicyValue, PolicyFailure> {
    let recorder = Recorder::default();
    let calls = || {
        recorder
            .snapshot()
            .expect("recorded construction")
            .threads
            .values()
            .filter_map(|thread| thread.points.get("sdk.cache.memory"))
            .map(|point| point.calls)
            .sum::<u64>()
    };
    let _discard = CacheAdapter::off_with(recorder.clone());
    let after_discard = calls();
    let dir = tempfile::tempdir().expect("cache directory");
    let _disk = CacheAdapter::at_with(dir.path().to_owned(), recorder.clone());
    let after_disk = calls();
    let memory = CacheAdapter::memory_with(recorder.clone());
    let after_memory = calls();
    let snapshot = memory.read().map_err(|_err| "memory read failed")?;
    Ok(CompositionOutcome::StoreTiming {
        calls: [after_discard, after_disk, after_memory, calls()],
        snapshot,
    })
}

/// Evaluates one composition test input.
fn policy(input: PolicyInput) -> Result<PolicyValue, PolicyFailure> {
    match input {
        CompositionInput::StoreTiming => store_timing(),
        CompositionInput::EmptyDirectoryPolicy => {
            let store = CacheAdapter::at(PathBuf::new());
            let root = RootPath::from("..".to_owned());
            Ok(CompositionOutcome::DirectoryPolicy {
                skipped: store.skipped(&root).0,
                packs: store.pack_cache(),
            })
        }
        CompositionInput::StoreSkip { store, root } => {
            let actual = connections::connect()
                .store_skip(&store, &root)
                .map(|path| path.as_ref().to_owned());
            Ok(CompositionOutcome::Skip(classify_skip(actual.as_deref())?))
        }
        CompositionInput::InstrumentedDiscard => {
            let spy = OutcomeSpy::default();
            let store = CacheAdapter::off_with(spy.clone());
            let _empty = store.read().map_err(|_err| "discard read failed")?;
            store
                .keep(&Kept::default())
                .map_err(|_err| "discard write failed")?;
            Ok(CompositionOutcome::DiscardOutcomes {
                empty: spy.count("cache.read", "empty"),
                unchanged: spy.count("cache.keep", "unchanged"),
            })
        }
        CompositionInput::SymlinkedRootSkip => eval_symlinked_root_skip(),
        CompositionInput::UnidentifiedBuild => eval_unidentified_build(),
        CompositionInput::EmptyCacheDirectory => eval_empty_cache_directory(),
        CompositionInput::PackCacheColdToWarm => eval_pack_cache_cold_to_warm(),
    }
}

/// Minimal `QueryUseCase` fake implementing `cache_read` / `cache_keep` for composition substitution.
struct FakeCacheWorkflow {
    /// Whether writes are retained or discarded.
    persistence: QueryCachePersistence,
    /// Retained scopes when active.
    scopes: Mutex<Vec<QueryKeptScope>>,
}

impl FakeCacheWorkflow {
    /// Builds a fake workflow cache matching `persistence`.
    const fn new(persistence: QueryCachePersistence) -> Self {
        Self {
            persistence,
            scopes: Mutex::new(Vec::new()),
        }
    }
}

impl QueryUseCase for FakeCacheWorkflow {
    fn query(&self, _: BatchQueryRequest) -> Result<CoreQueryReport, CoreQueryError> {
        panic!("query unused by cache composition test")
    }

    fn query_batch(
        &self,
        _: ryo_query::inbound::use_cases::query::types::BatchQueryRequests,
    ) -> ryo_query::inbound::use_cases::query::types::BatchQueryOutcomes {
        panic!("query_batch unused by cache composition test")
    }

    fn query_batch_with_tally(
        &self,
        _: ryo_query::inbound::use_cases::query::types::BatchQueryRequests,
    ) -> QueryBatchReport<CoreQueryError> {
        panic!("query_batch_with_tally unused by cache composition test")
    }

    fn rows(&self, _: CoreRunRequest) -> Result<CoreRunReport, CoreQueryError> {
        panic!("rows unused by cache composition test")
    }

    fn check_budget(&self) -> Result<BudgetCheck, CoreQueryError> {
        panic!("check_budget unused by cache composition test")
    }

    fn session_report(&self) -> SessionReportOutput {
        SessionReportOutput::Absent
    }

    fn cache_read(&self) -> Result<QueryCacheSnapshot, CoreQueryError> {
        let scopes = match self.persistence {
            QueryCachePersistence::Discard => Vec::new(),
            QueryCachePersistence::Active => self
                .scopes
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .clone(),
        };
        Ok(QueryCacheSnapshot {
            scopes,
            persistence: self.persistence,
        })
    }

    fn cache_keep(
        &self,
        scopes: ryo_query::inbound::use_cases::query::types::QueryKeptScopes,
    ) -> Result<QueryCacheKeepOutcome, CoreQueryError> {
        match self.persistence {
            QueryCachePersistence::Discard => Ok(QueryCacheKeepOutcome::Discarded),
            QueryCachePersistence::Active => {
                *self.scopes.lock().unwrap_or_else(PoisonError::into_inner) = scopes.0;
                Ok(QueryCacheKeepOutcome::Kept)
            }
        }
    }

    fn cache_build_identity(&self) -> Result<QueryBuildIdentity, CoreQueryError> {
        Ok(QueryBuildIdentity::Unscoped)
    }

    fn verify_scheduler(&self) -> Result<(), CoreQueryError> {
        Ok(())
    }
}

struct Fixture {
    spec: CacheStoreSpec,
    workflow: FakeCacheWorkflow,
    meter: Recorder,
}

type Input = Fixture;
type Value = CachePersistence;
type Failure = CacheError;

const CASES: &[Case<Input, Value, Failure>] = &[
    Case {
        name: CaseName("the supplied discard spec exposes no retained scopes"),
        word: Word::Succeeds,
        input: || Fixture {
            spec: CacheStoreSpec::Discard,
            workflow: FakeCacheWorkflow::new(QueryCachePersistence::Discard),
            meter: Recorder::default(),
        },
        expect: Expect::Value(CachePersistence::Discard),
    },
    Case {
        name: CaseName("a memory replacement retains findings under the same policy"),
        word: Word::Succeeds,
        input: || Fixture {
            spec: CacheStoreSpec::Memory,
            workflow: FakeCacheWorkflow::new(QueryCachePersistence::Active),
            meter: Recorder::default(),
        },
        expect: Expect::Value(CachePersistence::Active),
    },
];

fn subject(input: Input) -> Result<Value, Failure> {
    let entry = super::composition::build(input.spec, input.workflow, input.meter);
    let sample = Kept {
        scopes: vec![KeptEntry {
            key: KeptKey::default(),
            scope: KeptScope::default(),
        }],
    };
    entry.keep(&sample)?;
    let snapshot = entry.cache()?;
    match entry.persistence() {
        CachePersistence::Discard => assert_eq!(snapshot, Kept::default()),
        CachePersistence::Active => assert_eq!(snapshot, sample),
    }
    Ok(entry.persistence())
}

#[test]
fn succeeds() {
    crate::cases::run(CASES, Word::Succeeds, subject);
    crate::cases::run(POLICY_CASES, Word::Succeeds, policy);
}
