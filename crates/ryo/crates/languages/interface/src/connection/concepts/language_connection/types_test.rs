//! Unit tests for `LanguageConnection` storage, clone, and debug formatting.

use super::interface::{NumberedReader, WalkEngine};
use super::types::{construct, get_build, get_name, get_project, get_walk};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    Bytes, ManifestName, ObservedEntries, PrimaryFileRole, ProjectEntries, SourcePath,
};
use crate::connection::concepts::file_project::interface::FileProject;
use crate::connection::concepts::manifest::interface::ProjectEngine;
use crate::connection::concepts::manifest::types::{ProjectRequest, Resolved};
use crate::connection::concepts::project_rows::types::ProjectFileRows;
use crate::connection::concepts::source_words::types::SourceWords;
use crate::connection::concepts::typed_reader::types::NumberedFile;
use crate::connection::concepts::vocabulary::types::{
    LanguageBuild, ParseConfigurationIdentity, SkippedDirectory, WalkVocabulary,
};
use crate::connection::errors::{ProjectError, WalkError};
use crate::connection::types::{
    Coverage, FileRelation, LanguageNaming, ProjectUse, Recognition, RelationNeeds, WalkRequest,
};
use ryo_operators::TextCarriage;
use ryo_relations::{
    AbsenceCause, Expansions, FileId, LanguageName, OptionalCapability, Relation, RowWriter,
    UnknownName,
};
use ryo_table::Count;
use ryo_tree::{FileTree, KindBits};

struct StubReader;
impl NumberedReader for StubReader {
    fn visit(
        &mut self,
        _: WalkRequest<'_>,
        _: RelationNeeds<'_>,
        _: &[&FileRelation],
        _: &dyn FileProject,
        _: &mut FileTree,
        _: &mut Symbols,
        _: &mut dyn FnMut(NumberedFile<'_>, &mut Symbols),
    ) -> Result<(), WalkError> {
        Err(WalkError::Unsupported)
    }
}

struct StubWalk;
impl WalkEngine for StubWalk {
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
    fn open(&self) -> Box<dyn NumberedReader + '_> {
        Box::new(StubReader)
    }
    fn projections(&self) -> &'static [Relation] {
        &[]
    }
    fn recognizes(&self, _: SourcePath<'_>, _: LanguageNaming) -> Recognition {
        Recognition::Declines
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
    fn file_entries(&self, _: &ProjectRequest, _: FileId, _: &Bytes, _: &mut ProjectEntries) {}
    fn file_rows(
        &self,
        _: &ProjectRequest,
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
        _: &ProjectRequest,
        _: &mut Symbols,
        _: &mut dyn RowWriter,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }
    fn project_entries(&self, _: &ProjectRequest, _: &mut ProjectEntries) {}
}

#[test]
fn language_connection_storage_accessors_and_debug() {
    let conn = construct(
        LanguageName::from("alpha".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        StubWalk,
        StubProject,
    );
    let cloned = conn.clone();
    assert_eq!(
        get_name(&cloned).as_ref(),
        "alpha",
        "preserves language name"
    );
    assert_eq!(
        get_build(&cloned).as_ref(),
        "0.1.0",
        "preserves build version"
    );
    assert_eq!(
        usize::from(get_walk(&cloned).kind_count()),
        2_usize,
        "borrows walk engine"
    );
    assert!(
        get_project(&cloned).manifest_names().is_empty(),
        "borrows project engine"
    );
    assert!(
        format!("{cloned:?}").contains("LanguageConnection"),
        "Debug names LanguageConnection"
    );
}
