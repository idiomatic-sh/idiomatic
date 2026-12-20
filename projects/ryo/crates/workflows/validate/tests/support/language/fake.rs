//! Minimal language walk and project stubs shared by `ryo_validate` integration tests.

use ryo_language::KindBits;
use ryo_language::TokenDemand;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use ryo_language::connection::concepts::manifest::types::{
    PerFileSupport, ProjectRequest, Resolved,
};
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::source_words::types::SourceWords;
use ryo_language::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort, VisitServicePort,
};
use ryo_language::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::types::FillDemand;
use ryo_language::connection::types::{
    Coverage, FileRelation, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_table::table::types::{Count, NameText};

/// Unimplemented numbered reader stub paired with [`StubSession`].
pub(crate) struct StubReader;

/// Visit session stub produced from [`StubReader`].
pub(crate) struct StubSession;

impl NumberedReaderServicePort for StubReader {
    type Session<'a, C>
        = StubSession
    where
        C: NumberedConsumerServicePort + 'a;

    fn release_tree(&mut self) {}
}

impl<C: NumberedConsumerServicePort> From<(&mut StubReader, &mut C)> for StubSession {
    fn from(_: (&mut StubReader, &mut C)) -> Self {
        Self
    }
}

impl VisitServicePort for StubSession {
    fn visit(&mut self, _: VisitRequest<'_>, _: &mut Symbols) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

/// Empty walk engine stub exposing no named declarations.
pub(crate) struct StubWalk;

impl WalkEngineServicePort for StubWalk {
    type Reader<'a> = StubReader;

    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities::default()
    }

    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("stub")
    }

    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn kind_count(&self) -> Count {
        Count::from(0_usize)
    }

    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }

    fn open(&self) -> Self::Reader<'_> {
        StubReader
    }

    fn fill_demand(&self, _: Relation) -> FillDemand {
        FillDemand::Unwanted
    }
    fn node_id_demand(&self) -> TokenDemand {
        TokenDemand::NodesOnly
    }
    fn projections(&self) -> &'static [Relation] {
        &[]
    }

    fn recognizes(&self, _: SourcePath<'_>) -> Recognition {
        Recognition::Declines
    }

    fn render_support(&self) -> RenderSupport {
        RenderSupport::Unsupported
    }

    fn skips(&self) -> &'static [SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> SourceWords {
        SourceWords::Undeclared
    }

    fn classify_source_words(&self, texts: &[NameText<'_>], out: &mut [WordForm]) {
        for (_, slot) in texts.iter().zip(out) {
            *slot = WordForm::NotIdentifier;
        }
    }

    fn spells(&self, _: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }

    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }

    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary::default()
    }
}

/// Empty linked project stub reporting no manifests.
pub(crate) struct StubProject;

impl LinkedServicePort for StubProject {
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoManifests)
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }

    fn file_entries(&self, _: &ProjectRequest<'_>, _: FileId, _: &Bytes, _: &mut ProjectEntries) {}

    fn file_rows(
        &self,
        _: &ProjectRequest<'_>,
        _: FileId,
        _: &Bytes,
        _: &ObservedEntries,
        _: &mut Symbols,
        _: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Err(ProjectError::Unsupported)
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _: &ProjectRequest<'_>,
        _: &mut Symbols,
        _: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _: &ProjectRequest<'_>, _: &mut ProjectEntries) {}
}
