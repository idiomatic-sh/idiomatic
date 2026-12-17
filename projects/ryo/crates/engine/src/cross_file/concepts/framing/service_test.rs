//! Unit tests for `FramingService` work-group planning, host binding, and inventory numbering.
use super::interface::FramingServicePort;
use super::interface::{BoundFactsServicePort as _, BoundHostsServicePort as _};
use super::types::{FactBindInput, HostBindRequest, RequestIndex, ShardTableCache, WorkEntry};
use crate::cross_file::concepts::joined::types::{InventoryPresence, JoinedHandovers, ShardPaths};
use crate::cross_file::concepts::{joined, last_reader, readiness};
use crate::cross_file::types::{
    ClosedRule, CrossFileRequest, CrossFileRun, ProjectAuthority, ProjectInputs, ProjectRoot,
};
use crate::host_tables::types::HostValue;
use crate::scan::types::RowKeeping;
use ryo_operators::worker_write::interface::WorkerWriteServicePort as _;
use ryo_plan::expansion::types::{EmitSubject, PlanEmit, RuleEmit};
use ryo_programs::load::types::ProgramParts;

use crate::host_tables::interface::HostTablesServicePort as HostTables;
use crate::scan::types::BindingPlace;

use crate::scan::errors::{FileRefusal, ProjectRefusal};
use crate::scan::service_test::fake_store::Store;
use crate::scan::types::{BindingLayout, HostSource, RequestPlace, ScanBinding};
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::author::types::FilePath;
use ryo_language::author::types::GivenProjectInventory;
use ryo_language::author::types::ObservedEntries;
use ryo_language::author::types::ObservedEntryState;
use ryo_language::author::types::ProjectSearchScope;
use ryo_language::author::types::RootPath;
use ryo_language::connection::concepts::file_project::interface::FileProjectServicePort as FileProject;
use ryo_operators::prepare::types::HostedNumber;
use ryo_operators::prepare::types::PreparedProgram;
use ryo_operators::prepare::types::RuleOrdinal;
use ryo_operators::steps::types::PlanNodeId;
use ryo_operators::steps::types::RelationInput;
use ryo_operators::steps::types::StepNumber;
use ryo_operators::worker_frame::interface::WorkerFrameServicePort as _;
use ryo_plan::lower::types::{BindingSlice, Plan, PlannedRule};
use ryo_plan::partition::types::{RuleCut, RuleSlice};
use ryo_programs::load::types::Admission;
use ryo_programs::load::types::AdmittedRule;
use ryo_programs::load::types::HostFiles;
use ryo_programs::load::types::HostSlicing;
use ryo_programs::load::types::InventoryNeed;
use ryo_programs::load::types::LayoutUse;
use ryo_programs::load::types::LoadEntry;
use ryo_programs::load::types::ProgramBase;
use ryo_programs::load::types::Programs;
use ryo_relations::catalog::types::Relation;
use ryo_relations::cells::types::FileId;
use ryo_relations::description::types::RelationName;
use ryo_symbols::intern::interface::InternServicePort as _;
use ryo_symbols::lookup::types::{FrozenDictionary, TextId};
use ryo_table::stored_read::interface::StoredReadServicePort as _;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellKind, CellWord, ColumnName, Count, RowNumber, ShapeColumn};
use ryo_table::tables::interface::TablesServicePort as _;
use ryo_table::tables::types::WorkerShare;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as _;
use std::collections::{BTreeSet, HashMap};
use std::iter::Empty;
use std::path::Path;
use std::sync::{Arc, RwLock};

type TestStore = Store;

struct MockHost {
    shapes: Vec<Shape>,
    fail: Option<FileRefusal>,
}

impl HostTables for MockHost {
    fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        if let Some(err) = &self.fail {
            return Err(err.clone());
        }
        Ok(std::iter::once(std::iter::once(HostValue::Word(
            CellWord::from(42_u64),
        ))))
    }
}

#[test]
fn bind_request_hosts_fills_valid_tables_and_preserves_host_refusal() {
    let svc = framing();
    check(&svc);
}

