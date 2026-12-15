//! Unit tests for whole-relation demand unioning, coverage, and choke-point widening.
use super::interface::DemandServicePort;
use super::service;
use super::service::demand_covers;
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::file_relations::types::CatalogSnapshot;
use crate::scan::concepts::file_visit::types::FrozenScan;
use crate::scan::concepts::outcomes::types::{BindingPlace, OpenCounters};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{
    EnabledRule, EnabledRules, FileLanguage, RequestPlace, SelectionNumber, SyntaxGate,
};
use instrumentation::Off;
use rustc_hash::{FxHashMap, FxHashSet};
use ryo_operators::{
    ColumnSet, Demand, LogicalNode, OperatorCall, PlanInput, PlanInputList, Prepare as _,
    PreparedProgram, RelationInput, RuleOrdinal, StepScope, TreeForm, TreeInput,
};
use ryo_plan::lower::types::StepNodes;
use ryo_programs::{BoundPrograms, InputSource};
use ryo_relations::CatalogService;
use ryo_relations::catalog::interface::Catalog as _;
use ryo_relations::catalog::types::Relation;
use ryo_symbols::intern::interface::InternServicePort;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_table::table::schema::{ColumnNumber, Shape};
use ryo_table::table::types::{CellWord, ColumnName, Count, ShapeColumn};
use ryo_tree::tree_read::types::Presence;
use std::borrow::Cow;
use std::collections::BTreeMap;

fn function_shape() -> Shape {
    let cols: Vec<ShapeColumn> = CatalogService
        .columns(Relation::Function)
        .iter()
        .map(|&col| ShapeColumn {
            name: ColumnName::from(<&str>::from(CatalogService.column_name(col)).to_owned()),
            kind: CatalogService.kind(col),
        })
        .collect();
    Shape::from(cols)
}

