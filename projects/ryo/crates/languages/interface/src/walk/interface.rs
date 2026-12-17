//! Registration metadata, reusable provider state and the request-only walk contract.
use crate::author::schema::CheckedNames;
use crate::author::types::{ByteSlice, SourcePath};
use crate::connection::concepts::file_visit::interface::FileVisitServicePort as ParsedVisitServicePort;
use crate::connection::concepts::fillers::interface::FillersServicePort as Fillers;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::types::{FileRelation, ProjectUse, Recognition, WalkRequest};
use instrumentation::Instruments;
use ryo_relations::catalog::types::{Expansions, OptionalCapability, Relation};
use ryo_relations::cells::types::{FileId, NodeId};
use ryo_relations::terms::types::UnknownName;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::types::{Count, NameText, Position};
use ryo_tree::tree_read::interface::TreeReadServicePort;
use ryo_tree::tree_read::types::FileColumns;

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

/// The worker owns the grammar and cell encoder. Reads borrow a completed file tree.
pub trait SyntaxServicePort {
    /// Ordered names indexed by the same codes used to write the tree.
    fn vocabulary(&self) -> WalkVocabulary;

    /// Encode a file and position as the identifier used by relation rows.
    fn node(&self, file: FileId, at: Position) -> NodeId;

    /// Look up the grammar name for a tree element.
    fn kind(&self, table: &FileColumns, at: Position) -> NameText<'static>;

    /// Borrow a token's exact bytes. Return an empty slice for non-tokens or unavailable spans.
    fn token_text<'a>(
        &self,
        table: &FileColumns,
        source: ByteSlice<'a>,
        at: Position,
    ) -> ByteSlice<'a>;
}

/// The parser selected at registration. Its per-file reader borrows this worker,
/// the engine writer and only the parser's reusable buffers.
pub trait SyntaxOutboundPort<I: Instruments>: Sized + Send + Sync + 'static {
    /// Private parser buffers kept across files by the owning worker.
    type Scratch: Default + 'static;
    /// The writer and scratch stay borrowed until this reader is dropped.
    type Reader<'a, Tree: TreeReadServicePort>: SyntaxReadServicePort
        + From<(&'a Self, &'a mut Tree, &'a mut Self::Scratch)>;
}

/// Reads one file through a parser already bound to its output and workspace.
pub trait SyntaxReadServicePort {
    /// Write syntax events and recoverable diagnostics for this request.
    ///
    /// # Errors
    ///
    /// Return a walk failure if no usable file tree can be produced.
    fn read(&mut self, request: &WalkRequest<'_>) -> Result<(), WalkError>;
}

/// Constructs independently owned file walkers with a stable grammar and configuration.
///
/// The first instance describes the language at registration. Each opened reader
/// gets a fresh instance. Every instance must describe the same language.
pub trait WalkFactoryServicePort: Send + Sync + 'static {
    /// Concrete per-reader language implementation.
    type Worker: WalkProviderServicePort;

    /// Create a worker using the dependencies selected at the edge.
    fn worker(&self) -> Self::Worker;
}

/// A reader's provider supplies metadata and the concrete operation to construct
/// for the lifetime of the borrowed output tree and downstream consumer.
pub trait WalkProviderServicePort: Fillers + Sized {
    /// Bound operation. The tree storage can outlive the shorter visit that writes it.
    type UseCase<'a, Tree: TreeReadServicePort, V: ParsedVisitServicePort<Self> + 'a>: WalkUseCase
        + From<(&'a Self, &'a mut Tree, &'a mut Self::Scratch, &'a mut V)>;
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
}

/// Runs one file with a previously bound writer, scratch buffer and visitor.
///
/// The request describes the file. Its caller cannot change the parser, output
/// destination, measurement policy or visitor through the operation.
pub trait WalkUseCase {
    /// On success, lend exactly one parsed file to the bound visitor.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Library` for a parser failure or `WalkError::Unsupported`
    /// if the provider does not read this file.
    fn walk(&mut self, request: WalkRequest<'_>) -> Result<(), WalkError>;
}

/// Freeze the validated fixed spellings once for every reader of this registration.
pub trait AuthorServicePort {
    /// Reserve slot zero for empty text, then assign the names in declaration order.
    fn freeze(&self, names: CheckedNames<'_>) -> FrozenDictionary;
}
