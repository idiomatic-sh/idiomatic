//! Unit tests for connection value types (`FillerSentence`, `NamedRequest`, `ProjectUse`, `FillCompleteness`).
use super::concepts::file_project::interface::FileProjectServicePort as FileProject;
use crate::author::types::{
    ByteSlice, FilePath, ObservedEntries, ObservedEntryState, ProjectSearchScope, SourcePath,
};
use crate::connection::types::{
    FieldRequest, FillCompleteness, FillerSentence, LanguageNaming, NamedRequest, NoteRequest,
    ProjectUse, VisitRequest, WalkRequest, WordRequest,
};
use instrumentation::Off;
use ryo_relations::cells::types::FileId;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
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

    let mut words = crate::author::types_test::fixture_symbols::new(Off).layer(&FrozenDictionary::default());
    let walk_request = WalkRequest {
        path: SourcePath::from("a.src"),
        file: FileId::from(1_u32),
        source: ByteSlice::from(&b""[..]),
        fields: FieldRequest::Wanted,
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
    assert_eq!(project.entries(&[]), ObservedEntries::default());
    assert_eq!(*project.search_scope(), ProjectSearchScope::Undeclared);
}

#[path = "../../tests/support/tables/fake.rs"]
pub(crate) mod test_tables;
