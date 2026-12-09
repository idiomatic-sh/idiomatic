//! Unit tests for `plan_work_groups`.

use super::service::plan_work_groups;
use super::types::WorkEntry;
use crate::cross_file::concepts::joined::types::JoinedHandovers;
use crate::cross_file::types::{
    ClosedRule, CrossFileRequest, CrossFileRun, ProjectAuthority, ProjectInputs, ProjectRoot,
};
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::file_relations::interface::HostTables;
use crate::scan::concepts::outcomes::types::BindingPlace;
use crate::scan::errors::FileRefusal;
use crate::scan::types::RequestPlace;
use instrumentation::Off;
use rustc_hash::FxHashMap;
use ryo_language::{
    FilePath, FileProject, GivenProjectInventory, ObservedEntries, ObservedEntryState,
    ProjectSearchScope, RootPath,
};
use ryo_operators::{HostedNumber, PreparedProgram, RuleOrdinal, StepNumber};
use ryo_plan::{EmitSubject, Plan, PlanEmit, PlannedRule, RuleCut, RuleEmit, RuleSlice};
use ryo_programs::{
    Admission, AdmittedRule, HostFiles, HostSlicing, InventoryNeed, LayoutUse, LoadEntry, Programs,
};
use ryo_relations::CatalogService;
use ryo_store::{ColumnPoolService, Store};
use ryo_symbols::{Dictionary, FrozenDictionary, TextId};
use ryo_table::{ColumnNumber, Count, Shape, TableFill};
use std::collections::HashMap;
use std::path::Path;
use std::sync::RwLock;

type TestStore = Store<ColumnPoolService<Off>, Off>;

struct EmptyHost;

impl HostTables for EmptyHost {
    fn shapes(&self) -> &[Shape] {
        &[]
    }

    fn fill<W>(
        &self,
        _relation: HostedNumber,
        _words: &mut Dictionary,
        _fill: &mut W,
    ) -> Result<(), FileRefusal>
    where
        W: TableFill,
    {
        Ok(())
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
        words: ryo_symbols::intern::service::layer(&FrozenDictionary::default()),
        paths: Vec::new(),
        path_ids: FxHashMap::default(),
        blocks: RwLock::new(FxHashMap::default()),
        frontiers: RwLock::new(FxHashMap::default()),
        notes: FxHashMap::default(),
        manifests: FxHashMap::default(),
    }
}

fn single_rule_programs() -> Box<Programs> {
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
    Box::new(ryo_programs::programs(
        FrozenDictionary::default(),
        TextId::from(0_u32),
        vec![plan],
        vec![entry],
    ))
}

#[test]
fn plan_work_groups_empty_run_produces_zero_groups() {
    let joined = empty_joined();
    let run = CrossFileRun::<EmptyHost> {
        requests: &[],
        bindings: &[],
        registered_work: Count::from(0_usize),
    };
    let plan = plan_work_groups(&CatalogService, &run, &[], &joined, &Off);
    assert_eq!(plan.tracker.scopes.len(), 0_usize);
    assert_eq!(plan.groups.len(), 0_usize);
}

#[test]
fn plan_work_groups_orders_by_deterministic_load_index_not_heap_address() {
    let joined = empty_joined();
    let p_one = single_rule_programs();
    let p_two = single_rule_programs();
    let (low, high) =
        if std::ptr::from_ref(p_one.as_ref()).addr() < std::ptr::from_ref(p_two.as_ref()).addr() {
            (p_one.as_ref(), p_two.as_ref())
        } else {
            (p_two.as_ref(), p_one.as_ref())
        };

    let root = RootPath::from("/repo".to_owned());
    let scope = ProjectSearchScope::Undeclared;
    let given = GivenProjectInventory::default();
    let obs = StubObs(scope.clone());
    let closed = [ClosedRule {
        binding: BindingPlace(Count::from(0_usize)),
        rule: RuleOrdinal::from(0_u32),
        rows: RowKeeping::EveryRow,
    }];
    let mk_req = |programs, req_id| CrossFileRequest::<EmptyHost> {
        programs,
        request: RequestPlace::from(req_id),
        inputs: ProjectInputs {
            root: &root,
            authority: ProjectAuthority::Given,
            root_check: ProjectRoot::Usable,
            inventory: &[],
            scope: &scope,
            given_inventory: &given,
            observe: &obs,
        },
        rules: &closed,
        inventory_files: &[],
        files: &[],
        hosted: &[],
    };

    // Run A puts lower address first; Run B puts higher address first.
    // Both must place request 0's load group first and request 1's load group second!
    let reqs_a = [mk_req(low, 0_u32), mk_req(high, 1_u32), mk_req(low, 2_u32)];
    let reqs_b = [mk_req(high, 0_u32), mk_req(low, 1_u32), mk_req(high, 2_u32)];

    let plan_a = plan_work_groups(
        &CatalogService,
        &CrossFileRun {
            requests: &reqs_a,
            bindings: &[],
            registered_work: Count::from(3_usize),
        },
        &[],
        &joined,
        &Off,
    );
    let plan_b = plan_work_groups(
        &CatalogService,
        &CrossFileRun {
            requests: &reqs_b,
            bindings: &[],
            registered_work: Count::from(3_usize),
        },
        &[],
        &joined,
        &Off,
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
