//! Unit tests for closed project population collection, caching, receipt refusal, and missing
//! contribution handling.

use super::service::ensure_closed_population;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::concepts::missing::interface::MissingContribution;
use crate::cross_file::concepts::population::types::ClosedPopulations;
use crate::cross_file::types::{ProjectAuthority, ProjectInputs, ProjectRoot, RequestFile};
use crate::scan::errors::FileRefusal;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    EntryObservation, FilePath, FileProject, GivenProjectInventory, LanguageConnection,
    LanguageError, LanguagePort, LinkedNames, ManifestReading, ObservedEntries, ObservedEntryState,
    ProjectAnswer, ProjectEntries, ProjectSearchScope, ProjectToRead, Refused, RootPath,
    SourcePath, Symbols, ToolMessage, UnknownReasons,
};
use ryo_relations::{CatalogService, FileId, KindVocabularies, Relation, RowWriter};
use ryo_store::{ColumnPoolService, Store, Stores};
use ryo_symbols::FrozenDictionary;
use ryo_table::{Count, StoreFactory as _, WorkerShare};
use std::path::Path;
use std::sync::atomic::{AtomicUsize, Ordering};

type TestStore = Store<ColumnPoolService<Off>, Off>;

struct MockLang {
    calls: AtomicUsize,
    bad_receipt: bool,
}

impl LanguagePort for MockLang {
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
        project: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _rows: &mut dyn RowWriter,
    ) -> Result<ProjectAnswer, LanguageError> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let receipt = if self.bad_receipt {
            Vec::new()
        } else {
            project.observed_entries.as_slice().to_vec()
        };
        Ok(ProjectAnswer {
            refused: Vec::new(),
            unlisted: Vec::new(),
            consulted: Vec::new(),
            observed_entries: receipt,
        })
    }

    fn project_entries(&self, _project: &ProjectToRead<'_>) -> ProjectEntries {
        ProjectEntries(vec![FilePath::from("cfg.txt".to_owned())])
    }

    fn reads_manifest(&self, _path: &FilePath) -> ManifestReading {
        ManifestReading::NotRead
    }

    fn unknown_reasons(&self) -> UnknownReasons {
        UnknownReasons(Vec::new())
    }
}

struct StubObserver(ProjectSearchScope);

impl FileProject for StubObserver {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::File
    }

    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        ObservedEntries::new(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: ObservedEntryState::File,
                })
                .collect(),
        )
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.0
    }
}

struct StubMissing(AtomicUsize);

impl MissingContribution for StubMissing {
    fn missing_contribution(&self, _root: &RootPath, path: &FilePath) -> ToolMessage {
        let _prev = self.0.fetch_add(1_usize, Ordering::SeqCst);
        ToolMessage::from(format!("late open failed: {}", path.as_ref()))
    }
}

fn empty_joined() -> JoinedHandovers<TestStore> {
    JoinedHandovers {
        words: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: FxHashMap::default(),
        frontiers: FxHashMap::default(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    }
}

#[test]
fn closed_population_caches_and_preserves_unread_vs_missing_contribution() {
    let lang = MockLang {
        calls: AtomicUsize::new(0_usize),
        bad_receipt: false,
    };
    let mut store =
        Stores::new(ColumnPoolService::new(Off), Off).worker(WorkerShare(Count::from(1_usize)));
    let missing = StubMissing(AtomicUsize::new(0_usize));
    let root = RootPath::from("/repo".to_owned());
    let inventory = [
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = StubObserver(scope.clone());
    let inputs = ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check: ProjectRoot::Usable,
        inventory: &inventory,
        scope: &scope,
        given_inventory: &given,
        observe: &obs,
    };
    let inv_files = [
        RequestFile::Unread {
            file: FileId::from(0_u32),
            refused: Refused {
                path: FilePath::from("a.txt".to_owned()),
                reason: ToolMessage::from("permission denied".to_owned()),
            },
        },
        RequestFile::Absent {
            file: FileId::from(1_u32),
            path: SourcePath::from("b.txt"),
        },
    ];
    let joined = empty_joined();
    let mut retained = ClosedPopulations::new();
    let wanted = [Relation::PackageDependency];

    let key = ensure_closed_population(
        &lang,
        &mut store,
        &CatalogService,
        &missing,
        &inputs,
        &inv_files,
        &joined,
        &wanted,
        &mut retained,
        &Off,
    );
    // Second call with identical key reuses cached entry without calling language again.
    let _key2 = ensure_closed_population(
        &lang,
        &mut store,
        &CatalogService,
        &missing,
        &inputs,
        &inv_files,
        &joined,
        &wanted,
        &mut retained,
        &Off,
    );

    assert_eq!(lang.calls.load(Ordering::SeqCst), 1_usize);
    assert_eq!(missing.0.load(Ordering::SeqCst), 1_usize);
    let pop = retained
        .find(&key)
        .expect("entry present")
        .as_ref()
        .expect("collected ok");
    assert_eq!(pop.refused.len(), 2_usize);
    assert_eq!(pop.refused[0].reason.as_ref(), "permission denied");
    assert_eq!(pop.refused[1].reason.as_ref(), "late open failed: b.txt");
}

#[test]
fn mismatched_observation_receipt_refuses_collection() {
    let lang = MockLang {
        calls: AtomicUsize::new(0_usize),
        bad_receipt: true,
    };
    let mut store =
        Stores::new(ColumnPoolService::new(Off), Off).worker(WorkerShare(Count::from(1_usize)));
    let missing = StubMissing(AtomicUsize::new(0_usize));
    let root = RootPath::from("/repo".to_owned());
    let inventory = [FilePath::from("a.txt".to_owned())];
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = StubObserver(scope.clone());
    let inputs = ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check: ProjectRoot::Usable,
        inventory: &inventory,
        scope: &scope,
        given_inventory: &given,
        observe: &obs,
    };
    let joined = empty_joined();
    let mut retained = ClosedPopulations::new();

    let key = ensure_closed_population(
        &lang,
        &mut store,
        &CatalogService,
        &missing,
        &inputs,
        &[],
        &joined,
        &[Relation::PackageDependency],
        &mut retained,
        &Off,
    );
    let err = retained
        .find(&key)
        .expect("entry present")
        .as_ref()
        .err()
        .expect("must refuse");
    assert!(
        matches!(err, FileRefusal::Project(msg) if msg.as_ref() == "project observation receipt differs from its input")
    );
}
