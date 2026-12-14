//! Per-file `WalkUseCase` contract implemented by every language crate.

use crate::author::types::SourcePath;
use crate::connection::concepts::file_visit::interface::FileVisit;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory,
};
use crate::connection::errors::WalkError;
use crate::connection::interface::Fillers;
use crate::connection::types::{FileRelation, ProjectUse, Recognition, WalkRequest};
use ryo_relations::{Expansions, OptionalCapability, Relation, UnknownName};
use ryo_table::Count;
use ryo_tree::FileTreeWriter;

/// Lifecycle contract for per-worker scratch buffers reused across file walks.
///
/// The owning wrapper (`TypedWalkReader`) calls [`reset_after_file`](Self::reset_after_file)
/// once at the end of every file visit that reaches `walk` on both success and error paths. Implementations must
/// clear transient per-file state and shrink oversized buffers back to bounded soft caps while
/// preserving normal small-file capacities for warm zero-allocation reuse.
pub trait WalkScratch: Default + Send + 'static {
    /// Clears per-file transient state and shrinks buffers that grew past their soft caps.
    fn reset_after_file(&mut self);
}

/// Classifies native source paths before the walk opens a file.
pub trait LanguageServicePort {
    /// Reports whether the provider reads this path directly.
    #[must_use = "returns whether the language recognizes this path"]
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;
}

/// Constructs independently owned file walkers with a stable grammar and configuration.
///
/// The first instance describes the language at registration. Each opened reader
/// gets a fresh instance. Every instance must describe the same language.
pub trait WalkFactoryServicePort: Send + Sync + 'static {
    /// Concrete per-reader language implementation.
    type Worker: WalkUseCase;

    /// Create a worker using the dependencies selected at the edge.
    fn worker(&self) -> Self::Worker;
}

/// Per-file walk contract implemented by a language and linked through `link!`.
pub trait WalkUseCase: Fillers {
    /// Per-worker scratch buffers created once per worker and reused across files.
    type Scratch: WalkScratch;

    /// Number of grammar kinds in this language's trees, sizing `FileTreeWriter` once per file.
    const KIND_COUNT: Count;

    /// Optional catalog capabilities promised by this language.
    fn capabilities(&self) -> &'static [OptionalCapability];

    /// Parser configuration identity used for cached-walk reuse.
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_>;

    /// Reports whether `relation` includes embedded or macro expansions.
    fn includes_expansions(&self, relation: Relation) -> Expansions;

    /// Language-declared file-scope named relations.
    fn named_declarations(&self) -> &'static [FileRelation];

    /// Reports whether this language recognizes `path` by its path, filename, or extension.
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;

    /// Directories never entered when scanning a repository for this language.
    fn skips(&self) -> &'static [SkippedDirectory];

    /// Source-word screening metadata declared by this language.
    fn source_words(&self) -> SourceWords;

    /// Reasons this language may emit for unresolved names.
    fn unknown_reasons(&self) -> &'static [UnknownName];

    /// Reports whether this language consults project observations during file walks.
    fn uses_project(&self) -> ProjectUse;

    /// Parses one file, writes its tree into `tree`, and lends the file to `visit`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Library` when the parser fails or `WalkError::Unsupported`
    /// when the language does not read the file.
    fn walk(
        &self,
        request: WalkRequest<'_>,
        tree: &mut FileTreeWriter<'_, Self::Instruments>,
        scratch: &mut Self::Scratch,
        visit: &mut impl FileVisit<Instruments = Self::Instruments>,
    ) -> Result<(), WalkError>;
}
