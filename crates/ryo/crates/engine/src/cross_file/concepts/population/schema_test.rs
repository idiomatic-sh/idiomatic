//! Unit tests for `read_visit_tables` binary search miss and unclaimed visit accounting.

use super::schema::read_visit_tables;
use super::types::VisitContext;
use crate::scan::concepts::crossing_origins::types::ProjectFileRead;
use crate::scan::concepts::file_relations::schema::catalog_shape;
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileLanguage;
use instrumentation::Off;
use ryo_language::{
    Bytes, FilePath, FileProject, GivenProjectInventory, ObservedEntries, ObservedEntryState,
    ProjectRequest, ProjectSearchScope, Repository, RootPath, SourcePath,
};
use ryo_relations::{CatalogService, FileId, Relation};
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::FrozenDictionary;
use ryo_table::{Count, StoredRead as _, WorkerShare};
use std::path::Path;

struct NoopObserver(ProjectSearchScope);

impl FileProject for NoopObserver {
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

fn sample_visit(files: Vec<FilePath>) -> VisitContext {
    VisitContext {
        request: ProjectRequest {
            root: RootPath::from("/repo".to_owned()),
            repository: Repository::Given,
            search_scope: ProjectSearchScope::Undeclared,
            given_inventory: GivenProjectInventory::default(),
            observed_entries: ObservedEntries::default(),
            manifests: Vec::new(),
            files,
            notes: Vec::new(),
            wanted: vec![Relation::SourceDependency],
        },
        connections: Vec::new(),
    }
}

#[test]
fn missing_inventory_path_returns_exact_inventory_refusal() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = catalog_shape(&CatalogService, Relation::SourceDependency);
    let prep = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let visit = sample_visit(vec![FilePath::from("a.txt".to_owned())]);
    let obs = NoopObserver(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut fills = [ryo_operators::run::service::write_filled(
        &mut buffers,
        &prep,
    )];
    let mut res = ProjectFileRead::default();
    let err = read_visit_tables(
        &visit,
        FileId::from(0_u32),
        SourcePath::from("missing.txt"),
        &obs,
        &Bytes::default(),
        FileLanguage::Unclaimed,
        &[Relation::SourceDependency],
        &[Count::from(0_usize)],
        &mut words,
        &mut fills,
        &mut res,
    )
    .expect_err("must refuse");
    assert!(
        matches!(err, FileRefusal::Project(msg) if msg.as_ref() == "missing.txt is not in the project inventory")
    );
}

#[test]
fn unclaimed_file_counts_one_successful_in_visit_read() {
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = catalog_shape(&CatalogService, Relation::SourceDependency);
    let prep = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let visit = sample_visit(vec![
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ]);
    let obs = NoopObserver(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut fills = [ryo_operators::run::service::write_filled(
        &mut buffers,
        &prep,
    )];
    let mut res = ProjectFileRead::default();
    let rows = read_visit_tables(
        &visit,
        FileId::from(1_u32),
        SourcePath::from("b.txt"),
        &obs,
        &Bytes::default(),
        FileLanguage::Unclaimed,
        &[Relation::SourceDependency],
        &[Count::from(0_usize)],
        &mut words,
        &mut fills,
        &mut res,
    )
    .expect("unclaimed succeeds");
    assert_eq!(rows, Count::from(0_usize));
    assert_eq!(res.visit_projects, Count::from(1_usize));
    let [filler] = fills;
    let validated = ryo_operators::run::service::filled(&mut buffers, filler).expect("empty valid");
    let tbl = ryo_operators::run::service::bound(&buffers, &validated);
    assert_eq!(
        usize::from(ryo_operators::run::service::read(&mut buffers, &tbl).rows()),
        0_usize
    );
}
