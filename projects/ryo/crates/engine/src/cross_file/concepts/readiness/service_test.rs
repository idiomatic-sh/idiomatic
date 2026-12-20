//! Unit tests for `ReadinessService`, path admission checks, and Decision 22 span placement.
use super::interface::{
    CandidateServicePort as _, ReadinessCheckServicePort as _, ReadinessServicePort,
};
use super::types::{CutPresence, LocateCache, ReadinessRequest, ReadinessVerdict};
use crate::completeness::types::{IncompleteRead, IncompleteScope};
use crate::cross_file::concepts::framing::types::FileSource;
use crate::cross_file::concepts::joined::types::{
    BlockKey, FrontierSlotKey, JoinedHandovers, ShardPaths,
};
use crate::cross_file::concepts::last_reader::interface::LastReaderServicePort;
use crate::cross_file::concepts::last_reader::types::ReaderTracker;
use crate::cross_file::constants::{MSG_ABSENT_FILE, MSG_WITHHELD_SKIPPED};
use crate::cross_file::schema::CrossFileCount;
use crate::cross_file::types::{CrossFilePoint, OwnedCutFrontier, PartialPlace, RequestFile};
use crate::scan::types::BindingPlace;
use crate::source_read::interface::SourceReadServicePort;
use crate::source_read::types::ProjectSource;
use ryo_programs::load::types::ProgramParts;

use crate::cross_file::concepts::framing::types::CarriedNodeSet;
use crate::cross_file::concepts::framing::types::FileSourceMap;
use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{FileBytes, RequestPlace};
use instrumentation::{CountAmount, Instruments, MeasurementCount, Off, OutcomeName, PointName};
use rustc_hash::FxHashMap;
use ryo_language::author::types::Bytes;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::SourcePath;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::prepare::types::StepScope;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_programs::bind::types::BoundEmit;
use ryo_programs::load::types::Admission;
use ryo_programs::load::types::AdmittedRule;
use ryo_programs::load::types::HostFiles;
use ryo_programs::load::types::HostSlicing;
use ryo_programs::load::types::InventoryNeed;
use ryo_programs::load::types::LayoutUse;
use ryo_programs::load::types::LoadEntry;
use ryo_programs::load::types::Programs;
use ryo_programs::load::types::RuleCoverage;
use ryo_relations::catalog::interface::CatalogServicePort as _;
use ryo_relations::catalog::schema::FilesystemFile;
use ryo_relations::cells::interface::RelationsItem as _;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, RowCount, ShapeColumn};
use ryo_table::table_write::interface::TableWriteServicePort as _;
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_tree::locate::types::{Line, LineColumn};
use ryo_tree::trees::interface::TreesServicePort as _;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, RwLock};

type TestStore = Store;

#[derive(Clone, Default)]
struct LocationRows(Arc<RwLock<Vec<MeasurementCount>>>);

impl LocationRows {
    fn assert_counts(&self, expected: &[u64]) {
        let counts = self.0.read().expect("location counts");
        assert_eq!(counts.len(), expected.len());
        for (count, rows) in counts.iter().zip(expected) {
            assert_eq!(count.name, CrossFileCount::RowsIn.into());
            assert_eq!(count.value, CountAmount::from(*rows));
        }
    }
}

impl Instruments for LocationRows {
    type Start = PointName;

    fn enter(&self, point: PointName) -> Self::Start {
        point
    }
    fn leave(&self, start: Self::Start, counts: &[MeasurementCount]) {
        if start == CrossFilePoint::Locate.into() {
            assert_eq!(counts.len(), 1);
            self.0
                .write()
                .expect("location counts")
                .extend_from_slice(counts);
        }
    }
    fn outcome(&self, _: PointName, _: OutcomeName) {}
}

struct LazyReadObserver {
    reads: AtomicUsize,
}

impl LazyReadObserver {
    fn new() -> Self {
        Self {
            reads: AtomicUsize::new(0_usize),
        }
    }
}

