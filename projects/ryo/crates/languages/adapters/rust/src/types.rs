//! Project inputs and measurement points for the Rust language provider.
use crate::domain::language::constants::{
    POINT_PROJECT_SPREAD, POINT_WALK_FINISHED, POINT_WALK_SYNTAX, POINT_WALK_TREE,
};
use ryo_language::{PointName, SourceWords};

/// Measuring points entered by the Rust language walk and project reader.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RustPoint {
    /// Parsing Rust source text into the syntax tape and element table.
    WalkSyntax,
    /// Finalizing the file tree writer at the end of a file walk.
    WalkFinished,
    /// Replaying the syntax tape into the numbered file tree with classified fields.
    WalkTree,
    /// Spreading parallel project analysis jobs across the caller's worker pool.
    ProjectSpread,
}

impl From<RustPoint> for PointName {
    fn from(point: RustPoint) -> Self {
        match point {
            RustPoint::WalkSyntax => Self::from(POINT_WALK_SYNTAX),
            RustPoint::WalkFinished => Self::from(POINT_WALK_FINISHED),
            RustPoint::WalkTree => Self::from(POINT_WALK_TREE),
            RustPoint::ProjectSpread => Self::from(POINT_PROJECT_SPREAD),
        }
    }
}

/// Domain services and outbound adapters supplied to project resolution.
#[derive(Debug)]
pub(crate) struct RustProjectInputs<
    Indexer,
    Selector,
    Reader,
    Paths,
    Links,
    Platforms,
    Context,
    Merger,
    Roles,
    Manifest,
    Matching,
    Scheduler,
    Conditions,
    Notes,
    Kit,
    Open,
> {
    /// Indexes retained repository files before linking.
    pub(crate) indexer: Indexer,
    /// Decides which project phases the request requires.
    pub(crate) selector: Selector,
    /// Reads packages once per workspace discovery round.
    pub(crate) package_reader: Reader,
    /// Repository path semantics.
    pub(crate) paths: Paths,
    /// Project link analysis.
    pub(crate) links: Links,
    /// Cargo platform batches.
    pub(crate) platforms: Platforms,
    /// Project receipt construction.
    pub(crate) context: Context,
    /// Serial project link merger.
    pub(crate) merger: Merger,
    /// Classifier for Cargo manifest paths.
    pub(crate) manifest_roles: Roles,
    /// Cargo manifest parser.
    pub(crate) manifest: Manifest,
    /// Workspace glob matcher.
    pub(crate) matching: Matching,
    /// Parallel job scheduler running on the caller's worker pool.
    pub(crate) scheduler: Scheduler,
    /// Cargo platform `cfg(...)` evaluator.
    pub(crate) conditions: Conditions,
    /// Per-file note codec.
    pub(crate) notes: Notes,
    /// Measuring kit handed in at link time.
    pub(crate) instruments: Kit,
    /// Open a repository for the requested root.
    pub(crate) open_repository: Open,
}

/// Dispatch manifest readers for the Rust project model.
pub(crate) struct RustManifests;

/// Reader dependencies selected once for each Rust walk.
pub(crate) struct RustReaderInputs<E, C, S, D, R, N, H, M> {
    /// Read file elements.
    pub(crate) elements: E,
    /// Encode node ids.
    pub(crate) cells: C,
    /// Resolve lexical owners.
    pub(crate) scopes: S,
    /// Decode numeric tokens.
    pub(crate) decoded: D,
    /// Read refined declaration spellings.
    pub(crate) refinements: R,
    /// Recover symbol names.
    pub(crate) names: N,
    /// Prepare expression classes.
    pub(crate) index: H,
    /// Read line offsets.
    pub(crate) model: M,
}

/// The selected Rust parser and the classifier for the same grammar.
pub(crate) struct RustParser<S> {
    /// Selected parser for this worker.
    pub(crate) syntax: S,
    /// Classify identifiers according to the selected parser.
    pub(crate) source_words: SourceWords,
}
