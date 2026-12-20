//! Registration metadata, reusable provider state and the request-only walk contract.

use crate::author::types::SourcePath;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::parsed_file_visit::interface::ParsedVisitServicePort;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WordForm,
};
use crate::connection::errors::WalkError;
use crate::connection::types::{FileRelation, FillDemand, ProjectUse, Recognition, WalkRequest};

use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};

use ryo_relations::terms::types::UnknownName;

use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::TokenDemand;

/// Lifecycle contract for per-worker scratch buffers reused across file walks.
///
/// The owning wrapper (`TypedWalkReader`) calls [`reset_after_file`](Self::reset_after_file)
/// once at the end of every file visit that reaches `walk` on both success and error paths. Implementations must
/// clear transient per-file state and shrink oversized buffers back to bounded soft caps while
/// preserving normal small-file capacities for warm zero-allocation reuse.
pub trait WalkScratchServicePort: Send + 'static {
    /// Clears per-file transient state and shrinks buffers that grew past their soft caps.
    fn reset_after_file(&mut self);
}

/// A reader's provider supplies metadata and the concrete operation to construct
/// for the lifetime of the borrowed output tree and downstream consumer.
pub trait WalkProviderServicePort: Fillers + Sized {
    /// Bound operation. The tree storage can outlive the shorter visit that writes it.
    type UseCase<'a, Tree: TreeReadServicePort, V: ParsedVisitServicePort<Self> + 'a>: WalkServicePort
        + From<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
    /// Per-worker scratch buffers created once per worker and reused across files.
    type Scratch: WalkScratchServicePort;

    /// Construct reusable parser storage for this worker once it passes registration checks.
    fn parser_scratch(&self) -> Self::Scratch;

    /// Number of grammar kinds in this language's trees, sizing `FileTreeWriter` once per file.
    const KIND_COUNT: Count;

    /// Providers with interleaved node and token IDs need tokens for ID projections.
    const NODE_ID_DEMAND: TokenDemand = TokenDemand::NodesOnly;

    /// Analysis required before the parser releases its input for this relation.
    const FILL_DEMAND: fn(Relation) -> FillDemand = |_| FillDemand::Unwanted;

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

    /// Classifies candidate texts as identifiers or non-identifiers for source-word screening.
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]);

    /// Reasons this language may emit for unresolved names.
    fn unknown_reasons(&self) -> &'static [UnknownName];

    /// Reports whether this language consults project observations during file walks.
    fn uses_project(&self) -> ProjectUse;
}

/// Runs one file with a previously bound writer, scratch buffer and visitor.
///
/// The request describes the file. Its caller cannot change the parser, output
/// destination, measurement policy or visitor through the operation.
pub trait WalkServicePort {
    /// On success, lend exactly one parsed file to the bound visitor.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Library` for a parser failure or `WalkError::Unsupported`
    /// if the provider does not read this file.
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError>;
}
