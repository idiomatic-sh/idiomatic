//! Unit tests for observation sorting/deduplication, packed slice writing, closed project
//! population collection, caching, receipt refusal, and missing contribution handling.
use super::interface::ProjectCollectServicePort;
use super::service;
use super::service::{SymbolInterner, receipt_matches};
use super::types::{ClosedCollectRequest, ReceiptCheck};
use crate::cross_file::concepts::joined::types::{JoinedHandovers, LanguageNotes};
use crate::cross_file::concepts::population::types::CollectedPopulation;
use crate::cross_file::types::ClosedPopulations;
use crate::cross_file::types::{ProjectAuthority, ProjectInputs, ProjectRoot, RequestFile};
use crate::missing::interface::MissingServicePort;
use crate::scan::errors::FileRefusal;
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::FileBytes;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::SymbolTableService;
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
use ryo_operators::run::types::FileBuffers;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_relations::CatalogService;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::KindVocabularies;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::interface::LookupServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextBytes, TextId};
use ryo_table::fill_writer::interface::FillWriterServicePort;
use ryo_table::pack_tables::interface::PackTablesServicePort as PackTables;
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{
    CellKind, CellWord, ColumnName, Count, RowCount, RowNumber, ShapeColumn,
};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, RwLock};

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
    let observed = service::observe_sorted_entries(&obs, &mut entries);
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
        receipt_matches(&observed, observed.as_slice()),
        ReceiptCheck::Matches
    );
    assert_eq!(receipt_matches(&observed, &[]), ReceiptCheck::Mismatched);
}

#[test]
fn write_packed_slice_replaces_file_and_interns_symbols() {
    let factory = Store::default();
    let mut store = factory.worker(WorkerShare(Count::from(1_usize)));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("name".to_owned()),
            kind: CellKind::Symbol,
        },
    ]);
    let src_dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut src_dict = src_dict_service.layer(&FrozenDictionary::default());
    let sym = src_dict_service.intern(&mut src_dict, TextBytes::from(&b"pkg"[..]));
    let frozen = src_dict_service.freeze(src_dict);

    let prep = store.prepare(&shape);
    let mut writer = store.write(&prep, RowCount::from(1_usize));
    writer.row(&[
        CellWord::from(0_u64),
        CellWord::from(u64::from(u32::from(sym))),
    ]);
    let table = writer.finish();
    let packed = service::pack_whole_table(&mut store, &table, Count::from(2_usize)).expect("pack");

    let mut buffers = FileBuffers::from(factory.worker(WorkerShare(Count::from(1_usize))));
    let buf_prep = buffers.writes().prepare(&shape);
    let mut filler = buffers.writes().write_filled(&buf_prep);
    let dst_dict_service = crate::cross_file::service_test::dictionaries(Off);
    let mut dst_dict = dst_dict_service.layer(&FrozenDictionary::default());
    let rows = SymbolInterner::new(Arc::new(SymbolTableService), dst_dict_service.clone())
        .write_packed_slice(
            Some(&packed),
            &[CellKind::File, CellKind::Symbol],
            &frozen,
            FileId::from(9_u32),
            &mut dst_dict,
            &mut filler,
        );
    assert_eq!(rows, Count::from(1_usize));
    let validated = FillWriterServicePort::filled(filler).expect("filled");
    let out_table = buffers.as_ref().bound(&validated);
    let reader = buffers.as_ref().read(&out_table);
    assert_eq!(
        reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32)),
        CellWord::from(9_u64)
    );
    let sym_cell = reader.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32));
    let mapped = TextId::from(u32::try_from(u64::from(sym_cell)).unwrap_or(u32::MAX));
    assert_eq!(
        <&[u8]>::from(dst_dict_service.text(&dst_dict, mapped)),
        b"pkg"
    );
}

struct MockLang {
    calls: AtomicUsize,
    bad_receipt: bool,
}

impl LanguagePort for MockLang {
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
        project: &ProjectToRead<'_>,
        _symbols: &mut Symbols,
        _rows: &mut ProjectFileRows,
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
        ObservedEntries::new(
            paths
                .iter()
                .map(|path| EntryObservation {
                    path: path.clone(),
                    state,
                })
                .collect(),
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
        blocks: RwLock::new(FxHashMap::default()),
        frontiers: RwLock::new(FxHashMap::default()),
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
        Arc::new(CatalogService),
        Arc::new(SymbolTableService),
        StubMissing(Arc::clone(&missing_calls)),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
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
    let req = ClosedCollectRequest {
        inputs: &inputs,
        inventory_files: &inv_files,
        joined: &joined,
        wanted: &wanted,
    };

    let pop = svc
        .ensure_closed_population(&mut store, &req, &mut retained)
        .expect("collected ok");
    // Second call with identical key reuses cached entry without calling language again.
    let _pop2 = svc
        .ensure_closed_population(&mut store, &req, &mut retained)
        .expect("cache hit ok");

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
        Arc::new(CatalogService),
        Arc::new(SymbolTableService),
        StubMissing(Arc::new(AtomicUsize::new(0_usize))),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
    );
    check(&svc, ReceiptCheck::Mismatched);
    let valid = super::factory::new(
        Arc::new(MockLang {
            calls: AtomicUsize::new(0_usize),
            bad_receipt: false,
        }),
        Arc::new(CatalogService),
        Arc::new(SymbolTableService),
        StubMissing(Arc::new(AtomicUsize::new(0_usize))),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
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
        observe: &obs,
    };
    let joined = empty_joined();
    let mut retained = ClosedPopulations::new();
    let wanted = [Relation::PackageDependency];
    let req = ClosedCollectRequest {
        inputs: &inputs,
        inventory_files: &[],
        joined: &joined,
        wanted: &wanted,
    };

    match receipt {
        ReceiptCheck::Matches => {
            let population = service
                .ensure_closed_population(&mut store, &req, &mut retained)
                .expect("matching receipt");
            assert_eq!(population.observed.len(), 1_usize);
            assert_eq!(retained.len(), Count::from(1_usize));
        }
        ReceiptCheck::Mismatched => {
            assert_eq!(
                service
                    .ensure_closed_population(&mut store, &req, &mut retained)
                    .expect_err("must refuse"),
                FileRefusal::Project(crate::scan::errors::ProjectRefusal::from(
                    "project observation receipt differs from its input".to_owned()
                ))
            );
            assert_eq!(retained.len(), Count::from(0_usize));
        }
    }
}

fn collect_once<O>(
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
    svc.ensure_closed_population(store, &req, retained)
}

#[test]
fn changed_notes_root_check_and_stale_observations_miss_closed_cache() {
    let lang = Arc::new(MockLang {
        calls: AtomicUsize::new(0_usize),
        bad_receipt: false,
    });
    let svc = super::factory::new(
        Arc::clone(&lang),
        Arc::new(CatalogService),
        Arc::new(SymbolTableService),
        StubMissing(Arc::new(AtomicUsize::new(0_usize))),
        Off,
        crate::cross_file::service_test::dictionaries(Off),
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
    let mut retained = ClosedPopulations::new();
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
        observe: &obs,
    };
    let _k1 = collect_once(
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
