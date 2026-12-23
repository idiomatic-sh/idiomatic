//! Empty `LanguagePortServicePort` doubles for tests and replays that link no real language providers.
use core::marker::PhantomData;
use instrumentation::Instruments;
use ryo_language::TokenDemand;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::{
    Bytes, FilePath, FixedNames, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries,
    SourcePath,
};
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort;
use ryo_language::connection::concepts::language_port::types::{
    ManifestReading, ProjectAnswer, ProjectToRead,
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
    FieldNames, LinkedNames, ParseConfigurationIdentity, SkippedDirectory, UnknownReasons,
    WalkKinds, WalkVocabulary, WordForm,
};
use ryo_language::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort, WalkEngineServicePort,
};
use ryo_language::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_language::connection::errors::{ProjectError, WalkError};
use ryo_language::connection::types::FillDemand;
use ryo_language::connection::types::{
    Coverage, FileRelation, LanguageConnection, ProjectUse, Recognition, RenderSupport,
    VisitRequest,
};
use ryo_language::project::concepts::linked::interface::LinkedServicePort;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::catalog::types::{Expansions, Relation};
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::KindVocabularies;
use ryo_relations::terms::types::{AbsenceCause, UnknownName};
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::KindBits;

/// Placeholder `WalkEngineServicePort` for empty language-port doubles returning `&[]`.
#[derive(Debug, Default)]
pub(crate) struct EmptyWalk;

/// Placeholder `NumberedReaderServicePort` for [`EmptyWalk`].
#[derive(Debug, Default)]
pub(crate) struct EmptyWalkReader;

/// Placeholder `VisitServicePort` for [`EmptyWalkReader`].
pub(crate) struct EmptyVisitSession<'a, C>(PhantomData<(&'a mut EmptyWalkReader, &'a mut C)>);

impl<'a, C> From<(&'a mut EmptyWalkReader, &'a mut C)> for EmptyVisitSession<'a, C> {
    fn from((_reader, _consumer): (&'a mut EmptyWalkReader, &'a mut C)) -> Self {
        Self(PhantomData)
    }
}

impl<C: NumberedConsumerServicePort> VisitServicePort for EmptyVisitSession<'_, C> {
    fn visit(&mut self, _visit: VisitRequest<'_>, _symbols: &mut Symbols) -> Result<(), WalkError> {
        Ok(())
    }
}

impl NumberedReaderServicePort for EmptyWalkReader {
    type Session<'a, C>
        = EmptyVisitSession<'a, C>
    where
        Self: 'a,
        C: NumberedConsumerServicePort + 'a;

    fn release_tree(&mut self) {}
}

impl WalkEngineServicePort for EmptyWalk {
    type Reader<'a>
        = EmptyWalkReader
    where
        Self: 'a;

    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities::default()
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("")
    }
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn kind_count(&self) -> Count {
        Count::from(0_usize)
    }
    fn named_declarations(&self) -> &'static [FileRelation] {
        &[]
    }
    fn open(&self) -> Self::Reader<'_> {
        EmptyWalkReader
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
    fn recognizes(&self, _path: SourcePath<'_>) -> Recognition {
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
    fn spells(&self, _kind: KindBits) -> TextCarriage {
        TextCarriage::Omitted
    }
    fn unknown_reasons(&self) -> &'static [UnknownName] {
        &[]
    }
    fn uses_project(&self) -> ProjectUse {
        ProjectUse::Ignores
    }
    fn vocabulary(&self) -> WalkVocabulary {
        WalkVocabulary {
            grammar: Vec::new(),
            roots: Vec::new(),
            node_kinds: 0_usize.into(),
            kinds: WalkKinds(Vec::new()),
            fields: FieldNames(Vec::new()),
            fixed: FixedNames(Vec::new()),
        }
    }
}

/// Placeholder `LinkedServicePort` for empty language-port doubles returning `&[]`.
#[derive(Debug, Default)]
pub(crate) struct EmptyLinkedProject;

impl LinkedServicePort for EmptyLinkedProject {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }
    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }
    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }
    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }
    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }
    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

/// Empty `LanguagePortServicePort` with zero linked languages.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct EmptyLanguage<I>(pub(crate) I);

impl<I: Instruments> LanguagePortServicePort for EmptyLanguage<I> {
    type Walk = EmptyWalk;
    type Project = EmptyLinkedProject;
    type Instruments = I;

    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
        &[]
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames::default()
    }

    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }

    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }

    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons::default()
    }
}
