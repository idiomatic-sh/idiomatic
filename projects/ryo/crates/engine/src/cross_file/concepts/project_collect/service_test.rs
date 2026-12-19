//! Unit tests for observation sorting/deduplication, packed slice writing, closed project
//! population collection, caching, receipt refusal, and missing contribution handling.
use super::interface::CollectSessionServicePort as _;
use super::interface::ProjectCollectServicePort;
use super::types::{
    CacheEntry, ClosedCollectRequest, ObservedBatch, ReceiptCheck, RetainedPopulation,
};
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::constants::CLOSED_POPULATION_LIMIT;
use crate::cross_file::types::ClosedPopulations;
use crate::cross_file::types::{
    ClosedPopulationKey, CollectedPopulation, InventoryInputsDigest, LanguageNotes, OwnedAuthority,
};
use crate::cross_file::types::{ProjectAuthority, ProjectInputs, ProjectRoot, RequestFile};
use crate::missing::interface::MissingServicePort;
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::service_test::{DummyWalkEngine, PanicOnPerFileProjectEngine};
use crate::scan::types::FileBytes;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::author::concepts::symbol_table::types::Symbols;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::EntryObservation;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectEntries;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::author::types::SourcePath;
use ryo_language::author::types::ToolMessage;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_language::connection::concepts::language_port::errors::LanguageError;
use ryo_language::connection::concepts::language_port::interface::LanguagePortServicePort as LanguagePort;
use ryo_language::connection::concepts::language_port::types::LanguageNumber;
use ryo_language::connection::concepts::language_port::types::ManifestReading;
use ryo_language::connection::concepts::language_port::types::ProjectAnswer;
use ryo_language::connection::concepts::language_port::types::ProjectToRead;
use ryo_language::connection::concepts::manifest::types::Refused;
use ryo_language::connection::concepts::project_rows::types::ProjectFileRows;
use ryo_language::connection::concepts::vocabulary::types::LinkedNames;
use ryo_language::connection::concepts::vocabulary::types::UnknownReasons;
use ryo_language::connection::types::LanguageConnection;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::KindVocabularies;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::table::types::Count;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use std::collections::BTreeMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

type TestStore = Store;

struct RecordingObserver {
    calls: Mutex<Vec<Vec<FilePath>>>,
    scope: ProjectSearchScope,
}

impl FileProject for RecordingObserver {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        ObservedEntryState::File
    }

    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        self.calls
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(paths.to_vec());
        ObservedEntries::from(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state: ObservedEntryState::File,
                })
                .collect::<Vec<_>>(),
        )
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

#[test]
fn observe_sorted_entries_sorts_dedups_and_verifies_receipt() {
    let obs = RecordingObserver {
        calls: Mutex::new(Vec::new()),
        scope: ProjectSearchScope::Undeclared,
    };
    let mut entries = ProjectEntries(vec![
        FilePath::from("b.txt".to_owned()),
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ]);
    let observed = ObservedBatch::from((&obs, &mut entries)).0;
    let calls = obs.calls.lock().unwrap_or_else(PoisonError::into_inner);
    assert_eq!(calls.len(), 1_usize);
    assert_eq!(
        calls[0],
        vec![
            FilePath::from("a.txt".to_owned()),
            FilePath::from("b.txt".to_owned()),
        ]
    );
    assert_eq!(
        ReceiptCheck::from((&observed, observed.as_ref())),
        ReceiptCheck::Matches
    );
    assert_eq!(
        ReceiptCheck::from((&observed, &[][..])),
        ReceiptCheck::Mismatched
    );
}

struct MockLang {
    calls: AtomicUsize,
    bad_receipt: bool,
}

