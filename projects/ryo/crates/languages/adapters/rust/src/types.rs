//! Project inputs and measurement points for the Rust language provider.

use crate::domain::language::constants::{
    POINT_PROJECT_SPREAD, POINT_WALK_FINISHED, POINT_WALK_SYNTAX, POINT_WALK_TREE,
};
use ryo_language::PointName;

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

/// The syntax adapter, its screening declarations and the decoder shared with numeric readers.
pub(crate) struct RustSyntaxInputs<S, D> {
    /// Parser bound to the worker.
    pub(crate) syntax: S,
    /// Source word coverage declared by the parser.
    pub(crate) source_words: ryo_language::SourceWords,
    /// Decode the properties written by this parser.
    pub(crate) decoded: D,
}

/// Syntax lookup and language vocabulary selected for one Rust worker.
pub(crate) struct RustLanguageInputs<Q, L> {
    /// Interpret the columns yielded by the registered tree worker.
    pub(crate) lookup: Q,
    /// Resolve the vocabulary supplied by the language registration.
    pub(crate) language: L,
}
