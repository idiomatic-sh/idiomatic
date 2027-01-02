//! Fifty-operation TOML lock fold and reconciliation workload builder.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::Mutex;

use super::{
    AllocationHarness, accepted_record, build_harness, single_tool_manifest, synthetic_source,
};
use asymptote_core::outbound::digest::factory as digest_factory;
use asymptote_core::outbound::digest::interface::DigestPort as _;
use asymptote_core::outbound::lock::factory as lock_factory;
use asymptote_core::outbound::lock::fixtures::fake::LockFake;
use asymptote_core::outbound::lock::interface::LockPort;
use asymptote_core::outbound::sources::fixtures::fake::SourcesFake;
use asymptote_core::outbound::tools::fixtures::fake::ToolsFake;
use asymptote_values::domain::manifest::types::{Output, ProductRoot};
use asymptote_values::domain::operations::types::{
    BenchmarkName, MeasureName, Number, Operation, OperationId, OperationText, PerfKey, PerfRecord,
    Reason, Removal,
};
use asymptote_values::domain::violations::types::{Key, Level, RepoPath, SourceText, ToolId};

/// Pre-rendered content-addressed TOML operations and harness for the lock-fold workload.
pub(crate) struct LockFoldFixture {
    /// Fifty canonical content-addressed `(id, text)` operation files built during setup.
    raw_operations: Vec<(OperationId, OperationText)>,
    /// Harness whose lock is populated by parsing `raw_operations` inside the profiled region.
    harness: AllocationHarness,
}

impl LockFoldFixture {
    /// Returns the pre-rendered `(OperationId, OperationText)` entries.
    pub(crate) fn raw_operations(&self) -> &[(OperationId, OperationText)] {
        &self.raw_operations
    }

    /// Returns the reconciliation harness.
    pub(crate) const fn harness(&self) -> &AllocationHarness {
        &self.harness
    }
}

/// Mutable accumulation state while constructing the 50-operation lock DAG.
struct DagBuilder {
    /// Current DAG head operation identifiers.
    heads: Vec<OperationId>,
    /// All operation ids appended so far, used to detect the newly written file deterministically.
    seen_ids: BTreeSet<OperationId>,
    /// All finding keys appended so far, used to synthesize deterministic removals.
    recorded_keys: Vec<Key>,
    /// Product-relative source paths populated in the fake repository.
    repo_files: Vec<RepoPath>,
    /// Synthetic SARIF results emitted by the tool during reconciliation.
    sarif_results: Vec<serde_json::Value>,
    /// Synthetic source files held by the fake sources port.
    source_entries: BTreeMap<RepoPath, SourceText>,
}

impl DagBuilder {
    /// Appends one synthetic operation (`op_idx`) to `toml_lock` and records its SARIF findings.
    fn append_step(&mut self, op_idx: usize, toml_lock: &dyn LockPort) -> Result<(), String> {
        let digest = digest_factory::blake3();
        let path = format!("src/op_{op_idx:02}.rs");
        let source_text = SourceText(synthetic_source(op_idx, 4_usize)?.into_boxed_str());
        let fingerprints = digest.lines(&source_text);
        let repo_path = RepoPath(path.as_str().into());
        self.repo_files.push(repo_path.clone());
        drop(self.source_entries.insert(repo_path, source_text));

        let mut accepted = Vec::with_capacity(2_usize);
        for line_idx in 0_usize..2_usize {
            let rule = format!("rule-{line_idx:02}");
            let message = format!("op {op_idx:02} finding {line_idx:02}");
            let fingerprint = fingerprints
                .0
                .get(line_idx)
                .copied()
                .ok_or_else(|| "synthetic source missing fingerprinted line".to_owned())?;
            let record = accepted_record(
                toml_lock,
                "lint",
                &rule,
                &path,
                Level::Warning,
                fingerprint,
                &message,
            );
            self.recorded_keys.push(record.key.clone());
            accepted.push(record);
            if op_idx >= 10_usize || line_idx == 1_usize {
                self.sarif_results.push(serde_json::json!({
                    "ruleId": rule,
                    "level": "warning",
                    "message": { "text": message },
                    "locations": [{
                        "physicalLocation": {
                            "artifactLocation": { "uri": path },
                            "region": { "startLine": line_idx + 1_usize }
                        }
                    }]
                }));
            }
        }

        let mut removed = Vec::new();
        if op_idx >= 10_usize && op_idx.is_multiple_of(5_usize) {
            let key = self
                .recorded_keys
                .get((op_idx - 10_usize) * 2_usize)
                .cloned()
                .ok_or_else(|| "earlier recorded key missing for removal".to_owned())?;
            removed.push(Removal {
                id: toml_lock.id(&key),
                key,
            });
        }

        let parents = if op_idx % 6_usize == 2_usize && self.heads.len() >= 2_usize {
            self.heads
                .get(..1_usize)
                .ok_or_else(|| "fork branch missing head".to_owned())?
                .to_vec()
        } else {
            self.heads.clone()
        };
        let idx_u32 = u32::try_from(op_idx)
            .map_err(|error| format!("operation index fits in u32: {error}"))?;
        let perf_record = PerfRecord {
            key: PerfKey {
                tool: ToolId("bench".into()),
                benchmark: BenchmarkName(format!("suite_{:02}", op_idx % 10_usize).into()),
                measure: MeasureName("wall-ms".into()),
            },
            best: Number(200.0_f64 - f64::from(idx_u32)),
            reasons: vec![Reason(format!("op-{op_idx:02}").into())],
        };
        let operation = Operation {
            parents,
            covers: Vec::new(),
            accepted,
            removed,
            perf: vec![perf_record],
            perf_removed: Vec::new(),
        };
        toml_lock
            .append(&operation)
            .map_err(|error| format!("append synthetic lock operation: {error}"))?;
        let listing = toml_lock
            .listing()
            .map_err(|error| format!("list written lock operations: {error}"))?;
        let latest = listing
            .files
            .into_iter()
            .find(|id| !self.seen_ids.contains(id))
            .ok_or_else(|| "appended operation did not produce a distinct id".to_owned())?;
        assert!(self.seen_ids.insert(latest.clone()), "unique operation id");
        self.heads = if op_idx % 6_usize == 2_usize {
            let mut next = self.heads.clone();
            next.push(latest);
            next
        } else {
            vec![latest]
        };
        Ok(())
    }
}