impl LanguagePort for MockLang {
    type Instruments = Off;
    type Walk = DummyWalkEngine;
    type Project = PanicOnPerFileProjectEngine;
    fn connections(&self) -> &[LanguageConnection<Self::Walk, Self::Project>] {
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
        _rows: &mut ProjectFileRows,
    ) -> Result<ProjectAnswer, LanguageError> {
        let _prev = self.calls.fetch_add(1_usize, Ordering::SeqCst);
        let receipt = if self.bad_receipt {
            Vec::new()
        } else {
            project.observed_entries.as_ref().to_vec()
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

struct StubObserver {
    scope: ProjectSearchScope,
    missing_entries: AtomicBool,
}

impl StubObserver {
    fn new(scope: ProjectSearchScope) -> Self {
        Self {
            scope,
            missing_entries: AtomicBool::new(false),
        }
    }
}

impl FileProject for StubObserver {
    fn entry(&self, _path: &Path) -> ObservedEntryState {
        if self.missing_entries.load(Ordering::SeqCst) {
            ObservedEntryState::Missing
        } else {
            ObservedEntryState::File
        }
    }

    fn entries(&self, paths: &[FilePath]) -> ObservedEntries {
        let state = if self.missing_entries.load(Ordering::SeqCst) {
            ObservedEntryState::Missing
        } else {
            ObservedEntryState::File
        };
        ObservedEntries::from(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state,
                })
                .collect::<Vec<_>>(),
        )
    }

    fn search_scope(&self) -> &ProjectSearchScope {
        &self.scope
    }
}

struct StubMissing(Arc<AtomicUsize>);

impl MissingServicePort for StubMissing {
    fn missing_contribution(&self, _root: &RootPath, path: &FilePath) -> ToolMessage {
        let _prev = self.0.fetch_add(1_usize, Ordering::SeqCst);
        ToolMessage::from(format!("late open failed: {}", path.as_ref()))
    }
}

fn empty_joined() -> JoinedHandovers<TestStore> {
    JoinedHandovers {
        words: crate::cross_file::service_test::dictionaries(Off)
            .layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: FxHashMap::default(),
        frontiers: FxHashMap::default(),
        dispatched_requests: Vec::new(),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    }
}

#[test]
fn closed_population_caches_and_preserves_unread_vs_missing_contribution() {
    let lang = Arc::new(MockLang {
        calls: AtomicUsize::new(0_usize),
        bad_receipt: false,
    });
    let missing_calls = Arc::new(AtomicUsize::new(0_usize));
    let svc = super::factory::new(
        Arc::clone(&lang),
        StubMissing(Arc::clone(&missing_calls)),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        crate::cross_file::concepts::population::service_test::writing(Off),
        crate::scan::service_test::catalog(Off).form(),
    );
    let mut store = Store::default().worker(WorkerShare(Count::from(1_usize)));
    let root = RootPath::from("/repo".to_owned());
    let inventory = [
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = StubObserver::new(scope.clone());
    let inputs = ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check: ProjectRoot::Usable,
        inventory: &inventory,
        scope: &scope,
        given_inventory: &given,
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
    let mut retained = ClosedPopulations::default();
    let wanted = [Relation::PackageDependency];
    let req = ClosedCollectRequest {
        inputs: &inputs,
        inventory_files: &inv_files,
        joined: &joined,
        wanted: &wanted,
    };

    let pop = collect(&svc, &mut store, &obs, &req, &mut retained).expect("collected ok");
    // Second call with identical key reuses cached entry without calling language again.
    let _pop2 = collect(&svc, &mut store, &obs, &req, &mut retained).expect("cache hit ok");

    assert_eq!(lang.calls.load(Ordering::SeqCst), 1_usize);
    assert_eq!(missing_calls.load(Ordering::SeqCst), 1_usize);
    assert_eq!(pop.refused.len(), 2_usize);
    assert_eq!(pop.refused[0].reason.as_ref(), "permission denied");
    assert_eq!(pop.refused[1].reason.as_ref(), "late open failed: b.txt");
}

#[test]
fn mismatched_observation_receipt_refuses_and_is_not_cached() {
    let lang = Arc::new(MockLang {
        calls: AtomicUsize::new(0_usize),
        bad_receipt: true,
    });
    let svc = super::factory::new(
        lang,
        StubMissing(Arc::new(AtomicUsize::new(0_usize))),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        crate::cross_file::concepts::population::service_test::writing(Off),
        crate::scan::service_test::catalog(Off).form(),
    );
    check(&svc, ReceiptCheck::Mismatched);
    let valid = super::factory::new(
        Arc::new(MockLang {
            calls: AtomicUsize::new(0_usize),
            bad_receipt: false,
        }),
        StubMissing(Arc::new(AtomicUsize::new(0_usize))),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        crate::cross_file::concepts::population::service_test::writing(Off),
        crate::scan::service_test::catalog(Off).form(),
    );
    check(&valid, ReceiptCheck::Matches);
}

fn check(service: &impl ProjectCollectServicePort, receipt: ReceiptCheck) {
    let mut store = Store::default().worker(WorkerShare(Count::from(1_usize)));
    let root = RootPath::from("/repo".to_owned());
    let inventory = [FilePath::from("a.txt".to_owned())];
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = StubObserver::new(scope.clone());
    let inputs = ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check: ProjectRoot::Usable,
        inventory: &inventory,
        scope: &scope,
        given_inventory: &given,
    };
    let joined = empty_joined();
    let mut retained = ClosedPopulations::default();
    let wanted = [Relation::PackageDependency];
    let req = ClosedCollectRequest {
        inputs: &inputs,
        inventory_files: &[],
        joined: &joined,
        wanted: &wanted,
    };

    match receipt {
        ReceiptCheck::Matches => {
            let population =
                collect(service, &mut store, &obs, &req, &mut retained).expect("matching receipt");
            assert_eq!(population.observed.len(), 1_usize);
            assert_eq!(retained.len(), Count::from(1_usize));
        }
        ReceiptCheck::Mismatched => {
            assert_eq!(
                collect(service, &mut store, &obs, &req, &mut retained).expect_err("must refuse"),
                FileRefusal::Project(crate::scan::errors::ProjectRefusal::from(
                    "project observation receipt differs from its input".to_owned()
                ))
            );
            assert_eq!(retained.len(), Count::from(0_usize));
        }
    }
}

fn collect_once<O>(
    obs: &O,
    svc: &impl ProjectCollectServicePort,
    store: &mut TestStore,
    inputs: &ProjectInputs<'_>,
    inv_files: &[RequestFile<'_>],
    joined: &JoinedHandovers<TestStore>,
    retained: &mut ClosedPopulations<<TestStore as PackTables>::Packed>,
) -> Result<Arc<CollectedPopulation<<TestStore as PackTables>::Packed>>, FileRefusal>
where
    O: FileProject,
{
    let wanted = [Relation::PackageDependency];
    let req = ClosedCollectRequest {
        inputs,
        inventory_files: inv_files,
        joined,
        wanted: &wanted,
    };
    collect(svc, store, obs, &req, retained)
}

#[test]
fn changed_notes_root_check_and_stale_observations_miss_closed_cache() {
    let lang = Arc::new(MockLang {
        calls: AtomicUsize::new(0_usize),
        bad_receipt: false,
    });
    let svc = super::factory::new(
        Arc::clone(&lang),
        StubMissing(Arc::new(AtomicUsize::new(0_usize))),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
        crate::cross_file::concepts::population::service_test::writing(Off),
        crate::scan::service_test::catalog(Off).form(),
    );
    let mut store = Store::default().worker(WorkerShare(Count::from(1_usize)));
    let root = RootPath::from("/repo".to_owned());
    let inventory = [FilePath::from("a.txt".to_owned())];
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = StubObserver::new(scope.clone());
    let inv_files = [RequestFile::Read {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
        bytes: FileBytes::from(&b"hello"[..]),
    }];
    let mut retained = ClosedPopulations::default();
    let mut joined = empty_joined();
    let _prev = joined.notes.insert(
        FileId::from(0_u32),
        LanguageNotes {
            language: LanguageNumber::from(0_u32),
            bytes: Bytes::from(vec![1_u8]),
        },
    );
    let usable_inputs = ProjectInputs {
        root: &root,
        authority: ProjectAuthority::Given,
        root_check: ProjectRoot::Usable,
        inventory: &inventory,
        scope: &scope,
        given_inventory: &given,
    };
    let _k1 = collect_once(
        &obs,
        &svc,
        &mut store,
        &usable_inputs,
        &inv_files,
        &joined,
        &mut retained,
    )
    .expect("first ok");
    assert_eq!(lang.calls.load(Ordering::SeqCst), 1_usize);

    let _prev2 = joined.notes.insert(
        FileId::from(0_u32),
        LanguageNotes {
            language: LanguageNumber::from(0_u32),
            bytes: Bytes::from(vec![2_u8]),
        },
    );
    let _k2 = collect_once(
        &obs,
        &svc,
        &mut store,
        &usable_inputs,
        &inv_files,
        &joined,
        &mut retained,
    )
    .expect("changed notes ok");
    assert_eq!(lang.calls.load(Ordering::SeqCst), 2_usize);

    obs.missing_entries.store(true, Ordering::SeqCst);
    let _k3 = collect_once(
        &obs,
        &svc,
        &mut store,
        &usable_inputs,
        &inv_files,
        &joined,
        &mut retained,
    )
    .expect("stale evicted ok");
    assert_eq!(lang.calls.load(Ordering::SeqCst), 3_usize);

    let before_len = retained.len();
    let refused_inputs = ProjectInputs {
        root_check: ProjectRoot::Refused(ToolMessage::from("root missing".to_owned())),
        ..usable_inputs
    };
    let err = collect_once(
        &obs,
        &svc,
        &mut store,
        &refused_inputs,
        &inv_files,
        &joined,
        &mut retained,
    )
    .expect_err("refused root fails");
    assert!(matches!(err, FileRefusal::Project(msg) if msg.as_ref() == "root missing"));
    assert_eq!(retained.len(), before_len);
}

fn collect<T, O>(
    svc: &T,
    store: &mut TestStore,
    obs: &O,
    req: &ClosedCollectRequest<'_, TestStore>,
    retained: &mut ClosedPopulations<StorePacked>,
) -> Result<Arc<CollectedPopulation<StorePacked>>, FileRefusal>
where
    T: ProjectCollectServicePort,
    O: FileProject,
{
    T::Session::from((svc, (store, obs)))
        .ensure_closed_population(req, retained)
        .map(|active| active.0)
}
type StorePacked = <Store as PackTables>::Packed;

fn empty_collected() -> CollectedPopulation<StorePacked> {
    CollectedPopulation {
        tables: BTreeMap::new(),
        words: FrozenDictionary::default(),
        paths: Vec::new(),
        partials: Vec::new(),
        refused: Vec::new(),
        consulted: Vec::new(),
        observed: Vec::new(),
    }
}

#[test]
fn closed_populations_matches_full_key_and_evicts_beyond_limit() {
    let mut retained = ClosedPopulations::<StorePacked>::default();
    assert_eq!(retained.len(), Count::from(0_usize));
    let key_a = ClosedPopulationKey {
        root: RootPath::from("/repo".to_owned()),
        authority: OwnedAuthority::from(ProjectAuthority::Given),
        root_check: ProjectRoot::Usable,
        scope: ProjectSearchScope::Undeclared,
        given_inventory: GivenProjectInventory::default(),
        inventory: vec![FilePath::from("a.txt".to_owned())],
        wanted: vec![Relation::PackageDependency],
        inputs_digest: InventoryInputsDigest([1_u64, 2_u64]),
    };
    let key_b = ClosedPopulationKey {
        authority: OwnedAuthority::from(ProjectAuthority::Disk(Path::new("/repo"))),
        ..key_a.clone()
    };
    RetainedPopulation(&mut retained).extend(std::iter::once((
        key_a.clone(),
        Arc::new(empty_collected()),
    )));
    assert!(CacheEntry::from((&retained, &key_a)).0.is_some());
    assert!(CacheEntry::from((&retained, &key_b)).0.is_none());
    assert_eq!(retained.len(), Count::from(1_usize));

    // Fill to capacity and promote key_a via find_and_promote so key_a stays hot while cold entries evict.
    let mut keys = Vec::new();
    for idx in 1_u64..u64::try_from(CLOSED_POPULATION_LIMIT).unwrap_or(u64::MAX) {
        let key = ClosedPopulationKey {
            inputs_digest: InventoryInputsDigest([idx + 10_u64, idx]),
            ..key_a.clone()
        };
        RetainedPopulation(&mut retained)
            .extend(std::iter::once((key.clone(), Arc::new(empty_collected()))));
        keys.push(key);
    }
    assert_eq!(retained.len(), Count::from(CLOSED_POPULATION_LIMIT));
    assert!(CacheEntry::from((&mut retained, &key_a)).0.is_some());

    // Inserting one more key must evict the oldest cold entry (keys[0]), NOT the promoted key_a.
    let overflow_key = ClosedPopulationKey {
        inputs_digest: InventoryInputsDigest([999_u64, 999_u64]),
        ..key_a.clone()
    };
    RetainedPopulation(&mut retained).extend(std::iter::once((
        overflow_key.clone(),
        Arc::new(empty_collected()),
    )));
    assert_eq!(retained.len(), Count::from(CLOSED_POPULATION_LIMIT));
    assert!(
        CacheEntry::from((&retained, &key_a)).0.is_some(),
        "LRU-promoted hot entry must survive eviction"
    );
    assert!(
        CacheEntry::from((&retained, &keys[0])).0.is_none(),
        "least recently used cold entry must be evicted first"
    );
    assert!(CacheEntry::from((&retained, &overflow_key)).0.is_some());

    // Exceeding CLOSED_POPULATION_LIMIT by a full window evicts key_a cleanly.
    for idx in
        1000_u64..1000_u64 + u64::try_from(CLOSED_POPULATION_LIMIT + 3_usize).unwrap_or(u64::MAX)
    {
        let key = ClosedPopulationKey {
            inputs_digest: InventoryInputsDigest([idx + 10_u64, idx]),
            ..key_a.clone()
        };
        RetainedPopulation(&mut retained)
            .extend(std::iter::once((key, Arc::new(empty_collected()))));
    }
    assert_eq!(retained.len(), Count::from(CLOSED_POPULATION_LIMIT));
    assert!(CacheEntry::from((&retained, &key_a)).0.is_none());
}
