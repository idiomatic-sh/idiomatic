//! Per-file `WalkUseCase` contract implemented by every language crate.

use crate::author::types::SourcePath;
use crate::connection::concepts::file_visit::interface::ParsedVisit;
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

/// Clear and shrink plain per-worker buffers. A walk with additional cleanup
/// policies invokes these operations from its own `reset_after_file`.
pub trait WalkScratch: Default + Send + 'static {
    /// Clears per-file transient state and shrinks buffers that grew past their soft caps.
    fn reset_after_file(&mut self);
}

/// Per-file walk contract implemented by a language and linked through `link!`.
pub trait WalkUseCase: Fillers {
    /// Per-worker scratch buffers created once per worker and reused across files.
    type Scratch: WalkScratch;

    /// The numbered reader calls this once whenever a walk finishes, including
    /// failures and unwinding. Keep normal capacities for the next file, and
    /// release oversized buffers. Override when cleanup needs bound services.
    fn reset_after_file(&self, scratch: &mut Self::Scratch) {
        scratch.reset_after_file();
    }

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
        visit: &mut impl ParsedVisit<Self>,
    ) -> Result<(), WalkError>;
}
