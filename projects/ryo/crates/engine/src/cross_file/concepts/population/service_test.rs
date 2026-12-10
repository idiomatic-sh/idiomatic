//! Unit tests for `PopulationService`, `ProjectTables`, and `read_visit_tables`.

use super::service::ProjectPopulationService;
use super::types::{PopulationCatalog, ProjectPopulation, VisitContext, VisitReadRequest};
use crate::cross_file::types::{ProjectAuthority, ProjectInputs, ProjectReach, ProjectRoot};
use crate::scan::concepts::crossing_origins::interface::ProjectTables as _;
use crate::scan::concepts::crossing_origins::types::{ProjectFileRead, WitnessAvailability};
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::FileLanguage;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    Bytes, FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError,
    LanguagePort, LinkedNames, ManifestReading, NoteRequest, ObservedEntries, ObservedEntryState,
    ProjectAnswer, ProjectEntries, ProjectRequest, ProjectSearchScope, ProjectToRead, Repository,
    RootPath, SourcePath, SymbolTableService, Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::programs;
use ryo_relations::{
    Catalog, CatalogService, Column, ColumnKeyness, ColumnLookup, DescriptionService, Expansions,
    FactForm, FileId, HostKind, KindVocabularies, NameRef, NodeExtent, Relation, RelationLookup,
    RowScope, RowWriter, TreeCoverage, TreeReading,
};
use ryo_symbols::FrozenDictionary;
use ryo_table::{
    CellKind, ColumnName, Count, PackTables, Shape, ShapeColumn, StoredRead as _, WorkerShare,
};
use std::path::Path;
use std::sync::Arc;

fn catalog_shape<Cat>(catalog: &Cat, relation: Relation) -> Shape
where
    Cat: Catalog,
{
    let columns = catalog
        .columns(relation)
        .iter()
        .map(|&col| ShapeColumn {
            name: ColumnName::from(<&str>::from(catalog.column_name(col)).to_owned()),
            kind: catalog.kind(col),
        })
        .collect::<Vec<_>>();
    Shape::from(columns)
}

struct EmptyLang;

impl LanguagePort for EmptyLang {
    fn connections(&self) -> &[LanguageConnection] {
        &[]
    }

    fn kind_vocabularies(&self) -> KindVocabularies {
        KindVocabularies(Vec::new())
    }

    fn linked(&self) -> LinkedNames {
        LinkedNames(Vec::new())
    }

    fn project(
        &self,
        _project: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        Ok(ProjectAnswer::default())
    }

    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries::default()
    }

    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

struct EmptyObs(ProjectSearchScope);

