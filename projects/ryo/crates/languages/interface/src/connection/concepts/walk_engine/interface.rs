//! Typed `WalkEngine` contract and its `NumberedReader` handle.

use super::types::OptionalCapabilities;
use crate::author::types::SourcePath;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, VisitServicePort,
};

use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use crate::connection::types::{
    Coverage, FileRelation, FillDemand, ProjectUse, Recognition, RenderSupport,
};

use ryo_relations::rows::types::TextCarriage;

use ryo_relations::{
    catalog::types::{Expansions, Relation},
    terms::types::UnknownName,
};
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::KindBits;
use ryo_tree::tree_read::types::TokenDemand;

/// Typed per-worker reader opened from `WalkEngine::open`.
pub trait NumberedReaderServicePort {
    /// Releases the last file's syntax storage while keeping parser scratch warm.
    fn release_tree(&mut self);
    /// Inspect the retained file between requests during worker lifecycle tests.
    #[cfg(test)]
    fn retained_kinds(&self) -> &[KindBits];

    /// Bind the downstream receiver before the first request.
    type Session<'a, C>: From<(&'a mut Self, &'a mut C)> + VisitServicePort
    where
        Self: 'a,
        C: NumberedConsumerServicePort + 'a;
}

/// Typed per-file walk engine stored inside `LanguageConnection`.
pub trait WalkEngineServicePort: Send + Sync {
    /// Optional capabilities promised by the language merged with catalog tree capabilities.
    fn capabilities(&self) -> OptionalCapabilities;

    /// Parser configuration identity for cache reuse.
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_>;

    /// Static coverage verdict for `relation`.
    fn coverage(&self, relation: Relation) -> Coverage;

    /// Whether `relation` includes embedded or macro expansions.
    fn includes_expansions(&self, relation: Relation) -> Expansions;

    /// Analysis required before the parser releases its input for this relation.
    fn fill_demand(&self, relation: Relation) -> FillDemand;

    /// Whether dropping tokens changes the IDs of outer nodes.
    fn node_id_demand(&self) -> TokenDemand;

    /// Number of grammar kinds in the language's vocabulary.
    fn kind_count(&self) -> Count;

    /// Language-declared file-scope named relations.
    fn named_declarations(&self) -> &'static [FileRelation];

    /// Opens one per-worker reader over this language's frozen fixed-name base.
    type Reader<'a>: NumberedReaderServicePort
    where
        Self: 'a;
    /// Open one reader sharing this walk's metadata.
    fn open(&self) -> Self::Reader<'_>;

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

    /// Classifies candidate texts as identifiers or non-identifiers for source-word screening.
    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]);

    /// Whether tokens of `kind` carry their written text.
    fn spells(&self, kind: KindBits) -> TextCarriage;

    /// Unknown-name reasons declared by the language.
    fn unknown_reasons(&self) -> &'static [UnknownName];

    /// Whether the language consults project context during walks.
    fn uses_project(&self) -> ProjectUse;

    /// Static grammar kinds, fields, and fixed names of the language.
    fn vocabulary(&self) -> WalkVocabulary;
}
