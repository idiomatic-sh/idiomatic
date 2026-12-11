//! Readiness verdict, readiness request descriptor, cut presence, and per-file `Locate` cache
//! types.

use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::types::{CrossFilePartial, RequestFile};
use crate::scan::concepts::completeness::types::IncompleteRead;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::types::RequestPlace;
use rustc_hash::FxHashMap;
use ryo_language::{Bytes, FilePath};
use ryo_operators::RuleOrdinal;
use ryo_programs::{Programs, RuleCoverage};
use ryo_relations::FileId;
use ryo_table::Tables;

/// Whether a rule's plan is cut across per-file and cross-file phases.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CutPresence {
    /// Whole rule executes in the cross-file phase without per-file frontiers.
    Uncut,
    /// Rule has a split cut consuming per-file frontiers.
    Split,
}

/// Readiness outcome of inspecting a request's frontiers, project partials, and skipped files.
#[derive(Debug)]
pub(crate) enum ReadinessVerdict {
    /// Rule is withheld (empty listed request with frontier, or every listed file syntax-rejected).
    Withheld {
        /// Ordered partials including withheld-skip diagnostics.
        partial: Vec<CrossFilePartial>,
        /// Sorted syntax-rejected files (empty for empty-listed withheld case).
        skipped: Vec<FilePath>,
    },
    /// Rule is ready to evaluate over its joined inputs.
    Ready {
        /// Ordered partial reads carried onto the rule answer.
        partial: Vec<CrossFilePartial>,
        /// Sorted syntax-rejected files.
        skipped: Vec<FilePath>,
        /// Plan-node incomplete reads fed to `restrict_uncertain`.
        incomplete: Vec<IncompleteRead>,
    },
}

/// Inputs describing one rule's readiness check in a cross-file request.
pub(crate) struct ReadinessRequest<'a, S>
where
    S: Tables,
{
    /// Loaded programs resolving base inputs for `rule`.
    pub programs: &'a Programs,
    /// Rule ordinal within `programs`.
    pub rule: RuleOrdinal,
    /// Coverage descriptor naming read relations.
    pub coverage: &'a RuleCoverage,
    /// Canonical binding place.
    pub binding: BindingPlace,
    /// Request ordinal.
    pub request: RequestPlace,
    /// Listed subject files for this request.
    pub files: &'a [RequestFile<'a>],
    /// Repository inventory paths.
    pub inventory: &'a [FilePath],
    /// Whether this rule is split or uncut.
    pub cut_presence: CutPresence,
    /// Optional closed project population collected for this request.
    pub population: Option<&'a CollectedPopulation<S::Packed>>,
    /// Coordinator-joined handovers holding per-file frontiers.
    pub joined: &'a JoinedHandovers<S>,
}

/// Per-file `Locate` table owning the template locator and measuring adapter.
pub(crate) struct PerFileLocators<L, I> {
    /// Template locator cloned once per newly seen file.
    pub template: L,
    /// Active per-file locators keyed by joined file ordinal.
    pub per_file: FxHashMap<FileId, L>,
    /// Measuring adapter recording `cross_file.locate.next_file`.
    pub instruments: I,
}

/// Per-shard locator cache keeping one `Locate` clone per file ID and lazily cached disk bytes.
pub(crate) struct LocateCache<L, I> {
    /// Per-file locator table.
    pub locators: PerFileLocators<L, I>,
    /// Lazily loaded disk bytes retained only for files that actually emitted cross-file findings.
    pub on_disk_bytes: FxHashMap<FileId, Bytes>,
}
