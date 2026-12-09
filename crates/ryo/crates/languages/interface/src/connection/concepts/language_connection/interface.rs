//! Erased `WalkEngine` contract and its `NumberedReader` handle.

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::SourcePath;
use crate::connection::concepts::file_project::interface::FileProject;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::WalkError;
use crate::connection::types::{
    Coverage, FileRelation, LanguageNaming, ProjectUse, Recognition, RelationNeeds, WalkRequest,
};
use ryo_operators::TextCarriage;
use ryo_relations::{Expansions, OptionalCapability, Relation, UnknownName};
use ryo_table::Count;
use ryo_tree::{FileTree, KindBits};

/// Erased per-worker reader opened from `WalkEngine::open`.
pub trait NumberedReader {
    /// Walks one file into `tree` and passes the numbered file to `consume`.
    ///
    /// # Errors
    ///
    /// Returns `WalkError::Unsupported` when the language cannot read or parse the file.
    // ignore: idiomatic.arch/no-lint-suppressions - outbound/language/api.txt mandates these 8 parameters on NumberedReader::visit
    #[expect(
        clippy::too_many_arguments,
        reason = "api.txt mandates 8 parameters on NumberedReader::visit"
    )]
    fn visit(
        &mut self,
        request: WalkRequest<'_>,
        needs: RelationNeeds<'_>,
        named: &[&FileRelation],
        // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
        project: &dyn FileProject,
        tree: &mut FileTree,
        symbols: &mut Symbols,
        // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
        consume: &mut dyn FnMut(NumberedFile<'_>, &mut Symbols),
    ) -> Result<(), WalkError>;
}

/// Erased per-file walk engine stored inside `LanguageConnection`.
pub trait WalkEngine: Send + Sync {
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
    // ignore: idiomatic.arch/no-dyn-trait - outbound/language/api.txt heterogeneous language-plugin boundary
    fn open(&self) -> Box<dyn NumberedReader + '_>;

    /// Native tree relations projected directly from the file tree.
    fn projections(&self) -> &'static [Relation];

    /// Whether the language reads `path` under the given naming mode.
    fn recognizes(&self, path: SourcePath<'_>, naming: LanguageNaming) -> Recognition;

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
