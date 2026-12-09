//! Unit tests for connection value types (`FillerSentence`, `NamedRequest`, `ProjectUse`, `FillCompleteness`).

use super::concepts::file_project::interface::FileProject;
use super::types::{
    FieldRequest, FillCompleteness, FillerSentence, LanguageNaming, NamedRequest, NoteRequest,
    ProjectUse, RelationNeeds, VisitRequest, WalkRequest,
};
use crate::author::concepts::symbol_table::types::Symbols;
use crate::author::types::{
    ByteSlice, FilePath, ObservedEntries, ObservedEntryState, ProjectSearchScope, SourcePath,
};
use ryo_relations::FileId;
use ryo_symbols::FrozenDictionary;
use ryo_tree::FileTree;
use std::path::Path;

struct StubProject(ProjectSearchScope);

impl FileProject for StubProject {
    fn entry(&self, _: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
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

    let tree = FileTree::default();
    let project = StubProject(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut symbols = Symbols::default();
    let walk_request = WalkRequest {
        path: SourcePath::from("a.src"),
        file: FileId::from(1_u32),
        source: ByteSlice::from(&b""[..]),
        naming: LanguageNaming::Named,
        notes: NoteRequest::Unwanted,
        fields: FieldRequest::Wanted,
    };
    let request = NamedRequest {
        tree: &tree,
        relations: &[],
        request: walk_request,
        project: &project,
        words: &mut words,
        symbols: &mut symbols,
    };
    assert!(
        format!("{request:?}").contains("NamedRequest"),
        "NamedRequest implements Debug"
    );

    let visit = VisitRequest {
        request: walk_request,
        needs: RelationNeeds(&[]),
        named: &[],
        project: &project,
    };
    assert!(
        format!("{visit:?}").contains("VisitRequest"),
        "VisitRequest implements Debug"
    );
}
