//! Unit tests for `LanguageConnection` storage, clone, and debug formatting.

use super::interface::{
    NumberedReaderServicePort as NumberedReader, WalkEngineServicePort as WalkEngine,
};
use super::types::LanguageConnection;
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::language_connection;
use crate::connection::concepts::language_connection::interface::LanguageConnectionServicePort;
use crate::connection::concepts::manifest::types::{PerFileSupport, ProjectRequest, Resolved};
use crate::connection::concepts::project_engine::interface::ProjectEngineServicePort as ProjectEngine;
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::interface::{
    NumberedConsumerServicePort as NumberedConsumer, VisitServicePort,
};
use crate::connection::concepts::vocabulary::types::{
    LanguageBuild, ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::{
    Coverage, FileRelation, ProjectUse, Recognition, RenderSupport, VisitRequest,
};
use instrumentation::Off;
use ryo_operators::run::types::TextCarriage;
use ryo_relations::{
    catalog::types::{Expansions, OptionalCapability, Relation},
    cells::types::FileId,
    description::types::LanguageName,
    terms::types::{AbsenceCause, UnknownName},
};
use ryo_table::table::types::Count;
use ryo_tree::tree_read::types::KindBits;

struct StubReader;
impl NumberedReader for StubReader {
    type Session<'a, C>
        = Self
    where
        C: NumberedConsumer + 'a;
    fn release_tree(&mut self) {}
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
    fn capabilities(&self) -> Vec<OptionalCapability> {
        Vec::new()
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

struct StubProject;
impl ProjectEngine for StubProject {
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

#[test]
fn language_connection_storage_accessors_and_debug() {
    let conn = registration(
        LanguageName::from("alpha".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        StubWalk,
        StubProject,
    );
    let cloned = conn.clone();
    assert_eq!(
        cloned.identity.name.as_ref(),
        "alpha",
        "preserves language name"
    );
    assert_eq!(
        cloned.identity.build.as_ref(),
        "0.1.0",
        "preserves build version"
    );
    assert_eq!(
        usize::from(cloned.walk.kind_count()),
        2_usize,
        "borrows walk engine"
    );
    assert!(
        cloned.project.manifest_names().is_empty(),
        "borrows project engine"
    );
    assert!(
        format!("{cloned:?}").contains("LanguageConnection"),
        "Debug names LanguageConnection"
    );
}

fn registration<W: WalkEngine, P: ProjectEngine>(
    name: LanguageName,
    build: LanguageBuild,
    walk: W,
    project: P,
) -> LanguageConnection<W, P> {
    language_connection::factory::new(walk, project, Off).connect(name, build)
}