fn bound_with_tree_column_subsets(subsets: &[&[u32]]) -> BoundPrograms {
    let shape = function_shape();
    let mut logical = ryo_operators::prepare::service::logical_program();
    let col_vecs: Vec<Vec<ColumnNumber>> = subsets
        .iter()
        .map(|cols| cols.iter().copied().map(ColumnNumber::from).collect())
        .collect();
    let calls: Vec<OperatorCall> = (0..subsets.len())
        .map(|idx| OperatorCall::Base(RelationInput::from(u32::try_from(idx).unwrap_or(u32::MAX))))
        .collect();
    let input_arrays: Vec<[PlanInput<'_>; 1]> = col_vecs
        .iter()
        .enumerate()
        .map(|(idx, cols)| {
            let rel_in = RelationInput::from(u32::try_from(idx).unwrap_or(u32::MAX));
            [PlanInput::Tree(TreeInput {
                relation: rel_in,
                catalog: Relation::Function,
                slot: CatalogService.number_of(Relation::Function),
                form: TreeForm::Elements,
                columns: cols,
            })]
        })
        .collect();
    let mut sources = Vec::with_capacity(subsets.len());
    for (idx, (call, inputs)) in calls.iter().zip(input_arrays.iter()).enumerate() {
        ryo_operators::prepare::service::input(&mut logical, inputs[0], shape.clone());
        let node = ryo_operators::prepare::service::node(
            &mut logical,
            LogicalNode {
                call,
                inputs: PlanInputList(inputs),
                scope: StepScope::PerFile,
            },
        );
        ryo_operators::prepare::service::emit(
            &mut logical,
            RuleOrdinal::from(u32::try_from(idx).unwrap_or(u32::MAX)),
            node,
            ColumnNumber::from(0_u32),
        );
        sources.push(InputSource::Filled(Relation::Function));
    }
    let mut dict = InternServicePort::layer(
        &ryo_symbols::factory::new(Off),
        &FrozenDictionary::default(),
    );
    let prepare = crate::scan::service_test::test_prepare();
    let plan = prepare.prepare(&logical, &[], &mut dict).expect("prepare");
    ryo_programs::bound_programs(plan, StepNodes::from(BTreeMap::new()), sources, Vec::new())
}

#[test]
fn group_whole_demand_borrows_single_column_set_without_allocating() {
    let catalog = CatalogSnapshot::capture(&CatalogService);
    let bound = bound_with_tree_column_subsets(&[&[0, 2]]);
    let resolved = service::group_whole_demand(&bound, &catalog, Relation::Function);
    assert!(
        matches!(resolved, Cow::Borrowed(Demand::Columns(_))),
        "single matching Demand::Columns must borrow directly without allocating"
    );
    let Demand::Columns(cols) = resolved.as_ref() else {
        panic!("expected Demand::Columns");
    };
    assert_eq!(
        cols.0.as_ref(),
        &[ColumnNumber::from(0_u32), ColumnNumber::from(2_u32)]
    );
}

#[test]
fn group_whole_demand_unions_disjoint_rule_column_subsets() {
    let catalog = CatalogSnapshot::capture(&CatalogService);
    let bound = bound_with_tree_column_subsets(&[&[0, 1], &[1, 3]]);
    let resolved = service::group_whole_demand(&bound, &catalog, Relation::Function);
    let Demand::Columns(cols) = resolved.as_ref() else {
        panic!("expected unioned Demand::Columns");
    };
    assert_eq!(
        cols.0.as_ref(),
        &[
            ColumnNumber::from(0_u32),
            ColumnNumber::from(1_u32),
            ColumnNumber::from(3_u32),
        ]
    );
}

fn demand_columns(demand: &Demand) -> &[ColumnNumber] {
    let Demand::Columns(cols) = demand else {
        panic!("expected Demand::Columns, got {demand:?}");
    };
    &cols.0
}

#[test]
fn group_whole_demand_widens_unknown_relation_to_full_columns() {
    let catalog = CatalogSnapshot::capture(&CatalogService);
    let bound = bound_with_tree_column_subsets(&[&[0, 1]]);
    let resolved = service::group_whole_demand(&bound, &catalog, Relation::Scope);
    let expected = service::full_columns(&catalog, Relation::Scope);
    assert_eq!(
        demand_columns(&resolved),
        demand_columns(&expected),
        "unknown relation with no matching plan demands must widen to all columns, not Exists"
    );
}

#[test]
fn resolve_whole_demand_widens_key_to_all_columns() {
    let catalog = CatalogSnapshot::capture(&CatalogService);
    let bound = bound_with_tree_column_subsets(&[&[0, 1]]);
    let keyed = Demand::Key {
        column: ColumnNumber::from(2_u32),
        key: CellWord::from(7_u64),
    };
    let resolved = service::resolve_whole_demand(&bound, &catalog, Relation::Function, &keyed);
    let expected = service::full_columns(&catalog, Relation::Function);
    assert_eq!(
        demand_columns(&resolved),
        demand_columns(&expected),
        "Demand::Key narrows rows rather than columns and must widen to every column"
    );
}

#[test]
fn resolve_whole_demand_merges_owned_group_columns_with_incoming() {
    let catalog = CatalogSnapshot::capture(&CatalogService);
    let bound = bound_with_tree_column_subsets(&[&[0, 1], &[1, 2]]);
    let incoming = Demand::Columns(ColumnSet(Box::new([
        ColumnNumber::from(2_u32),
        ColumnNumber::from(3_u32),
    ])));
    let resolved = service::resolve_whole_demand(&bound, &catalog, Relation::Function, &incoming);
    let Demand::Columns(cols) = resolved.as_ref() else {
        panic!("expected Demand::Columns");
    };
    assert_eq!(
        cols.0.as_ref(),
        &[
            ColumnNumber::from(0_u32),
            ColumnNumber::from(1_u32),
            ColumnNumber::from(2_u32),
            ColumnNumber::from(3_u32),
        ]
    );
}

#[test]
fn resolve_whole_demand_forwards_incoming_columns_when_plan_has_no_demands() {
    let catalog = CatalogSnapshot::capture(&CatalogService);
    let bound = ryo_programs::bound_programs(
        PreparedProgram::default(),
        StepNodes::from(BTreeMap::new()),
        vec![InputSource::Filled(Relation::Function)],
        Vec::new(),
    );
    let incoming = Demand::Columns(ColumnSet(Box::new([
        ColumnNumber::from(0_u32),
        ColumnNumber::from(2_u32),
    ])));
    let resolved = service::resolve_whole_demand(&bound, &catalog, Relation::Function, &incoming);
    assert!(
        matches!(resolved, Cow::Borrowed(Demand::Columns(_))),
        "incoming Demand::Columns must be forwarded directly when plan has no extra demands"
    );
    let Demand::Columns(cols) = resolved.as_ref() else {
        panic!("expected Demand::Columns");
    };
    assert_eq!(
        cols.0.as_ref(),
        &[ColumnNumber::from(0_u32), ColumnNumber::from(2_u32)]
    );
}

#[test]
fn demand_covers_blocks_under_filled_peer_group_tables() {
    let ab = Demand::Columns(ColumnSet(Box::new([
        ColumnNumber::from(0_u32),
        ColumnNumber::from(1_u32),
    ])));
    let bc = Demand::Columns(ColumnSet(Box::new([
        ColumnNumber::from(1_u32),
        ColumnNumber::from(2_u32),
    ])));
    let abc = Demand::Columns(ColumnSet(Box::new([
        ColumnNumber::from(0_u32),
        ColumnNumber::from(1_u32),
        ColumnNumber::from(2_u32),
    ])));
    assert_eq!(demand_covers(&ab, &bc), Presence::Absent);
    assert_eq!(demand_covers(&abc, &bc), Presence::Present);
    assert_eq!(demand_covers(&Demand::Exists, &ab), Presence::Absent);
    assert_eq!(demand_covers(&ab, &Demand::Exists), Presence::Present);
}

#[test]
fn safe_whole_demand_widens_key_at_choke_point() {
    let catalog = CatalogSnapshot::capture(&CatalogService);
    let keyed = Demand::Key {
        column: ColumnNumber::from(0_u32),
        key: CellWord::from(1_u64),
    };
    let resolved = service::safe_whole_demand(&catalog, Relation::Function, &keyed);
    let expected = service::full_columns(&catalog, Relation::Function);
    assert_eq!(
        demand_columns(&resolved),
        demand_columns(&expected),
        "choke-point guard must widen any Demand::Key before calling FactAccess::fill"
    );
}
#[test]
fn compute_file_demand_records_out_of_range_binding_as_unbound() {
    check(&super::factory::new(Off));
}

fn check(service: &impl DemandServicePort) {
    let frozen = FrozenScan::<()> {
        bindings: &[],
        languages: &[],
        paths: &[],
        hosted: &[],
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups: BTreeMap::new(),
        target_languages: FxHashSet::default(),
        cut_bindings: FxHashSet::default(),
        open_counters: OpenCounters::default(),
    };
    let enabled = [EnabledRule {
        binding: BindingPlace(Count::from(4_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let mut cached = FxHashMap::default();
    let refusals = BTreeMap::new();
    let rules = EnabledRules {
        selection: SelectionNumber::from(0_u32),
        rules: &enabled,
    };
    let empty = EnabledRules {
        selection: SelectionNumber::from(1_u32),
        rules: &[],
    };
    assert_eq!(
        service
            .resolve_file_demand(
                &mut cached,
                &frozen,
                &refusals,
                FileLanguage::Unclaimed,
                empty
            )
            .initial_refusals,
        Vec::new()
    );
    let expected = vec![crate::scan::concepts::file_visit::types::InitialRefusal {
        rule_index: Count::from(0_usize),
        binding: BindingPlace(Count::from(4_usize)),
        is_cut: Presence::Absent,
        refusal: FileRefusal::Unbound(crate::scan::errors::BindingRefusal::from(
            "binding place out of range".to_owned(),
        )),
    }];
    assert_eq!(
        service
            .resolve_file_demand(
                &mut cached,
                &frozen,
                &refusals,
                FileLanguage::Unclaimed,
                rules
            )
            .initial_refusals,
        expected
    );
    assert_eq!(
        service
            .resolve_file_demand(
                &mut cached,
                &frozen,
                &refusals,
                FileLanguage::Unclaimed,
                rules
            )
            .has_plan,
        Presence::Absent
    );
    assert_eq!(cached.len(), 2);
}
