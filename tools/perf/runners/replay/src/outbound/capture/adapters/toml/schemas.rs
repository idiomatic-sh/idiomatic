//! Records written in the capture manifest.
use crate::{artifacts::RecordedName, error::ReplayProblem};
use serde::Deserialize;
use std::{
    collections::{BTreeMap, BTreeSet},
    path::PathBuf,
};

#[derive(Deserialize)]
/// Serialized capture identity, file inventory and reference observations.
pub(super) struct Manifest {
    /// Omitted in the earliest captures. Explicit formats must be supported.
    #[serde(default)]
    pub format: CaptureFormat,
    /// Source revision of the real project.
    pub corpus_revision: String,
    /// Engine revision that recorded the observations.
    pub engine_revision: String,
    /// Files included in this capture.
    pub files: Vec<Artifact>,
    #[serde(default)]
    /// Reference measurements keyed by case and point.
    pub points: Vec<Expectation>,
    #[serde(default)]
    /// Number of logical operations per case.
    pub operations: BTreeMap<String, u64>,
    /// Every declared operation must name its required output comparisons.
    #[serde(default)]
    pub expected_outputs: BTreeMap<String, Vec<String>>,
    /// Crate-relative production source whose first measured entry identifies this component.
    #[serde(default)]
    pub components: BTreeMap<String, PathBuf>,
    /// A single production span enclosing the other points of this component call.
    #[serde(default)]
    pub entry_clocks: BTreeMap<String, String>,
    /// One sequential production call per logical operation.
    #[serde(default)]
    pub batch_clocks: BTreeMap<String, String>,
}

/// Wire format declared by the capture producer.
#[derive(Default, Deserialize)]
#[serde(from = "u32")]
pub(super) enum CaptureFormat {
    /// The original encoding, also used by early captures with no explicit format.
    #[default]
    Original,
    /// The current decoder cannot verify this capture.
    Unsupported,
}

impl From<u32> for CaptureFormat {
    fn from(version: u32) -> Self {
        match version {
            1 => Self::Original,
            _ => Self::Unsupported,
        }
    }
}

#[derive(Deserialize)]
/// One manifest entry for a captured file.
pub(super) struct Artifact {
    /// Path relative to the manifest directory.
    pub path: PathBuf,
    /// Uses assigned to these bytes.
    pub roles: Vec<Role>,
    /// Hexadecimal SHA-256 of the file bytes.
    pub sha256: String,
}

#[derive(Debug, Deserialize)]
/// Point totals recorded before running the candidate.
pub(super) struct Expectation {
    /// Replay case that should emit this point.
    pub operation: String,
    /// Stable production point name.
    pub point: String,
    /// Number of completed calls.
    pub calls: u64,
    /// Exactly one wire representation for point counters.
    #[serde(flatten)]
    pub totals: ReferenceCounts,
    /// Independent outcome totals. The empty default means the case produced none.
    #[serde(default)]
    pub outcomes: BTreeMap<String, u64>,
}

/// Named counters and historic row pairs are mutually exclusive on the wire.
#[derive(Debug, Deserialize)]
#[serde(
    untagged,
    deny_unknown_fields,
    expecting = "named counts or a complete legacy Ryo count pair"
)]
pub(super) enum ReferenceCounts {
    /// Caller-defined count names and their reference totals.
    Named {
        /// Totals keyed by the producer’s counter names.
        counts: BTreeMap<String, u64>,
    },
    /// Counts in the original Ryo capture format.
    Legacy {
        /// Rows consumed by the historical call.
        rows_in: u64,
        /// Rows produced by the historical call.
        rows_out: u64,
    },
}

#[derive(Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "lowercase")]
/// Declared purpose of an artifact.
pub(super) enum Role {
    /// Input supplied during preparation.
    Input,
    /// Oracle produced by the reference.
    Expected,
    #[serde(other)]
    /// Additional metadata that satisfies neither required role.
    Other,
}

/// Historic Ryo manifest field for a point's input quantity.
pub(super) const LEGACY_INPUT: &str = "rows_in";
/// Historic Ryo manifest field for a point's output quantity.
pub(super) const LEGACY_OUTPUT: &str = "rows_out";

/// Frozen wire format produced before counts became caller-named.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct SpanRecord<'a> {
    /// Source instrumentation point.
    pub point: &'a str,
    /// Number of completions represented by this input.
    pub calls: u64,
    /// Number of rows consumed.
    pub rows_in: u64,
    /// Number of rows produced.
    pub rows_out: u64,
}

#[derive(Deserialize)]
/// Canonical list of standard real-project replay corpora loaded from `corpora.toml`.
pub(super) struct CorpusCatalog {
    /// Ordered entries required across every multi-corpus replay subject.
    pub corpora: Vec<CorpusEntry>,
}

#[derive(Deserialize)]
/// One entry in `corpora.toml`.
pub(super) struct CorpusEntry {
    /// Stable directory name and label for this corpus.
    pub name: String,
}

/// Canonical multi-corpus catalog embedded at compile time from `tools/benchmark/corpora.toml`.
const CORPORA_TOML: &str = include_str!("../../../../../corpora.toml");

/// Parse and validate the embedded `corpora.toml` corpus names.
pub(super) fn parse_embedded_corpora() -> Result<Box<[RecordedName]>, ReplayProblem> {
    let Ok(catalog) = toml::from_str::<CorpusCatalog>(CORPORA_TOML) else {
        return Err(ReplayProblem::InvalidCorpusCatalog);
    };
    if catalog.corpora.is_empty() {
        return Err(ReplayProblem::InvalidCorpusCatalog);
    }
    let mut seen = BTreeSet::new();
    let mut names = Vec::with_capacity(catalog.corpora.len());
    for entry in catalog.corpora {
        let trimmed = entry.name.trim();
        if trimmed.is_empty() || trimmed != entry.name || trimmed.contains('/') {
            return Err(ReplayProblem::InvalidCorpusCatalog);
        }
        if !seen.insert(entry.name.clone()) {
            return Err(ReplayProblem::InvalidCorpusCatalog);
        }
        names.push(RecordedName(entry.name.into()));
    }
    Ok(names.into_boxed_slice())
}