impl FileProject for EmptyObs {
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
fn refused_project_root_answers_whole_project_and_unwanted_notes() {
    let factory = Arc::new(Store::default());
    let svc = ProjectPopulationService::new(
        Arc::new(EmptyLang),
        Arc::clone(&factory),
        Arc::new(CatalogService),
        DescriptionService,
        Arc::new(SymbolTableService),
        Off,
    );
    let progs = programs(
        FrozenDictionary::default(),
        ryo_symbols::TextId::from(0_u32),
        Vec::new(),
        Vec::new(),
    );
    let root = RootPath::from("/missing".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = EmptyObs(scope.clone());
    let inputs = ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check: ProjectRoot::Refused(ToolMessage::from("unavailable root".to_owned())),
        inventory: &[],
        scope: &scope,
        given_inventory: &given,
        observe: &obs,
    };
    let pop = svc.build_project_population(&progs, &[], &inputs);
    assert_eq!(pop.reads_in_visit(), NoteRequest::Unwanted);
    assert_eq!(
        pop.per_file(RuleOrdinal::from(0_u32)),
        ProjectReach::WholeProject
    );
    let mut buffers =
        ryo_operators::run::service::open(&*factory, WorkerShare(Count::from(1_usize)));
    let shape = catalog_shape(&CatalogService, Relation::PackageDependency);
    let prep = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let mut fill = ryo_operators::run::service::write_filled(&mut buffers, &prep);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    assert_eq!(
        pop.witness(
            Relation::PackageDependency,
            SourcePath::from("a.txt"),
            FileId::from(0_u32),
            &mut words,
            &mut fill,
        ),
        WitnessAvailability::Unavailable
    );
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

fn empty_population(
    catalog: PopulationCatalog,
) -> ProjectPopulation<<Store as PackTables>::Packed, Off, SymbolTableService> {
    ProjectPopulation {
        reach: FxHashMap::default(),
        parts: FxHashMap::default(),
        words: FrozenDictionary::default(),
        visit: None,
        catalog,
        symbols: Arc::new(SymbolTableService),
        instruments: Off,
    }
}

#[test]
fn missing_inventory_path_returns_exact_inventory_refusal() {
    let factory = Store::default();
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = catalog_shape(&CatalogService, Relation::SourceDependency);
    let prep = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let visit = sample_visit(vec![FilePath::from("a.txt".to_owned())]);
    let obs = EmptyObs(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut fills = [ryo_operators::run::service::write_filled(
        &mut buffers,
        &prep,
    )];
    let mut res = ProjectFileRead::default();
    let pop = empty_population(PopulationCatalog::from_catalog(&CatalogService));
    let notes = Bytes::default();
    let visit_rels = [Relation::SourceDependency];
    let visit_indices = [Count::from(0_usize)];
    let req = VisitReadRequest {
        file: FileId::from(0_u32),
        path: SourcePath::from("missing.txt"),
        observe: &obs,
        notes: &notes,
        language: FileLanguage::Unclaimed,
        visit_rels: &visit_rels,
        visit_indices: &visit_indices,
    };
    let err = pop
        .read_visit_tables(&visit, &req, &mut words, &mut fills, &mut res)
        .expect_err("must refuse");
    assert!(
        matches!(err, FileRefusal::Project(msg) if msg.as_ref() == "missing.txt is not in the project inventory")
    );
}

#[test]
fn unclaimed_file_counts_one_successful_in_visit_read() {
    let factory = Store::default();
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let shape = catalog_shape(&CatalogService, Relation::SourceDependency);
    let prep = ryo_operators::run::service::prepare(&mut buffers, &shape);
    let visit = sample_visit(vec![
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ]);
    let obs = EmptyObs(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut fills = [ryo_operators::run::service::write_filled(
        &mut buffers,
        &prep,
    )];
    let mut res = ProjectFileRead::default();
    let pop = empty_population(PopulationCatalog::from_catalog(&CatalogService));
    let notes = Bytes::default();
    let visit_rels = [Relation::SourceDependency];
    let visit_indices = [Count::from(0_usize)];
    let req = VisitReadRequest {
        file: FileId::from(1_u32),
        path: SourcePath::from("b.txt"),
        observe: &obs,
        notes: &notes,
        language: FileLanguage::Unclaimed,
        visit_rels: &visit_rels,
        visit_indices: &visit_indices,
    };
    let rows = pop
        .read_visit_tables(&visit, &req, &mut words, &mut fills, &mut res)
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
    let factory = Store::default();
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
    let custom_shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let prep = ryo_operators::run::service::prepare(&mut buffers, &custom_shape);
    let pop = empty_population(PopulationCatalog::from_catalog(&SingleColCatalog));
    let visit = sample_visit(vec![FilePath::from("a.txt".to_owned())]);
    let obs = EmptyObs(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::intern::service::layer(&FrozenDictionary::default());
    let mut fills = [ryo_operators::run::service::write_filled(
        &mut buffers,
        &prep,
    )];
    let mut res = ProjectFileRead::default();
    let notes = Bytes::default();
    let visit_rels = [Relation::SourceDependency];
    let visit_indices = [Count::from(0_usize)];
    let req = VisitReadRequest {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        observe: &obs,
        notes: &notes,
        language: FileLanguage::Unclaimed,
        visit_rels: &visit_rels,
        visit_indices: &visit_indices,
    };
    let rows = pop
        .read_visit_tables(&visit, &req, &mut words, &mut fills, &mut res)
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
