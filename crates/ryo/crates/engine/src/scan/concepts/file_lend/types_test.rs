//! Unit tests for `WorkerFile` parts round-trip and debug formatting.

use super::types::{WorkerFile, WorkerFileParts};
use crate::scan::concepts::crossing_origins::types::SinkEvent;
use crate::scan::concepts::file_visit::types::{FileDemand, ScanScratch};
use crate::scan::concepts::outcomes::types::{FileAnswers, OpenCounters};
use crate::scan::types::{
    EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead, ProjectNotes, ScanFile,
    Selection,
};
use instrumentation::Off;
use ryo_language::{
    FilePath, FileProject, LanguageNaming, ObservedEntries, ObservedEntryState, ProjectSearchScope,
    RootPath, SourcePath,
};
use ryo_relations::FileId;
use ryo_store::{ColumnPoolService, Store};
use ryo_tree::LocateService;
use std::path::Path;

type TestStore = Store<ColumnPoolService<Off>, Off>;

struct DummyObserve(ProjectSearchScope);
impl FileProject for DummyObserve {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::Unknown
    }
    fn entries(&self, _paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::default()
    }
    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

#[test]
fn worker_file_parts_round_trip_and_debug() {
    let observe = DummyObserve(ProjectSearchScope::Undeclared);
    let root = RootPath::from("/repo".to_owned());
    let empty_projects: [(); 0] = [];
    let mut scratch = ScanScratch::<TestStore, LocateService<Off>, (), ()>::from_parts(
        None,
        OpenCounters::default(),
        Vec::new(),
    );
    let mut findings = FileAnswers::<TestStore>::default();
    let mut sink = |_: SinkEvent<'_, '_, TestStore>| Ok(());
    let file = ScanFile {
        file: FileId::from(1_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"abc"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: Selection::Individual,
            rules: &[],
        },
        naming: LanguageNaming::Detected,
        observe: &observe,
        project_tables: &empty_projects,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let worker_file = WorkerFile::from_parts(WorkerFileParts {
        file,
        demand: FileDemand::default(),
        scratch: &mut scratch,
        findings: &mut findings,
        sink: &mut sink,
    });
    assert_ne!(format!("{worker_file:?}"), "");
    let parts = worker_file.into_parts();
    assert_eq!(parts.file.file, FileId::from(1_u32));
}
