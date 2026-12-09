//! Unit tests for `build_project_population` and `ProjectTables` witness and `reads_in_visit`.

use super::service::build_project_population;
use crate::cross_file::types::{ProjectAuthority, ProjectInputs, ProjectReach, ProjectRoot};
use crate::scan::concepts::crossing_origins::interface::ProjectTables as _;
use crate::scan::concepts::crossing_origins::types::WitnessAvailability;
use crate::scan::concepts::file_relations::schema::catalog_shape;
use instrumentation::Off;
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, LanguageConnection, LanguageError, LanguagePort,
    LinkedNames, ManifestReading, NoteRequest, ObservedEntries, ObservedEntryState, ProjectAnswer,
    ProjectEntries, ProjectSearchScope, ProjectToRead, RootPath, SourcePath, Symbols, ToolMessage,
    UnknownReasons,
};
use ryo_operators::RuleOrdinal;
use ryo_programs::load::service::programs;
use ryo_relations::{
    CatalogService, DescriptionService, FileId, KindVocabularies, Relation, RowWriter,
};
use ryo_store::{ColumnPoolService, Stores};
use ryo_symbols::FrozenDictionary;
use ryo_table::{Count, WorkerShare};
use std::path::Path;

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
    let factory = Stores::new(ColumnPoolService::new(Off), Off);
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
    let pop = build_project_population(
        &EmptyLang,
        &factory,
        &CatalogService,
        &DescriptionService,
        &progs,
        &[],
        &inputs,
        Off,
    );
    assert_eq!(pop.reads_in_visit(), NoteRequest::Unwanted);
    assert_eq!(
        pop.per_file(RuleOrdinal::from(0_u32)),
        ProjectReach::WholeProject
    );
    let mut buffers =
        ryo_operators::run::service::open(&factory, WorkerShare(Count::from(1_usize)));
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