impl SourceReadServicePort for LazyReadObserver {
    fn read_bytes(&self, path: SourcePath<'_>) -> ProjectSource {
        let _prev = self.reads.fetch_add(1_usize, Ordering::SeqCst);
        if path.as_ref() == "lazy.py" {
            ProjectSource::Bytes(Bytes::from(b"ab\ncd".to_vec()))
        } else {
            ProjectSource::Unavailable
        }
    }
}

#[cfg(test)]
mod admission;

#[test]
fn locate_emit_candidates_rejects_reversed_span_and_falls_back_to_second_key() {
    let kit = LocationRows::default();
    check_location(
        &super::factory::new(
            Arc::new(crate::scan::service_test::catalog(Off)),
            Arc::new(crate::scan::service_test::test_catalog()),
            kit.clone(),
        ),
        &kit,
    );
}
fn check_location<R>(service: &R, kit: &LocationRows)
where
    R: ReadinessServicePort,
{
    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("s1".to_owned()),
            kind: CellKind::Span,
        },
        ShapeColumn {
            name: ColumnName::from("s2".to_owned()),
            kind: CellKind::Span,
        },
    ]);
    let prep = buffers.writes().prepare(&shape);

    let emit = BoundEmit {
        node: PlanNodeId::from(0_u32),
        subject: ColumnNumber::from(0_u32),
        key: Box::from([ColumnNumber::from(1_u32), ColumnNumber::from(2_u32)]),
    };

    let mut sources_map = FileSourceMap::default();
    let _prev_0 = sources_map.0.insert(
        FileId::from(0_u32),
        FileSource::Resident(FileBytes::from(&b"ab\ncd"[..])),
    );
    let _prev_1 = sources_map.0.insert(
        FileId::from(1_u32),
        FileSource::OnDisk(SourcePath::from("lazy.py")),
    );
    let _prev_2 = sources_map.0.insert(
        FileId::from(2_u32),
        FileSource::OnDisk(SourcePath::from("untouched.py")),
    );
    let observer = LazyReadObserver::new();
    let mut cache = LocateCache::new(
        crate::scan::service_test::fake_store::trees(Off).locate(),
        kit.clone(),
    );

    // Reversed span (start=4, end=2) is rejected.
    let mut w_rev = buffers.writes().write(&prep, RowCount::from(1_usize));
    w_rev.row(&[
        CellWord::from(0_u64),
        CellWord::from((4_u64 << 32_u32) | 2_u64),
        CellWord::from(1_u64),
    ]);
    let t_rev = w_rev.finish();
    let rev_err = R::Candidates::<'_, TestStore, _, _, _>::from((
        service,
        (buffers.as_ref(), &observer),
        &mut cache,
    ))
    .locate_emit_candidates(&t_rev, &shape, &emit, &sources_map)
    .err();
    assert!(matches!(rev_err, Some(FileRefusal::Answer(_))));

    // First key span ends beyond bytes (end=100), falls back to second key span at offset 3 (line 2, col 1).
    let mut w_fb = buffers.writes().write(&prep, RowCount::from(1_usize));
    w_fb.row(&[
        CellWord::from(0_u64),
        CellWord::from(100_u64),
        CellWord::from((3_u64 << 32_u32) | 5_u64),
    ]);
    let t_fb = w_fb.finish();
    let places = R::Candidates::<'_, TestStore, _, _, _>::from((
        service,
        (buffers.as_ref(), &observer),
        &mut cache,
    ))
    .locate_emit_candidates(&t_fb, &shape, &emit, &sources_map)
    .expect("locates");
    assert_eq!(places.0.len(), 1_usize);
    assert_eq!(places.0[0].line, Line::from(2_u32));
    assert_eq!(places.0[0].column, LineColumn::from(1_u32));
    assert_eq!(observer.reads.load(Ordering::SeqCst), 0_usize);

    // A rejected candidate closes its clock with zero rows before the successful retry.
    kit.assert_counts(&[0, 1]);

    // OnDisk file is read lazily once and cached across multiple rows; untouched OnDisk files are never read.
    let mut w_lazy = buffers.writes().write(&prep, RowCount::from(2_usize));
    w_lazy.row(&[
        CellWord::from(1_u64),
        CellWord::from((3_u64 << 32_u32) | 5_u64),
        CellWord::from(0_u64),
    ]);
    w_lazy.row(&[
        CellWord::from(1_u64),
        CellWord::from(2_u64),
        CellWord::from(0_u64),
    ]);
    let t_lazy = w_lazy.finish();
    let lazy_places = R::Candidates::<'_, TestStore, _, _, _>::from((
        service,
        (buffers.as_ref(), &observer),
        &mut cache,
    ))
    .locate_emit_candidates(&t_lazy, &shape, &emit, &sources_map)
    .expect("locates on-disk lazily");
    assert_eq!(lazy_places.0.len(), 2_usize);
    assert_eq!(lazy_places.0[0].line, Line::from(2_u32));
    assert_eq!(lazy_places.0[0].column, LineColumn::from(1_u32));
    assert_eq!(lazy_places.0[1].line, Line::from(1_u32));
    assert_eq!(lazy_places.0[1].column, LineColumn::from(1_u32));
    assert_eq!(observer.reads.load(Ordering::SeqCst), 1_usize);
}

