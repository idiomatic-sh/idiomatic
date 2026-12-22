//! Project inputs and measurement points for the TypeScript language provider.

use crate::domain::language::constants::{
    POINT_WALK_FINISHED, POINT_WALK_RECOGNIZE, POINT_WALK_SYNTAX,
};
use ryo_language::PointName;

/// Measuring points entered by the TypeScript language walk.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TypescriptPoint {
    /// Parsing TypeScript or JavaScript source text and writing the file tree.
    Syntax,
    /// Finalizing the file tree writer at the end of a file walk.
    Finished,
    /// Searching embedded host markup (such as Vue or Svelte) for script blocks.
    Recognize,
}

impl From<TypescriptPoint> for PointName {
    fn from(point: TypescriptPoint) -> Self {
        match point {
            TypescriptPoint::Syntax => Self::from(POINT_WALK_SYNTAX),
            TypescriptPoint::Finished => Self::from(POINT_WALK_FINISHED),
            TypescriptPoint::Recognize => Self::from(POINT_WALK_RECOGNIZE),
        }
    }
}

/// Collaborators injected into the TypeScript project use case.
#[derive(Debug)]
pub(crate) struct ProjectPorts<Npm, Pnpm, Bun, Config, N, M, P, C, L, X, F> {
    /// Select whether project resolution must link source imports.
    pub(crate) manifests: M,
    /// Assembles package facts from all manifest readers.
    pub(crate) packages: P,
    /// Resolves dependencies against workspace catalogs.
    pub(crate) catalogs: C,
    /// Links import notes against the assembled packages.
    pub(crate) links: L,
    /// Project observation receipts.
    pub(crate) context: X,
    /// npm and Yarn package manifests.
    pub(crate) npm: Npm,
    /// pnpm workspaces.
    pub(crate) pnpm: Pnpm,
    /// Bun catalogs.
    pub(crate) bun: Bun,
    /// TypeScript project configuration.
    pub(crate) tsconfig: Config,
    /// Per-file note codec.
    pub(crate) notes: N,
    /// Worker-bound manifest classifier.
    pub(crate) files: F,
}

/// Collaborators lent together when extracting per-file project notes.
#[derive(Debug)]
pub(crate) struct WalkNotes<N, F> {
    /// Extract file facts using the linked provider's instruments.
    pub(crate) facts: F,
    /// Encode the extracted facts.
    pub(crate) codec: N,
}

/// Dispatch manifest readers for the TypeScript project model.
pub(crate) struct TypeScriptManifests;

/// Field classifiers selected once when the parser worker opens.
pub(crate) struct ParserRoles<R, H> {
    /// Role assignment for the numbered walk.
    pub(crate) numbered: R,
    /// Grammar placement shared by the two readers.
    pub(crate) holding: H,
}
