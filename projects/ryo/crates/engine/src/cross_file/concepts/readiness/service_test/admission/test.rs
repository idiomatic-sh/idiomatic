//! Admitted paths resolve by inventory order, not by the supplied file number.
use crate::cross_file::concepts::readiness::interface::ReadinessServicePort;
use crate::cross_file::types::RequestFile;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use instrumentation::Off;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::SourcePath;
use ryo_relations::cells::types::FileId;
use std::sync::Arc;

#[test]
fn resolve_admitted_paths_rejects_undeclared_and_duplicate_paths() {
    check(&super::super::super::factory::new(
        Arc::new(crate::scan::service_test::catalog(Off)),
        Arc::new(crate::scan::service_test::test_catalog()),
        Off,
    ));
}
fn check(svc: &impl ReadinessServicePort) {
    let inv = [
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let nums = [FileId::from(10_u32), FileId::from(20_u32)];

    let ok_files = [RequestFile::Absent {
        file: FileId::from(0_u32),
        path: SourcePath::from("b.txt"),
    }];
    assert_eq!(
        svc.resolve_admitted_paths(&ok_files, &inv, &nums),
        Ok(
            crate::cross_file::concepts::readiness::types::AdmittedFileIds(vec![FileId::from(
                20_u32
            )])
        )
    );

    let missing = [RequestFile::Absent {
        file: FileId::from(0_u32),
        path: SourcePath::from("z.txt"),
    }];
    assert_eq!(
        svc.resolve_admitted_paths(&missing, &inv, &nums),
        Err(FileRefusal::Project(ProjectRefusal::from(
            "undeclared path z.txt".to_owned()
        )))
    );
    assert_eq!(
        svc.resolve_admitted_paths(&ok_files, &inv, &[FileId::from(10_u32)]),
        Err(FileRefusal::Project(ProjectRefusal::from(
            "undeclared path b.txt".to_owned()
        )))
    );

    let dup = [
        RequestFile::Absent {
            file: FileId::from(0_u32),
            path: SourcePath::from("a.txt"),
        },
        RequestFile::Absent {
            file: FileId::from(1_u32),
            path: SourcePath::from("a.txt"),
        },
    ];
    assert_eq!(
        svc.resolve_admitted_paths(&dup, &inv, &nums),
        Err(FileRefusal::Project(ProjectRefusal::from(
            "duplicate admitted path".to_owned()
        )))
    );
}
