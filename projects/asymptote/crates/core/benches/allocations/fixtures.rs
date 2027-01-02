//! Shared harness and workload builders for the `asymptote_core` DHAT allocation suite.

/// BMF parsing and perf judgement workload builder.
pub(crate) mod bmf;
/// `JUnit` XML parsing workload builder.
pub(crate) mod junit;
/// Fifty-operation TOML lock fold and reconciliation workload builder.
pub(crate) mod lock_fold;
/// SARIF 2.1.0 parsing and ratchet judgement workload builder.
pub(crate) mod sarif;

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::sync::{Arc, Mutex};

use asymptote_core::application::accepted_state::service::AcceptedState;
use asymptote_core::domain::ratchet::types::Writing;
use asymptote_core::inbound::use_cases::check::types::{
    Against, CheckMode, CheckPorts, CheckRequest, Fixing,
};
use asymptote_core::inbound::use_cases::check::use_case::CheckUseCaseImpl;
use asymptote_core::outbound::bmf::factory as bmf_factory;
use asymptote_core::outbound::check_store::fixtures::fake::CheckStoreFake;
use asymptote_core::outbound::check_store::types::Stored;
use asymptote_core::outbound::digest::factory as digest_factory;
use asymptote_core::outbound::junit::factory as junit_factory;
use asymptote_core::outbound::lock::fixtures::fake::LockFake;
use asymptote_core::outbound::lock::interface::LockPort;
use asymptote_core::outbound::manifest::fixtures::fake::ManifestFake;
use asymptote_core::outbound::repository::fixtures::fake::RepositoryFake;
use asymptote_core::outbound::sarif::factory as sarif_factory;
use asymptote_core::outbound::sources::fixtures::fake::SourcesFake;
use asymptote_core::outbound::tools::fixtures::fake::ToolsFake;
use asymptote_values::domain::manifest::types::{
    Argument, Argv, Direction, Fix, Group, Groups, Manifest, Output, Percent, Pin, ProductRoot,
    Seconds, Target, Tool,
};
use asymptote_values::domain::operations::types::{
    Count, Day, MeasureName, Provenance, Reason, Record, Revision,
};
use asymptote_values::domain::renames::types::Head;
use asymptote_values::domain::violations::types::{
    Fingerprint, Key, Level, MessageText, RepoPath, RuleId, Standing, ToolId,
};

/// Synthetic product root shared across all in-memory allocation workloads.
pub(crate) const PRODUCT_ROOT: &str = "/repo/asymptote-alloc";

/// Revision identifier stamped on synthetic accepted records.
const SAMPLE_REVISION: &str = "0123456789abcdef0123456789abcdef01234567";

/// Calendar day stamped on synthetic accepted records.
const SAMPLE_DAY: &str = "2026-06-01";

/// Mutable test-double handles cleared after a profiled check so retained heap returns to zero.
pub(crate) struct AllocationHarness {
    /// Use case wired to real parsers and in-memory fakes.
    check: CheckUseCaseImpl,
    /// Shared tool fake whose run log is cleared before retained-byte inspection.
    tools: Arc<ToolsFake>,
    /// Shared check store fake whose kept report is cleared before retained-byte inspection.
    store: Arc<CheckStoreFake>,
    /// Shared lock fake whose operations are inspected or populated by the workload.
    lock: Arc<LockFake>,
}

impl AllocationHarness {
    /// Returns the composed `check` use case.
    pub(crate) const fn check(&self) -> &CheckUseCaseImpl {
        &self.check
    }

    /// Returns the shared lock fake.
    pub(crate) const fn lock(&self) -> &Arc<LockFake> {
        &self.lock
    }

    /// Releases allocations pushed into test-double sinks during a profiled run.
    pub(crate) fn reset_sinks(&self) {
        let mut ran = self
            .tools
            .runs
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        ran.clear();
        ran.shrink_to_fit();
        *self
            .store
            .stored
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = Stored::default();
    }
}