fn dummy_programs(rule: RuleOrdinal) -> Programs {
    let entry = LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan: PreparedProgram::default(),
            bases: Box::new([]),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Needed,
                layout: LayoutUse::Unproved,
            },
            coverage: Vec::new(),
        }),
    };
    Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: Vec::new(),
        rules: vec![entry],
    })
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

fn open_retention<'a, R>(
    service: &'a R,
    joined: &mut JoinedHandovers<TestStore>,
) -> R::Retention<'a, TestStore>
where
    R: LastReaderServicePort,
{
    let blocks: FxHashMap<BlockKey, _> = std::mem::take(&mut joined.blocks);
    let frontiers: FxHashMap<FrontierSlotKey, _> = std::mem::take(&mut joined.frontiers);
    R::Retention::from((service, ReaderTracker::default(), blocks, frontiers))
}

#[test]
fn withheld_empty_listed_and_syntax_rejected_and_absent_file_cases() {
    let svc = super::factory::new(
        Arc::new(crate::scan::service_test::catalog(Off)),
        Arc::new(crate::scan::service_test::test_catalog()),
        Off,
    );
    check(&svc);
}
fn check<V>(svc: &V)
where
    V: ReadinessServicePort,
{
    let (plan, input, root) = crate::cross_file::service_test::ordered_plan();
    let mut carried = CarriedNodeSet::default();
    let missing = [IncompleteRead {
        input,
        scope: IncompleteScope::Repository,
    }];
    assert_eq!(svc.validate_closed_plan(&plan, root, &carried, &[]), Ok(()));
    assert_eq!(
        svc.validate_closed_plan(&plan, root, &carried, &missing),
        Err(FileRefusal::Project(ProjectRefusal::from(
            "project scope is unverified for order".to_owned()
        )))
    );
    assert!(carried.0.insert(root));
    assert_eq!(
        svc.validate_closed_plan(&plan, root, &carried, &missing),
        Ok(())
    );
    let rule = RuleOrdinal::from(0_u32);
    let progs = dummy_programs(rule);
    let fs_name: &str = crate::scan::service_test::catalog(Off)
        .name(FilesystemFile::RELATION)
        .into();
    let cov = RuleCoverage {
        emit: StepScope::CrossFile,
        frontiers: Box::new([]),
        reads: Box::from([RelationName::from(fs_name.to_owned())]),
        negative_file: Box::new([]),
        negative_project: Box::new([]),
    };
    let inv = [
        FilePath::from("a.txt".to_owned()),
        FilePath::from("b.txt".to_owned()),
    ];
    let last_reader = crate::cross_file::concepts::last_reader::factory::new(Off);
    assert_readiness_cases(svc, rule, &progs, &cov, &inv, &last_reader);
}