/// Reads back every canonical `.lock` file from `scratch_root` in sorted listing order.
fn read_serialized_operations(
    scratch_root: &Path,
    toml_lock: &dyn LockPort,
) -> Result<Vec<(OperationId, OperationText)>, String> {
    let ops_dir = scratch_root.join(".asymptote/operations");
    let listing = toml_lock
        .listing()
        .map_err(|error| format!("list final lock operations: {error}"))?;
    let mut raw_operations = Vec::with_capacity(listing.files.len());
    for id in listing.files {
        let file_path = ops_dir.join(format!("{}.lock", id.0));
        let text = std::fs::read_to_string(file_path)
            .map_err(|error| format!("read serialized lock operation: {error}"))?;
        raw_operations.push((id, OperationText(text.into_boxed_str())));
    }
    Ok(raw_operations)
}

/// Builds 50 serialized TOML lock operation files and a matching SARIF reconciliation harness.
pub(crate) fn workload() -> Result<LockFoldFixture, String> {
    let scratch = tempfile::tempdir()
        .map_err(|error| format!("create scratch directory for lock-fold setup: {error}"))?;
    let root = ProductRoot(scratch.path().display().to_string().into());
    let toml_lock = lock_factory::toml(root);

    let mut builder = DagBuilder {
        heads: Vec::new(),
        seen_ids: BTreeSet::new(),
        recorded_keys: Vec::new(),
        repo_files: Vec::new(),
        sarif_results: Vec::new(),
        source_entries: BTreeMap::new(),
    };
    for op_idx in 0_usize..50_usize {
        builder.append_step(op_idx, &toml_lock)?;
    }

    let raw_operations = read_serialized_operations(scratch.path(), &toml_lock)?;
    let sarif_doc = serde_json::json!({
        "version": "2.1.0",
        "runs": [{
            "tool": {
                "driver": {
                    "name": "lint",
                    "rules": [{ "id": "rule-00" }, { "id": "rule-01" }]
                }
            },
            "results": builder.sarif_results
        }]
    });
    let sarif_json = serde_json::to_string(&sarif_doc)
        .map_err(|error| format!("serialize lock-fold SARIF JSON: {error}"))?;

    let harness = build_harness(
        single_tool_manifest("lint", Output::Sarif, BTreeMap::new(), BTreeMap::new()),
        ToolsFake::default().answering("lint", 1_i32, &sarif_json),
        SourcesFake {
            files: Mutex::new(builder.source_entries),
            ..SourcesFake::default()
        },
        builder.repo_files,
        LockFake::default(),
    );
    Ok(LockFoldFixture {
        raw_operations,
        harness,
    })
}
