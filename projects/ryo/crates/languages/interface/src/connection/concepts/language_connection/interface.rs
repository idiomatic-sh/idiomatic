//! Erased `WalkEngine` contract and its `NumberedReader` handle.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::SourcePath;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::types::{
    Coverage, FileRelation, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use ryo_operators::TextCarriage;
use ryo_relations::{Expansions, OptionalCapability, Relation, UnknownName};
use ryo_table::Count;
use ryo_tree::{FileTree, KindBits};

/// Erased per-worker reader opened from `WalkEngine::open`.
pub trait NumberedReader {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: instrumentation::Instruments;
    /// Walks one file into `tree` and passes the numbered file to `consume`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Unsupported` when the language cannot read or parse the file.
    fn visit(
        &mut self,
        visit: VisitRequest<'_>,
        tree: &mut FileTree<Self::Instruments>,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary
        consume: &mut dyn FnMut(NumberedFile<'_, Self::Instruments>, &mut Symbols),
    ) -> Result<(), WalkError>;
}

/// Erased per-file walk engine stored inside `LanguageConnection`.
pub trait WalkEngine: Send + Sync {
    /// Instruments selected for the worker’s tree and dictionary layers.
    type Instruments: instrumentation::Instruments;
    /// Optional capabilities promised by the language merged with catalog tree capabilities.
    fn capabilities(&self) -> Vec<OptionalCapability>;

    /// Parser configuration identity for cache reuse.
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_>;

    /// Static coverage verdict for `relation`.
    fn coverage(&self, relation: Relation) -> Coverage;

    /// Whether `relation` includes embedded or macro expansions.
    fn includes_expansions(&self, relation: Relation) -> Expansions;

    /// Number of grammar kinds in the language's vocabulary.
    fn kind_count(&self) -> Count;

    /// Language-declared file-scope named relations.
    fn named_declarations(&self) -> &'static [FileRelation];

    /// Opens one per-worker reader over this language's frozen fixed-name base.
    // ignore: idiomatic.arch/no-dyn-trait - heterogeneous language-plugin boundary (boxed/erased provider objects)
    fn open(&self) -> Box<dyn NumberedReader<Instruments = Self::Instruments> + '_>;

    /// Native tree relations projected directly from the file tree.
    fn projections(&self) -> &'static [Relation];

    /// Whether the language recognizes `path` by its path, filename, or extension.
    fn recognizes(&self, path: SourcePath<'_>) -> Recognition;

    /// Static syntax-rendering capability declared by the language.
    fn render_support(&self) -> RenderSupport;

    /// Directories skipped at any depth for this language.
    fn skips(&self) -> &'static [SkippedDirectory];

    /// Source-word screening guarantee declared by the language.
    fn source_words(&self) -> SourceWords;

    /// Whether tokens of `kind` carry their written text.
    fn spells(&self, kind: KindBits) -> TextCarriage;

    /// Unknown-name reasons declared by the language.
    fn unknown_reasons(&self) -> &'static [UnknownName];

    /// Whether the language consults project context during walks.
    fn uses_project(&self) -> ProjectUse;

    /// Static grammar kinds, fields, and fixed names of the language.
    fn vocabulary(&self) -> WalkVocabulary;
}

/// Access the two shared engines selected at registration.
pub trait Connected {
    /// Recorder selected for the shared language worker.
    type Instruments: instrumentation::Instruments;
    /// Registered provider name.
    fn name(&self) -> &ryo_relations::LanguageName;
    /// Registered provider build.
    fn build(&self) -> &crate::connection::concepts::vocabulary::types::LanguageBuild;
    /// Borrow the registered file walk.
    fn walk(&self) -> &super::types::LinkedWalk<Self::Instruments>;
    /// Borrow the registered project reader.
    fn project(&self) -> &super::types::LinkedEngine;
}

/// Bind the validated walk and project engines at the heterogeneous registry boundary.
pub trait Connect<I: instrumentation::Instruments>: Send + Sync {
    /// Connection retained by the registry.
    type Linked: Connected<Instruments = I>;
    /// Erase the selected pair after validation.
    fn connect<W, P>(
        &self,
        name: ryo_relations::LanguageName,
        build: crate::connection::concepts::vocabulary::types::LanguageBuild,
        walk: W,
        project: P,
    ) -> Self::Linked
    where
        W: WalkEngine<Instruments = I> + 'static,
        P: crate::connection::concepts::manifest::interface::ProjectEngine + 'static;
}