fn assert_readiness_cases<V>(
    svc: &V,
    rule: RuleOrdinal,
    progs: &Programs,
    cov: &RuleCoverage,
    inv: &[FilePath],
    last_reader: &impl LastReaderServicePort,
) where
    V: ReadinessServicePort,
{
    let no_frontiers = empty_joined();
    let empty_retention = open_retention(last_reader, &mut empty_joined());
    let request = |cut_presence, files, joined| ReadinessRequest {
        programs: progs,
        rule,
        coverage: cov,
        binding: BindingPlace(Count::from(0_usize)),
        request: RequestPlace::from(0_u32),
        files,
        inventory: inv,
        cut_presence,
        population: None,
        joined,
    };
    // 1. Empty listed files over nonempty inventory with frontier -> Withheld, empty skipped, 2 partials.
    let mut paths_no_frontiers = ShardPaths::borrowing(&no_frontiers.paths, &no_frontiers.path_ids);
    let v1 = V::Check::from((svc, &empty_retention))
        .prepare_request_readiness(
            &request(CutPresence::Split, &[], &no_frontiers),
            &mut paths_no_frontiers,
        )
        .expect("ok");
    assert_withheld(v1, &[], 2_usize);

    // 2. All listed files syntax-rejected -> Withheld with sorted skipped + diagnostics.
    let mut joined = empty_joined();
    joined.extend([(
        FrontierSlotKey {
            file: FileId::from(0_u32),
            binding: BindingPlace(Count::from(0_usize)),
            request: RequestPlace::from(0_u32),
        },
        Arc::new(OwnedCutFrontier::SyntaxRejected),
    )]);
    let joined_retention = open_retention(last_reader, &mut joined);
    let files = [RequestFile::Absent {
        file: FileId::from(0_u32),
        path: SourcePath::from("a.txt"),
    }];
    let mut paths_joined = ShardPaths::borrowing(&joined.paths, &joined.path_ids);
    let v2 = V::Check::from((svc, &joined_retention))
        .prepare_request_readiness(
            &request(CutPresence::Split, &files, &joined),
            &mut paths_joined,
        )
        .expect("ok");
    assert_withheld(v2, &[FilePath::from("a.txt".to_owned())], 1_usize);

    // 3. Uncut rule reading filesystem.file adds absent-file partial once.
    let v3 = V::Check::from((svc, &joined_retention))
        .prepare_request_readiness(
            &request(CutPresence::Uncut, &files, &joined),
            &mut paths_joined,
        )
        .expect("ok");
    match v3 {
        ReadinessVerdict::Ready { partial, .. } => {
            assert_eq!(partial.len(), 1_usize);
            assert_eq!(
                partial[0].at,
                PartialPlace::File(FilePath::from("a.txt".to_owned()))
            );
            assert_eq!(partial[0].read.cause.as_ref(), MSG_ABSENT_FILE);
        }
        ReadinessVerdict::Withheld { .. } => panic!("expected Ready"),
    }
    let mut refused = empty_joined();
    refused.extend([(
        FrontierSlotKey {
            file: FileId::from(0_u32),
            binding: BindingPlace(Count::from(0_usize)),
            request: RequestPlace::from(0_u32),
        },
        Arc::new(OwnedCutFrontier::Refused(FileRefusal::OverBudget)),
    )]);
    let refused_retention = open_retention(last_reader, &mut refused);
    let mut paths_refused = ShardPaths::borrowing(&refused.paths, &refused.path_ids);
    assert_eq!(
        V::Check::from((svc, &refused_retention))
            .prepare_request_readiness(
                &request(CutPresence::Split, &files, &refused),
                &mut paths_refused,
            )
            .unwrap_err(),
        FileRefusal::OverBudget
    );
}

