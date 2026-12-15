//! Unit tests for `PopulationService`, `ProjectTables`, and `read_visit_tables`.

use super::interface::PopulationServicePort;
use super::service::PopulationParts;
use super::service::ProjectPopulation;
use super::types::{PopulationCatalog, VisitContext, VisitReadRequest};
use crate::cross_file::types::{ProjectAuthority, ProjectInputs, ProjectReach, ProjectRoot};
use crate::scan::concepts::crossing_origins::interface::ProjectTables as _;
use crate::scan::concepts::crossing_origins::types::{ProjectFileRead, WitnessAvailability};
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::FileLanguage;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    AbsenceCause, Bytes, Coverage, FilePath, FileProject, GivenProjectInventory, LanguageBuild,
    LanguageConnection, LanguageError, LanguageName, LanguageNumber, LanguagePort, LinkedNames,
    ManifestName, ManifestReading, NoteRequest, ObservedEntries, ObservedEntryState,
    PerFileSupport, PrimaryFileRole, ProjectAnswer, ProjectEngine, ProjectEntries, ProjectError,
    ProjectFileRows, ProjectRequest, ProjectSearchScope, ProjectToRead, Repository, Resolved,
    RootPath, SourcePath, SymbolTableService, Symbols, ToolMessage, UnknownReasons,
};
use ryo_operators::RuleOrdinal;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_programs::programs;
use ryo_relations::{
    CatalogService, DescriptionService,
    catalog::interface::Catalog,
    catalog::types::{
        Column, ColumnKeyness, ColumnLookup, Expansions, FactForm, NameRef, NodeExtent, Relation,
        RelationLookup, RowScope, TreeCoverage, TreeReading,
    },
    cells::types::FileId,
    description::types::{HostKind, KindVocabularies},
};
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;

use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::{
    stored_read::interface::StoredReadServicePort as _,
    table::{
        schema::Shape,
        types::{CellKind, ColumnName, Count, ShapeColumn},
    },
    tables::types::WorkerShare,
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
    type Instruments = Off;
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
        _rows: &mut ProjectFileRows,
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

/// Unavailable roots and empty inventory must never start in-visit reads.
fn refused_population<P>(svc: &impl PopulationServicePort<Instruments = Off, Population = P>) -> P
where
    P: crate::scan::concepts::crossing_origins::interface::ProjectTables<Off>,
{
    assert_eq!(
        svc.supports_in_visit(&[], &[Relation::ProjectNamespaceMembership]),
        ryo_tree::tree_read::types::Presence::Absent
    );
    assert_eq!(
        svc.supports_in_visit(&[FilePath::from("a.py".to_owned())], &[]),
        ryo_tree::tree_read::types::Presence::Absent
    );
    let progs = programs(
        FrozenDictionary::default(),
        ryo_symbols::lookup::types::TextId::from(0_u32),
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
    pop
}

#[test]
fn refused_project_root_answers_whole_project_and_unwanted_notes() {
    let factory = Arc::new(Store::default());
    let selected = crate::ProjectSourceParts {
        symbols: Arc::new(SymbolTableService),
        language: Arc::new(EmptyLang),
        stores: Arc::clone(&factory),
        catalog: Arc::new(CatalogService),
        instruments: Off,
        dictionaries: ryo_symbols::factory::new(Off),
    };
    let svc = super::factory::new(PopulationParts {
        sources: selected.clone(),
        description: DescriptionService,
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(Off),
            ryo_relations::row_writer::service::RowWriterService::new(Off),
            Off,
        ),
    });
    let shared = svc.sources();
    assert!(Arc::ptr_eq(&shared.language, &selected.language));
    assert!(Arc::ptr_eq(&shared.catalog, &selected.catalog));
    assert!(Arc::ptr_eq(&shared.stores, &selected.stores));
    assert!(Arc::ptr_eq(&shared.symbols, &selected.symbols));
    let pop = refused_population(&svc);
    assert_eq!(
        pop.per_file(RuleOrdinal::from(0_u32)),
        ProjectReach::WholeProject
    );
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = catalog_shape(&CatalogService, Relation::PackageDependency);
    let prep = buffers.writes().prepare(&shape);
    let mut fill = buffers.writes().write_filled(&prep);
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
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
        root: RootPath::from("/repo".to_owned()),
        repository: Repository::Given,
        search_scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        files,
        wanted: vec![Relation::SourceDependency],
        connections: Vec::new(),
    }
}

type TestProjector<I> = ryo_relations::form::service::FormService<
    ryo_relations::cells::service::RowEncoder<I>,
    ryo_relations::row_writer::service::RowWriterService<I>,
    I,
>;

