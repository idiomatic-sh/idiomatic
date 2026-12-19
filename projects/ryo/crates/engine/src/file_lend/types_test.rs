//! Unit tests for `WorkerFile` parts round-trip and debug formatting.

use super::types::WorkerFile;
use crate::file_visit::types::FileDemand;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::FileAnswers;
use crate::scan::types::{
    EnabledRules, ExecutablePermission, FileBytes, FileLanguage, FileRead, ProjectNotes, ScanFile,
    SelectionNumber,
};
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::connection::types::LanguageNaming;
use ryo_relations::cells::types::FileId;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;

type TestStore = Store;

#[test]
fn worker_file_parts_round_trip_and_debug() {
    let root = RootPath::from("/repo".to_owned());
    let mut findings = FileAnswers::<<TestStore as Tables>::Answers>::default();

    let file = ScanFile {
        file: FileId::from(1_u32),
        path: SourcePath::from("a.src"),
        language: FileLanguage::Unclaimed,
        read: FileRead::Available {
            bytes: FileBytes::from(&b"abc"[..]),
            executable: ExecutablePermission::NotExecutable,
        },
        rules: EnabledRules {
            selection: SelectionNumber::from(0_u32),
            rules: &[],
        },
        naming: LanguageNaming::Detected,
        project: ProjectNotes::Unwanted,
        executable: Ok(ExecutablePermission::NotExecutable),
        root: &root,
    };
    let demand = FileDemand::default();
    let worker_file = WorkerFile {
        file: &file,
        demand: &demand,
        findings: &mut findings,
    };
    assert_ne!(format!("{worker_file:?}"), "");
    assert_eq!(worker_file.file.file, FileId::from(1_u32));
}