#[test]
fn locate_cache_negatively_caches_unavailable_and_evicts_over_byte_budget() {
    check_eviction(&super::factory::new(
        Arc::new(crate::scan::service_test::catalog(Off)),
        Arc::new(crate::scan::service_test::test_catalog()),
        Off,
    ));
}
fn check_eviction<R>(service: &R)
where
    R: ReadinessServicePort,
{
    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("file".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("span".to_owned()),
            kind: CellKind::Span,
        },
    ]);
    let prep = buffers.writes().prepare(&shape);
    let mut writer = buffers.writes().write(&prep, RowCount::from(4_usize));
    let span_ok = CellWord::from((3_u64 << 32_u32) | 4_u64);
    // Two rows for missing file (FileId 1), then two distinct present files (FileId 2, FileId 3)
    // each 5 bytes long ("ab\ncd") against a 6-byte budget so FileId 3 evicts FileId 2.
    writer.row(&[CellWord::from(1_u64), span_ok]);
    writer.row(&[CellWord::from(1_u64), span_ok]);
    writer.row(&[CellWord::from(2_u64), span_ok]);
    writer.row(&[CellWord::from(3_u64), span_ok]);
    let tbl = writer.finish();

    let mut sources = FileSourceMap::default();
    let _prev_1 = sources.0.insert(
        FileId::from(1_u32),
        FileSource::OnDisk(SourcePath::from("missing.py")),
    );
    let _prev_2 = sources.0.insert(
        FileId::from(2_u32),
        FileSource::OnDisk(SourcePath::from("lazy.py")),
    );
    let _prev_3 = sources.0.insert(
        FileId::from(3_u32),
        FileSource::OnDisk(SourcePath::from("lazy.py")),
    );

    let emit = BoundEmit {
        node: PlanNodeId::from(0_u32),
        key: Box::from([ColumnNumber::from(1_u32)]),
        subject: ColumnNumber::from(0_u32),
    };
    let observer = LazyReadObserver::new();
    let mut cache = LocateCache::with_byte_budget(
        crate::scan::service_test::fake_store::trees(Off).locate(),
        Off,
        Count::from(6_usize),
    );
    let places = R::Candidates::<'_, TestStore, _, _, _>::from((
        service,
        (buffers.as_ref(), &observer),
        &mut cache,
    ))
    .locate_emit_candidates(&tbl, &shape, &emit, &sources)
    .expect("locate");
    assert_eq!(places.0.len(), 4_usize);
    // Row 0 & 1 (missing.py) must both resolve to (0,0) with only ONE read_bytes call.
    assert_eq!(places.0[0].line, Line::from(0_u32));
    assert_eq!(places.0[1].line, Line::from(0_u32));
    // Row 2 & 3 (lazy.py, offset 3 = line 2 col 1) must both locate properly.
    assert_eq!(places.0[2].line, Line::from(2_u32));
    assert_eq!(places.0[3].line, Line::from(2_u32));
    // Total reads: 1 for FileId 1 (negatively cached), 1 for FileId 2, 1 for FileId 3 = 3 reads!
    assert_eq!(observer.reads.load(Ordering::SeqCst), 3_usize);
    // FileId 2 was evicted when FileId 3 arrived under the 6-byte budget; FileId 1 tombstone stays.
    assert!(!cache.on_disk_bytes.contains_key(&FileId::from(2_u32)));
    assert!(cache.on_disk_bytes.contains_key(&FileId::from(3_u32)));
    assert!(cache.on_disk_bytes.contains_key(&FileId::from(1_u32)));
    assert_eq!(usize::from(cache.on_disk_bytes_total), 5_usize);
}

fn assert_withheld(verdict: ReadinessVerdict, expected: &[FilePath], partial_count: usize) {
    let ReadinessVerdict::Withheld { partial, skipped } = verdict else {
        panic!("expected withheld")
    };
    assert_eq!(skipped, expected);
    assert_eq!(partial.len(), partial_count);
    assert_eq!(partial[0].read.cause.as_ref(), MSG_WITHHELD_SKIPPED);
}