fn empty_population<I>(
    kit: I,
    catalog: PopulationCatalog,
) -> ProjectPopulation<
    Store,
    I,
    SymbolTableService,
    TestProjector<I>,
    impl ryo_symbols::intern::interface::InternServicePort<Instruments = I>,
>
where
    I: instrumentation::Instruments,
{
    ProjectPopulation {
        stores: Arc::new(Store::default()),
        reach: FxHashMap::default(),
        parts: FxHashMap::default(),
        words: FrozenDictionary::default(),
        visit: None,
        catalog,
        interner: crate::cross_file::concepts::project_collect::service::SymbolInterner::new(
            Arc::new(SymbolTableService),
            ryo_symbols::factory::new(kit.clone()),
        ),
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(kit.clone()),
            ryo_relations::row_writer::service::RowWriterService::new(kit.clone()),
            kit.clone(),
        ),
        instruments: kit,
    }
}

#[test]
fn missing_inventory_path_returns_exact_inventory_refusal() {
    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = catalog_shape(&CatalogService, Relation::SourceDependency);
    let prep = buffers.writes().prepare(&shape);
    let visit = sample_visit(vec![FilePath::from("a.txt".to_owned())]);
    let obs = EmptyObs(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let mut fills = [buffers.writes().write_filled(&prep)];
    let mut res = ProjectFileRead::default();
    let pop = empty_population(Off, PopulationCatalog::from_catalog(&CatalogService));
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
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = catalog_shape(&CatalogService, Relation::SourceDependency);
    let prep = buffers.writes().prepare(&shape);
    let visit = sample_visit(vec![
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ]);
    let obs = EmptyObs(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let mut fills = [buffers.writes().write_filled(&prep)];
    let mut res = ProjectFileRead::default();
    let pop = empty_population(Off, PopulationCatalog::from_catalog(&CatalogService));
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
    let validated = ryo_table::fill_writer::interface::FillWriterServicePort::filled(filler)
        .expect("empty valid");
    let tbl = buffers.as_ref().bound(&validated);
    assert_eq!(usize::from(buffers.as_ref().read(&tbl).rows()), 0_usize);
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
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let custom_shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("file".to_owned()),
        kind: CellKind::File,
    }]);
    let prep = buffers.writes().prepare(&custom_shape);
    let pop = empty_population(Off, PopulationCatalog::from_catalog(&SingleColCatalog));
    let visit = sample_visit(vec![FilePath::from("a.txt".to_owned())]);
    let obs = EmptyObs(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let mut fills = [buffers.writes().write_filled(&prep)];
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
    let validated = ryo_table::fill_writer::interface::FillWriterServicePort::filled(filler)
        .expect("matches 1-column injected catalog shape");
    let tbl = buffers.as_ref().bound(&validated);
    assert_eq!(buffers.as_ref().read(&tbl).width(), Count::from(1_usize));
}

struct PanicOnPerFileProjectEngine;

impl ProjectEngine for PanicOnPerFileProjectEngine {
    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoManifests)
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Unsupported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[]
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
        panic!("file_entries must not be called when per_file_support is Unsupported");
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        panic!("file_rows must not be called when per_file_support is Unsupported");
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

struct DummyWalkEngine;

impl ryo_language::WalkEngine for DummyWalkEngine {
    fn capabilities(&self) -> Vec<ryo_relations::catalog::types::OptionalCapability> {
        Vec::new()
    }

    fn configuration_identity(&self) -> ryo_language::ParseConfigurationIdentity<'_> {
        ryo_language::ParseConfigurationIdentity::from("")
    }

    fn coverage(&self, _relation: Relation) -> Coverage {
        Coverage::Absent(AbsenceCause::NoSuchConstruct)
    }

    fn includes_expansions(&self, _relation: Relation) -> Expansions {
        Expansions::Excluded
    }

    fn kind_count(&self) -> Count {
        Count::from(0_usize)
    }

    fn named_declarations(&self) -> &'static [ryo_language::FileRelation] {
        &[]
    }

    fn open(&self) -> Box<dyn ryo_language::NumberedReader + '_> {
        panic!("open unused in per-file support test");
    }

    fn projections(&self) -> &'static [Relation] {
        &[]
    }

    fn recognizes(&self, _path: SourcePath<'_>) -> ryo_language::Recognition {
        ryo_language::Recognition::Declines
    }

    fn render_support(&self) -> ryo_language::RenderSupport {
        ryo_language::RenderSupport::Unsupported
    }

    fn skips(&self) -> &'static [ryo_language::SkippedDirectory] {
        &[]
    }

    fn source_words(&self) -> ryo_language::SourceWords {
        ryo_language::SourceWords::Undeclared
    }

    fn spells(&self, _kind: ryo_language::KindBits) -> ryo_operators::TextCarriage {
        ryo_operators::TextCarriage::Omitted
    }

    fn unknown_reasons(&self) -> &'static [ryo_relations::terms::types::UnknownName] {
        &[]
    }

    fn uses_project(&self) -> ryo_language::ProjectUse {
        ryo_language::ProjectUse::Ignores
    }

    fn vocabulary(&self) -> ryo_language::WalkVocabulary {
        ryo_language::WalkVocabulary {
            kinds: ryo_language::WalkKinds(Vec::new()),
            fields: ryo_language::FieldNames(Vec::new()),
            fixed: ryo_language::FixedNames(Vec::new()),
        }
    }
}