fn check<F: FramingServicePort<Off>>(svc: &F) {
    let programs = crate::cross_file::service_test::make_programs_with_bases(&[
        "file-package",
        "package-dependency",
    ]);
    assert_eq!(
        svc.project_relations_for_rule(&programs, RuleOrdinal::from(0_u32)),
        vec![Relation::FilePackage]
    );
    assert_eq!(
        svc.project_relations_for_rule(&programs, RuleOrdinal::from(1_u32)),
        vec![Relation::PackageDependency]
    );
    assert_eq!(
        svc.project_relations_for_rule(&single_rule_programs(), RuleOrdinal::from(0_u32)),
        Vec::<Relation>::new()
    );

    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut words =
        crate::cross_file::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let shape = Shape::from(vec![ShapeColumn {
        name: ColumnName::from("n".to_owned()),
        kind: CellKind::Number,
    }]);
    let binding = ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::from([HostSource {
            supplier: Count::from(0_usize),
            table: HostedNumber::from(0_u32),
        }]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    };

    let ok_host = [MockHost {
        shapes: vec![shape.clone()],
        fail: None,
    }];
    let mut cache = ShardTableCache::default();
    let ok_req = HostBindRequest {
        request_index: RequestIndex(0_usize),
        binding: &binding,
        hosted_suppliers: &ok_host,
        inv_numbers: &[],
    };
    let bound = F::Hosts::<'_, TestStore, _, _>::from((svc, (&mut buffers, &ok_req)))
        .bind_request_hosts_cached(&mut words, &mut cache)
        .expect("ok");
    for table in std::mem::take(&mut cache.host_tables)
        .into_values()
        .chain(std::mem::take(&mut cache.project_tables).into_values())
    {
        buffers.writes().release(table);
    }
    cache.cached_cells = Count::from(0_usize);
    assert!(bound.contains_key(&HostedNumber::from(0_u32)));

    let err_host = [MockHost {
        shapes: vec![shape],
        fail: Some(FileRefusal::Project(ProjectRefusal::from(
            "host failed".to_owned(),
        ))),
    }];
    let err_req = HostBindRequest {
        request_index: RequestIndex(1_usize),
        binding: &binding,
        hosted_suppliers: &err_host,
        inv_numbers: &[],
    };
    let err = F::Hosts::<'_, TestStore, _, _>::from((svc, (&mut buffers, &err_req)))
        .bind_request_hosts_cached(&mut words, &mut cache)
        .expect_err("must fail");
    assert!(matches!(err, FileRefusal::Project(msg) if msg.as_ref() == "host failed"));
}

struct FileAndNumberHost {
    shapes: Vec<Shape>,
    rows: Vec<(u64, u64)>,
}

impl HostTables for FileAndNumberHost {
    fn shapes(&self) -> &[Shape] {
        &self.shapes
    }

    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Ok([false, true].into_iter().map(|number| {
            self.rows.iter().map(move |&(file, value)| {
                HostValue::Word(CellWord::from(if number { value } else { file }))
            })
        }))
    }
}

#[test]
fn bind_request_hosts_remaps_file_cells_via_inv_numbers() {
    remap(&framing());
}
fn remap<F: FramingServicePort<Off>>(svc: &F) {
    let factory = Store::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut words =
        crate::cross_file::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let shape = Shape::from(vec![
        ShapeColumn {
            name: ColumnName::from("path".to_owned()),
            kind: CellKind::File,
        },
        ShapeColumn {
            name: ColumnName::from("rank".to_owned()),
            kind: CellKind::Number,
        },
    ]);
    let binding = ScanBinding {
        load: Count::from(0_usize),
        rule: RuleOrdinal::from(0_u32),
        slice: BindingSlice::Ordinary,
        hosted: Box::from([HostSource {
            supplier: Count::from(0_usize),
            table: HostedNumber::from(0_u32),
        }]),
        layout: BindingLayout::NoneNeeded,
        given: Box::new([]),
    };
    let host = [FileAndNumberHost {
        shapes: vec![shape],
        rows: vec![(0_u64, 10_u64), (1_u64, 20_u64)],
    }];
    let inv_numbers = [FileId::from(105_u32), FileId::from(209_u32)];
    let mut cache = ShardTableCache::default();
    let req = HostBindRequest {
        request_index: RequestIndex(0_usize),
        binding: &binding,
        hosted_suppliers: &host,
        inv_numbers: &inv_numbers,
    };
    let bound = F::Hosts::<'_, TestStore, _, _>::from((svc, (&mut buffers, &req)))
        .bind_request_hosts_cached(&mut words, &mut cache)
        .expect("remap ok");
    for table in std::mem::take(&mut cache.host_tables)
        .into_values()
        .chain(std::mem::take(&mut cache.project_tables).into_values())
    {
        buffers.writes().release(table);
    }
    cache.cached_cells = Count::from(0_usize);
    let table = bound
        .get(&HostedNumber::from(0_u32))
        .expect("hosted table present");
    let reader = buffers.as_ref().read(table);
    assert_eq!(usize::from(reader.rows()), 2_usize);
    assert_eq!(
        u64::from(reader.cell(RowNumber::from(0_u32), ColumnNumber::from(0_u32))),
        105_u64
    );
    assert_eq!(
        u64::from(reader.cell(RowNumber::from(0_u32), ColumnNumber::from(1_u32))),
        10_u64
    );
    assert_eq!(
        u64::from(reader.cell(RowNumber::from(1_u32), ColumnNumber::from(0_u32))),
        209_u64
    );
    assert_eq!(
        u64::from(reader.cell(RowNumber::from(1_u32), ColumnNumber::from(1_u32))),
        20_u64
    );
}