/// Plain full-lock check request against [`PRODUCT_ROOT`].
pub(crate) fn check_request(writing: Writing) -> CheckRequest {
    CheckRequest {
        start: ProductRoot(PRODUCT_ROOT.into()),
        against: Against::Lock,
        fixing: Fixing::Report,
        groups: Groups::All,
        tools: Vec::new(),
        writing,
        mode: CheckMode::Run,
        jobs: asymptote_core::inbound::use_cases::check::types::Concurrency::Manifest,
    }
}

/// Builds a [`CheckUseCaseImpl`] using real SARIF, `JUnit`, BMF, and BLAKE3 adapters over in-memory fakes.
pub(crate) fn build_harness(
    manifest: Manifest,
    tools: ToolsFake,
    sources: SourcesFake,
    files: Vec<RepoPath>,
    lock: LockFake,
) -> AllocationHarness {
    let manifest = Arc::new(ManifestFake {
        root: ProductRoot(PRODUCT_ROOT.into()),
        manifest,
        written: Mutex::default(),
    });
    let tools = Arc::new(tools);
    let sources = Arc::new(sources);
    let store = Arc::new(CheckStoreFake::default());
    let lock = Arc::new(lock);
    let repository = Arc::new(RepositoryFake {
        head: Head::Commit(Revision(SAMPLE_REVISION.into())),
        files,
        ..RepositoryFake::default()
    });
    let check = CheckUseCaseImpl::new(CheckPorts {
        manifest,
        accepted: AcceptedState::new(
            Arc::<LockFake>::clone(&lock),
            Arc::<RepositoryFake>::clone(&repository),
        ),
        tools: Arc::<ToolsFake>::clone(&tools),
        sarif: Arc::new(sarif_factory::serde_sarif()),
        bmf: Arc::new(bmf_factory::json()),
        junit: Arc::new(junit_factory::xml()),
        lock: Arc::<LockFake>::clone(&lock),
        sources,
        digest: Arc::new(digest_factory::blake3()),
        store: Arc::<CheckStoreFake>::clone(&store),
        repository,
    });
    AllocationHarness {
        check,
        tools,
        store,
        lock,
    }
}

/// Builds a single-tool manifest with explicit output kind and optional perf maps.
pub(crate) fn single_tool_manifest(
    id: &str,
    output: Output,
    tolerance: BTreeMap<MeasureName, Percent>,
    direction: BTreeMap<MeasureName, Direction>,
) -> Manifest {
    Manifest {
        asymptote: Pin::Unpinned,
        jobs: asymptote_values::domain::manifest::types::JobLimit::Serial,
        tools: vec![Tool {
            target: Target::Always,
            id: ToolId(id.into()),
            run: Argv(vec![Argument(id.into())]),
            fix: Fix::Absent,
            output,
            groups: vec![Group("pr".into())],
            timeout: Seconds(60_u64),
            tolerance,
            direction,
            isolation: asymptote_values::domain::manifest::types::Isolation::Shared,
        }],
        members: Vec::new(),
        hooks: Vec::new(),
    }
}

/// Builds a synthetic source text with `line_count` distinct lines for `file_idx`.
pub(crate) fn synthetic_source(file_idx: usize, line_count: usize) -> Result<String, String> {
    let mut text = String::with_capacity(line_count * 36_usize);
    for line_idx in 0_usize..line_count {
        writeln!(
            text,
            "let value_{file_idx:02}_{line_idx:02} = {};",
            file_idx * 100_usize + line_idx
        )
        .map_err(|error| format!("format synthetic source line: {error}"))?;
    }
    Ok(text)
}

/// Builds an accepted [`Record`] for the synthetic SARIF and lock-fold workloads.
pub(crate) fn accepted_record(
    lock: &dyn LockPort,
    tool: &str,
    rule: &str,
    path: &str,
    level: Level,
    fingerprint: Fingerprint,
    message: &str,
) -> Record {
    let key = Key {
        tool: ToolId(tool.into()),
        rule: RuleId(rule.into()),
        path: RepoPath(path.into()),
        level,
        standing: Standing::Reported,
        fingerprint,
    };
    Record {
        id: lock.id(&key),
        key,
        count: Count(1_u32),
        message: MessageText(message.into()),
        since_rev: Provenance::At(Revision(SAMPLE_REVISION.into())),
        since: Day(SAMPLE_DAY.into()),
        reasons: vec![Reason("baseline fixture".into())],
    }
}