pub(crate) fn test_connection() -> LanguageConnection {
    LanguageConnection::new(
        LanguageName::from("unsupported-lang".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        DummyWalkEngine,
        PanicOnPerFileProjectEngine,
    )
}

#[test]
fn unsupported_per_file_language_skips_file_entries_and_file_rows_without_counting_visit_projects()
{
    let factory = Store::default();
    let mut buffers =
        ryo_operators::FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = catalog_shape(&CatalogService, Relation::SourceDependency);
    let prep = buffers.writes().prepare(&shape);
    let conn = test_connection();
    let mut visit = sample_visit(vec![FilePath::from("a.ts".to_owned())]);
    visit.connections.push(conn);
    let obs = EmptyObs(ProjectSearchScope::Undeclared);
    let mut words = ryo_symbols::factory::new(Off).layer(&FrozenDictionary::default());
    let mut fills = [buffers.writes().write_filled(&prep)];
    let mut res = ProjectFileRead::default();
    let pop = empty_population(Off, PopulationCatalog::from_catalog(&CatalogService));
    let notes = Bytes::default();
    let visit_rels = [Relation::SourceDependency];
    let visit_indices = [Count::from(0_usize)];
    let req = VisitReadRequest {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.ts"),
        observe: &obs,
        notes: &notes,
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        visit_rels: &visit_rels,
        visit_indices: &visit_indices,
    };
    let rows = pop
        .read_visit_tables(&visit, &req, &mut words, &mut fills, &mut res)
        .expect("unsupported per-file language short-circuits cleanly");
    assert_eq!(rows, Count::from(0_usize));
    assert_eq!(
        res.visit_projects,
        Count::from(0_usize),
        "unsupported per-file language must not increment visit_projects"
    );
    let [filler] = fills;
    let validated = ryo_table::fill_writer::interface::FillWriterServicePort::filled(filler)
        .expect("empty valid");
    let tbl = buffers.as_ref().bound(&validated);
    assert_eq!(usize::from(buffers.as_ref().read(&tbl).rows()), 0_usize);
}

struct PerFileNamespaceAndWholeAnalyzedProject;

impl ProjectEngine for PerFileNamespaceAndWholeAnalyzedProject {
    fn coverage(&self, relation: Relation) -> Coverage {
        if matches!(
            relation,
            Relation::ProjectNamespaceMembership | Relation::AnalyzedSource
        ) {
            Coverage::Answers
        } else {
            Coverage::Absent(AbsenceCause::NoManifests)
        }
    }

    fn per_file_support(&self) -> PerFileSupport {
        PerFileSupport::Supported
    }

    fn per_file_relations(&self) -> &'static [Relation] {
        &[Relation::ProjectNamespaceMembership]
    }

    fn file_entries(
        &self,
        _request: &ProjectRequest<'_>,
        _file: FileId,
        _bytes: &Bytes,
        _entries: &mut ProjectEntries,
    ) {
    }

    fn file_rows(
        &self,
        _request: &ProjectRequest<'_>,
        file: FileId,
        _bytes: &Bytes,
        _observed: &ObservedEntries,
        _symbols: &mut Symbols,
        rows: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        use ryo_relations::catalog::types::ProjectNamespaceMembershipRow;
        ryo_relations::row_writer::interface::Rows::<ProjectNamespaceMembershipRow>::partial_at(
            rows,
            file,
            "incomplete namespace".into(),
            ryo_relations::row_writer::types::Missing::Any,
        );
        Ok(Resolved::default())
    }

    fn manifest_names(&self) -> &'static [ManifestName] {
        &[]
    }

    fn primary_role(&self, _path: SourcePath<'_>) -> PrimaryFileRole {
        PrimaryFileRole::Source
    }

    fn project(
        &self,
        _request: &ProjectRequest<'_>,
        _symbols: &mut Symbols,
        _out: &mut ProjectFileRows,
    ) -> Result<Resolved, ProjectError> {
        Ok(Resolved::default())
    }

    fn project_entries(&self, _request: &ProjectRequest<'_>, _entries: &mut ProjectEntries) {}
}

