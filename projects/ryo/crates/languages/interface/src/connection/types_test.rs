//! Unit tests for connection value types (`FillerSentence`, `NamedRequest`, `ProjectUse`, `FillCompleteness`).
use super::concepts::file_project::interface::FileProjectServicePort as FileProject;
use crate::author::types::{
    ByteSlice, FilePath, ObservedEntries, ObservedEntryState, ProjectSearchScope, SourcePath,
};
use crate::connection::types::{
    FieldRequest, FillCompleteness, FillDemand, FillerSentence, LanguageNaming, NamedRequest,
    NoteRequest, ProjectUse, VisitRequest, WalkRequest, WordRequest,
};
use instrumentation::Off;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_tree::tree_read::types::TokenDemand;
use std::path::Path;

use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{Bytes, ManifestName, PrimaryFileRole, ProjectEntries};
use crate::connection as language_connection;
use crate::connection::concepts::manifest::types::{PerFileSupport, ProjectRequest, Resolved};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, VisitServicePort,
};
use crate::connection::concepts::vocabulary::types::{
    ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary, WordForm,
};
use crate::connection::concepts::walk_engine::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::interface::ConnectionServicePort as _;
use crate::connection::types::LanguageBuild;
use crate::connection::types::LanguageConnection;
use crate::connection::types::{Coverage, FileRelation, Recognition, RenderSupport};
use crate::project::concepts::linked::interface::LinkedServicePort as ProjectEngine;

use crate::connection::concepts::walk_engine::types::OptionalCapabilities;
use ryo_relations::rows::types::TextCarriage;
use ryo_relations::{
    catalog::types::{Expansions, Relation},
    description::types::LanguageName,
    terms::types::{AbsenceCause, UnknownName},
};
use ryo_table::table::types::{Count, NameText};
use ryo_tree::tree_read::types::KindBits;

struct StubProject(ProjectSearchScope);

impl FileProject for StubProject {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::empty()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

#[test]
fn connection_types_round_trip_and_format() {
    let sentence = FillerSentence::from("partial read".to_owned());
    assert_eq!(
        sentence.as_ref(),
        "partial read",
        "FillerSentence borrows str"
    );
    assert_eq!(
        String::from(sentence),
        "partial read",
        "FillerSentence converts to String"
    );

    assert_ne!(
        ProjectUse::Reads,
        ProjectUse::Ignores,
        "ProjectUse variants are distinct"
    );
    assert_ne!(
        FillCompleteness::Complete,
        FillCompleteness::Incomplete,
        "FillCompleteness variants are distinct"
    );

    let mut words =
        crate::author::types_test::fixture_symbols::new(Off).layer(&FrozenDictionary::empty());
    let walk_request = WalkRequest {
        path: SourcePath::from("a.src"),
        file: FileId::from(1_u32),
        source: ByteSlice::from(&b""[..]),
        fields: FieldRequest::Wanted,
        fills: FillDemand::Unwanted,
    };
    let request = NamedRequest {
        relations: &[],
        words: &mut words,
    };
    assert!(
        format!("{request:?}").contains("NamedRequest"),
        "NamedRequest implements Debug"
    );

    let visit = VisitRequest {
        request: walk_request,
        naming: LanguageNaming::Named,
        notes: NoteRequest::Unwanted,
        words: WordRequest::Unwanted,
    };
    assert!(
        format!("{visit:?}").contains("VisitRequest"),
        "VisitRequest implements Debug"
    );

    let project = StubProject(ProjectSearchScope::Undeclared);
    assert_eq!(
        project.entry(Path::new("a.src")),
        ObservedEntryState::Unknown
    );
    assert_eq!(project.entries(&[]), ObservedEntries::empty());
    assert_eq!(*project.search_scope(), ProjectSearchScope::Undeclared);
}

#[cfg(test)]
#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod test_tables;

struct StubReader;
impl NumberedReader for StubReader {
    type Session<'a, C>
        = Self
    where
        C: NumberedConsumer + 'a;
    fn release_tree(&mut self) {}
    fn retained_kinds(&self) -> &[KindBits] {
        &[]
    }
}
impl<C: NumberedConsumer> From<(&mut StubReader, &mut C)> for StubReader {
    fn from(_: (&mut Self, &mut C)) -> Self {
        Self
    }
}
impl VisitServicePort for StubReader {
    fn visit(&mut self, _: VisitRequest<'_>, _: &mut Symbols) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

struct StubWalk;
impl WalkEngine for StubWalk {
    type Reader<'a> = StubReader;
    fn capabilities(&self) -> OptionalCapabilities {
        OptionalCapabilities(Vec::new())
    }
    fn configuration_identity(&self) -> ParseConfigurationIdentity<'_> {
        ParseConfigurationIdentity::from("")
    }
    fn coverage(&self, _: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }
    fn includes_expansions(&self, _: Relation) -> Expansions {
        Expansions::Excluded
    }
    fn kind_count(&self) -> Count {
        Count::from(2_usize)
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
        WalkVocabulary::empty()
    }
}

struct StubLinkedProject;
impl ProjectEngine for StubLinkedProject {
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
        Ok(Resolved::empty())
    }
    fn project_entries(&self, _: &ProjectRequest<'_>, _: &mut ProjectEntries) {}
}

#[test]
fn language_connection_storage_accessors_and_debug() {
    let conn = registration(
        LanguageName::from("alpha".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        StubWalk,
        StubLinkedProject,
    );
    let cloned = conn.clone();
    assert_eq!(
        cloned.as_ref().identity.name.as_ref(),
        "alpha",
        "preserves language name"
    );
    assert_eq!(
        cloned.as_ref().identity.build.as_ref(),
        "0.1.0",
        "preserves build version"
    );
    assert_eq!(
        usize::from(cloned.as_ref().walk.kind_count()),
        2_usize,
        "borrows walk engine"
    );
    assert!(
        cloned.as_ref().project.manifest_names().is_empty(),
        "borrows project engine"
    );
    assert!(
        format!("{cloned:?}").contains("LanguageConnection"),
        "Debug names LanguageConnection"
    );
}

fn registration<W, P>(
    name: LanguageName,
    build: LanguageBuild,
    walk: W,
    project: P,
) -> LanguageConnection<W, P>
where
    W: WalkEngine,
    P: ProjectEngine,
{
    language_connection::factory::new(walk, project, Off).connect(name, build)
}
