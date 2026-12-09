//! Unit tests for `read_visit_tables` binary search miss and unclaimed visit accounting.

use super::schema::read_visit_tables;
use super::types::{PopulationCatalog, VisitContext};
use crate::cross_file::service_test::fake_store::FakeStores;
use crate::scan::concepts::crossing_origins::types::ProjectFileRead;
use crate::scan::concepts::file_relations::schema::catalog_shape;
use crate::scan::errors::FileRefusal;
use crate::scan::types::FileLanguage;
use ryo_language::{
    Bytes, FilePath, FileProject, GivenProjectInventory, ObservedEntries, ObservedEntryState,
    ProjectRequest, ProjectSearchScope, Repository, RootPath, SourcePath,
};
use ryo_relations::{
    Catalog, CatalogService, Column, ColumnKeyness, ColumnLookup, Expansions, FactForm, FileId,
    HostKind, NameRef, NodeExtent, Relation, RelationLookup, RowScope, TreeCoverage, TreeReading,
};
use ryo_symbols::FrozenDictionary;
use ryo_table::{CellKind, ColumnName, Count, Shape, ShapeColumn, StoredRead as _, WorkerShare};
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
    let factory = FakeStores::default();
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
    let catalog = PopulationCatalog::from_catalog(&CatalogService);
    let err = read_visit_tables(
        &catalog,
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
    let factory = FakeStores::default();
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
    let catalog = PopulationCatalog::from_catalog(&CatalogService);
    let rows = read_visit_tables(
        &catalog,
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

struct SingleColCatalog;

impl Catalog for SingleColCatalog {
    fn all(&self) -> &'static [Relation] {
        &[Relation::SourceDependency]
    }
    fn name(&self, relation: Relation) -> NameRef<'static> {
        CatalogService.name(relation)
    }
    fn relation_named(&self, text: NameRef<'_>) -> RelationLookup {
        CatalogService.relation_named(text)
    }
    fn relation_of(&self, column: Column) -> Relation {
        CatalogService.relation_of(column)
    }
    fn number_of(&self, relation: Relation) -> Count {
        CatalogService.number_of(relation)
    }
    fn columns(&self, relation: Relation) -> &'static [Column] {
        CatalogService.columns(relation)
    }
    fn column_name(&self, column: Column) -> NameRef<'static> {
        CatalogService.column_name(column)
    }
    fn column_named(&self, relation: Relation, text: NameRef<'_>) -> ColumnLookup {
        CatalogService.column_named(relation, text)
    }
    fn kind(&self, column: Column) -> CellKind {
        CatalogService.kind(column)
    }
    fn kinds(&self, _relation: Relation) -> &'static [CellKind] {
        &[CellKind::File]
    }
    fn fact_form(&self, relation: Relation) -> FactForm {
        CatalogService.fact_form(relation)
    }
    fn scope_of(&self, relation: Relation) -> RowScope {
        CatalogService.scope_of(relation)
    }
    fn key_columns(&self, relation: Relation) -> &'static [Column] {
        CatalogService.key_columns(relation)
    }
    fn is_key(&self, column: Column) -> ColumnKeyness {
        CatalogService.is_key(column)
    }
    fn effective_extent(&self, extent: NodeExtent, expansions: Expansions) -> NodeExtent {
        CatalogService.effective_extent(extent, expansions)
    }
    fn covers_own_tree_for(&self, relation: Relation, expansions: Expansions) -> TreeCoverage {
        CatalogService.covers_own_tree_for(relation, expansions)
    }
    fn tree_reading(&self, relation: Relation) -> TreeReading {
        CatalogService.tree_reading(relation)
    }
    fn host_cell_kind(&self, kind: HostKind) -> CellKind {
        CatalogService.host_cell_kind(kind)
    }
}

#[test]
fn read_visit_tables_uses_injected_catalog_kinds_not_hardcoded_service() {
    let factory = FakeStores::default();
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let custom_shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let prep = ryo_operators::run::service::prepare(&mut buffers, &custom_shape);
    let custom_catalog = PopulationCatalog::from_catalog(&SingleColCatalog);
    let visit = sample_visit(vec![FilePath::from("a.txt".to_owned())]);
    let obs = NoopObserver(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut fills = [ryo_operators::run::service::write_filled(
        &mut buffers,
        &prep,
    )];
    let mut res = ProjectFileRead::default();
    let rows = read_visit_tables(
        &custom_catalog,
        &visit,
        FileId::from(0_u32),
        SourcePath::from("a.txt"),
        &obs,
        &Bytes::default(),
        FileLanguage::Unclaimed,
        &[Relation::SourceDependency],
        &[Count::from(0_usize)],
        &mut words,
        &mut fills,
        &mut res,
    )
    .expect("injected catalog succeeds");
    assert_eq!(rows, Count::from(0_usize));
    // SingleColCatalog has 1 column vs CatalogService's multi-column SourceDependency;
    // validating against the 1-column shape succeeds only when the injected catalog was used.
    let [filler] = fills;
    let validated = ryo_operators::run::service::filled(&mut buffers, filler)
        .expect("matches 1-column injected catalog shape");
    let tbl = ryo_operators::run::service::bound(&buffers, &validated);
    assert_eq!(
        ryo_operators::run::service::read(&mut buffers, &tbl).width(),
        Count::from(1_usize)
    );
}