struct SingleConnLang(Vec<LanguageConnection>);

impl LanguagePort for SingleConnLang {
    type Instruments = Off;
    fn connections(&self) -> &[LanguageConnection] {
        &self.0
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
        _rows: &mut ProjectFileRows,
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

#[test]
fn per_file_routing_rejects_whole_project_only_relations_like_analyzed_source() {
    let conn = LanguageConnection::new(
        LanguageName::from("py-like".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        DummyWalkEngine,
        PerFileNamespaceAndWholeAnalyzedProject,
    );
    let factory = Arc::new(Store::default());
    let svc = super::factory::new(PopulationParts {
        sources: crate::ProjectSourceParts {
            symbols: Arc::new(SymbolTableService),
            language: Arc::new(SingleConnLang(vec![conn])),
            stores: factory,
            catalog: Arc::new(CatalogService),
            instruments: Off,
            dictionaries: ryo_symbols::factory::new(Off),
        },
        description: DescriptionService,
        projector: ryo_relations::form::service::FormService::new(
            ryo_relations::cells::service::RowEncoder::new(Off),
            ryo_relations::row_writer::service::RowWriterService::new(Off),
            Off,
        ),
    });
    let refused = refused_population(&svc);
    assert_eq!(
        refused.per_file(RuleOrdinal::from(0_u32)),
        ProjectReach::WholeProject
    );
    check(&svc);
}

fn check(svc: &impl PopulationServicePort<Instruments = Off>) {
    let files = [FilePath::from("a.py".to_owned())];
    assert_eq!(
        svc.supports_in_visit(&files, &[Relation::ProjectNamespaceMembership]),
        ryo_tree::tree_read::types::Presence::Present,
        "relation declared in per_file_relations is eligible for in-visit routing"
    );
    assert_eq!(
        svc.supports_in_visit(&files, &[Relation::AnalyzedSource]),
        ryo_tree::tree_read::types::Presence::Absent,
        "relation answered only whole-project must never route to per-file visit"
    );
    assert_eq!(
        svc.supports_in_visit(
            &files,
            &[
                Relation::ProjectNamespaceMembership,
                Relation::AnalyzedSource
            ]
        ),
        ryo_tree::tree_read::types::Presence::Absent,
        "mixed set containing a whole-project-only relation must fall back to whole-project"
    );
}

#[test]
fn visit_delivers_partial_through_the_selected_projector_and_writer() {
    let kit = instrumentation::recording::Recorder::default();
    let pop = empty_population(
        kit.clone(),
        PopulationCatalog::from_catalog(&CatalogService),
    );
    let relation = Relation::ProjectNamespaceMembership;
    let mut visit = sample_visit(vec![FilePath::from("a.py".to_owned())]);
    visit.wanted = vec![relation];
    visit.connections.push(LanguageConnection::new(
        LanguageName::from("py-like".to_owned()),
        LanguageBuild::from("0.1.0".to_owned()),
        DummyWalkEngine,
        PerFileNamespaceAndWholeAnalyzedProject,
    ));
    let mut buffers = ryo_operators::FileBuffers::from(
        Store::default().worker(WorkerShare(Count::from(1_usize))),
    );
    let prep = buffers
        .writes()
        .prepare(&catalog_shape(&CatalogService, relation));
    let mut fills = [buffers.writes().write_filled(&prep)];
    let mut result = ProjectFileRead::default();
    let mut words = ryo_symbols::factory::new(kit.clone()).layer(&FrozenDictionary::default());
    let request = VisitReadRequest {
        file: FileId::from(7_u32),
        path: SourcePath::from("a.py"),
        observe: &EmptyObs(ProjectSearchScope::Undeclared),
        notes: &Bytes::default(),
        language: FileLanguage::Claimed(LanguageNumber::from(0_u32)),
        visit_rels: &[relation],
        visit_indices: &[Count::from(0_usize)],
    };
    let rows = pop
        .read_visit_tables(&visit, &request, &mut words, &mut fills, &mut result)
        .expect("read namespace reports");
    assert_eq!(rows, Count::from(0_usize));
    assert_eq!(result.partial.len(), 1);
    assert_eq!(result.partial[0].cause.as_ref(), "incomplete namespace");

    let snapshot = kit.snapshot().expect("visit recorded");
    let points = &snapshot.threads[&std::thread::current().id()].points;
    assert_eq!(points["relations.form.project"].calls, 1);
    assert_eq!(points["relations.row_writer.partial"].calls, 1);
}