struct EmptyHost;

impl HostTables for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }

    fn columns(
        &self,
        _: HostedNumber,
    ) -> Result<impl Iterator<Item = impl ExactSizeIterator<Item = HostValue<'_>>>, FileRefusal>
    {
        Ok(std::iter::empty::<Empty<HostValue<'_>>>())
    }
}

struct StubObs(ProjectSearchScope);

impl FileProject for StubObs {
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

fn single_rule_programs() -> Programs {
    let rule = RuleOrdinal::from(0_u32);
    let mut indices = HashMap::new();
    let _prev = indices.insert(rule, Count::from(0_usize));
    let plan = Plan {
        relations: Vec::new(),
        rules: vec![PlannedRule {
            rule,
            steps: Vec::new(),
            emit: RuleEmit::Written(PlanEmit {
                step: StepNumber::from(0_usize),
                subject: EmitSubject::from("file".to_owned()),
                key: Vec::new(),
                subject_column: ColumnNumber::from(0_u32),
            }),
            cut: RuleCut::ProjectOnly,
            slice: RuleSlice::Unsliced,
            scopes: Vec::new(),
        }],
        unplanned: Vec::new(),
        indices,
    };
    let entry = LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan: PreparedProgram::default(),
            bases: Box::new([]),
            hosted: Box::new([]),
            admission: Admission {
                file_cells: HostFiles::Unkeyed,
                sliced_host: HostSlicing::Unsliced,
                file_inventory: InventoryNeed::Unneeded,
                layout: LayoutUse::Unproved,
            },
            coverage: Vec::new(),
        }),
    };
    Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: vec![plan],
        rules: vec![entry],
    })
}

#[test]
fn plan_work_groups_empty_run_produces_zero_groups() {
    let svc = framing();
    let joined = empty_joined();
    let run = CrossFileRun::<EmptyHost, StubObs> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let plan = svc.plan_work_groups(&run, &[], &joined);
    assert_eq!(plan.tracker.scopes.len(), 0_usize);
    assert_eq!(plan.groups.len(), 0_usize);
}

#[test]
fn plan_work_groups_orders_by_deterministic_load_index_not_heap_address() {
    let svc = framing();
    let joined = empty_joined();
    let p_one = single_rule_programs();
    let p_two = single_rule_programs();

    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = StubObs(scope.clone());
    let bindings = [
        ScanBinding {
            load: Count::from(0_usize),
            rule: RuleOrdinal::from(0_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
        ScanBinding {
            load: Count::from(1_usize),
            rule: RuleOrdinal::from(0_u32),
            slice: BindingSlice::Ordinary,
            hosted: Box::new([]),
            layout: BindingLayout::NoneNeeded,
            given: Box::new([]),
        },
    ];
    let closed_load_0 = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
    }];
    let closed_load_1 = [ClosedRule {
        binding: BindingPlace(Count::from(1_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
    }];
    let mk_req = |programs, rules, req_id| CrossFileRequest::<EmptyHost, StubObs> {
        programs,
        request: RequestPlace::from(req_id),
        inputs: ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &[],
            scope: &scope,
            given_inventory: &given,
        },
        observe: &obs,
        rules,
        inventory_files: &[],
        files: &[],
        hosted: &[],
    };

    // Run A puts load 0 first; Run B puts load 1 first.
    // Both assign first-seen LoadIndex(0) to request 0's load and LoadIndex(1) to request 1's load.
    let reqs_a = [
        mk_req(&p_one, &closed_load_0, 0_u32),
        mk_req(&p_two, &closed_load_1, 1_u32),
        mk_req(&p_one, &closed_load_0, 2_u32),
    ];
    let reqs_b = [
        mk_req(&p_two, &closed_load_1, 0_u32),
        mk_req(&p_one, &closed_load_0, 1_u32),
        mk_req(&p_two, &closed_load_1, 2_u32),
    ];

    let plan_a = svc.plan_work_groups(
        &CrossFileRun {
            requests: &reqs_a,
            bindings: &bindings,
            registered_work: Count::from(3_usize),
        },
        &[],
        &joined,
    );
    let plan_b = svc.plan_work_groups(
        &CrossFileRun {
            requests: &reqs_b,
            bindings: &bindings,
            registered_work: Count::from(3_usize),
        },
        &[],
        &joined,
    );

    let shape_of = |groups: &[Vec<WorkEntry>]| -> Vec<Vec<RequestPlace>> {
        groups
            .iter()
            .map(|group| group.iter().map(|entry| entry.request).collect())
            .collect()
    };
    let expected = vec![
        vec![RequestPlace::from(0_u32), RequestPlace::from(2_u32)],
        vec![RequestPlace::from(1_u32)],
    ];
    assert_eq!(shape_of(&plan_a.groups), expected);
    assert_eq!(shape_of(&plan_b.groups), expected);
}

#[test]
fn bind_request_facts_keys_tables_by_pack_wide_relation_input() {
    check_facts(&framing());
}
fn check_facts<F: FramingServicePort<Off>>(svc: &F) {
    let rule = RuleOrdinal::from(1_u32);
    let pack_input = RelationInput::from(2_u32);
    let mut indices = HashMap::new();
    let _prev = indices.insert(rule, Count::from(0_usize));
    let plan = Plan {
        relations: Vec::new(),
        rules: vec![PlannedRule {
            rule,
            steps: Vec::new(),
            emit: RuleEmit::Written(PlanEmit {
                step: StepNumber::from(0_usize),
                subject: EmitSubject::from("path".to_owned()),
                key: Vec::new(),
                subject_column: ColumnNumber::from(0_u32),
            }),
            cut: RuleCut::ProjectOnly,
            slice: RuleSlice::Unsliced,
            scopes: Vec::new(),
        }],
        unplanned: Vec::new(),
        indices,
    };
    let entry = LoadEntry {
        rule,
        result: Ok(AdmittedRule {
            plan: PreparedProgram::default(),
            bases: Box::from([ProgramBase {
                name: RelationName::from("filesystem.file".to_owned()),
                input: pack_input,
                node: PlanNodeId::from(0_u32),
            }]),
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
    let programs = Programs::from(ProgramParts {
        symbols: FrozenDictionary::default(),
        absent: TextId::from(0_u32),
        catalogs: vec![plan],
        rules: vec![entry],
    });
    let admitted_files = [FileId::from(0_u32)];
    let missing_ids = BTreeSet::new();
    let base_ids = FxHashMap::default();
    let mut shard_paths = ShardPaths::borrowing(&[], &base_ids);
    let mut words =
        crate::cross_file::service_test::dictionaries(Off).layer(&FrozenDictionary::default());
    let factory = TestStore::default();
    let mut buffers =
        crate::scan::service_test::worker(factory.worker(WorkerShare(Count::from(1_usize))));
    let mut table_cache = ShardTableCache::default();

    let bound = F::Facts::<'_, TestStore, _>::from((svc, (&mut buffers, &mut table_cache)))
        .bind_request_facts(
            &FactBindInput {
                programs: &programs,
                rule,
                admitted_files: &admitted_files,
                missing_ids: &missing_ids,
                inventory_state: InventoryPresence::NonEmpty,
                population_slot: None,
                population: None,
            },
            &mut shard_paths,
            &mut words,
        )
        .expect("bind_request_facts must succeed");

    assert!(
        bound.facts.contains_key(&pack_input),
        "facts must be keyed by base.input (RelationInput(2)), not local base index 0"
    );
    assert!(
        !bound.facts.contains_key(&RelationInput::from(0_u32)),
        "facts must not be mis-keyed under local index 0"
    );
}

fn framing() -> impl FramingServicePort<Off> {
    let catalog = Arc::new(crate::scan::service_test::catalog(Off));
    let dictionaries = crate::cross_file::service_test::dictionaries(Off);
    super::factory::new(
        Arc::clone(&catalog),
        joined::factory::new(Arc::clone(&catalog), dictionaries.clone(), Off),
        readiness::factory::new(
            catalog,
            Arc::new(crate::scan::service_test::test_catalog()),
            Off,
        ),
        last_reader::factory::new(Off),
        crate::scan::concepts::file_relations::factory::new(
            dictionaries,
            crate::scan::service_test::fake_store::table(Off),
            Off,
        ),
        Off,
    )
}
