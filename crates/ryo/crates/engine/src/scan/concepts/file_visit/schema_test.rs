//! Unit tests for `file_visit::schema` demand resolution and refusal recording.

use super::schema::compute_file_demand;
use super::types::{CatalogSnapshot, FrozenScan, FrozenScanState};
use crate::scan::concepts::answers::types::RowKeeping;
use crate::scan::concepts::outcomes::types::{BindingPlace, OpenCounters};
use crate::scan::errors::FileRefusal;
use crate::scan::types::{
    EnabledRule, EnabledRules, FileLanguage, RequestPlace, Selection, SyntaxGate,
};
use instrumentation::Off;
use ryo_relations::CatalogService;
use ryo_store::{ColumnPoolService, Store};
use ryo_table::Count;
use ryo_tree::Presence;
use std::collections::BTreeMap;

#[test]
fn compute_file_demand_records_out_of_range_binding_as_unbound() {
    type TestStore = Store<ColumnPoolService<Off>, Off>;
    let frozen = FrozenScan::<()>::from_state(FrozenScanState {
        bindings: &[],
        languages: &[],
        paths: &[],
        hosted: &[],
        catalog: CatalogSnapshot::capture(&CatalogService),
        groups: BTreeMap::new(),
        open_counters: OpenCounters::default(),
    });
    let enabled = [EnabledRule {
        binding: BindingPlace(Count::from(4_usize)),
        syntax: SyntaxGate::AnySyntax,
        rows: RowKeeping::OnePerKey,
        request: RequestPlace::from(0_u32),
    }];
    let demand = compute_file_demand::<TestStore, ()>(
        &frozen,
        &BTreeMap::new(),
        FileLanguage::Unclaimed,
        EnabledRules {
            selection: Selection::Individual,
            rules: &enabled,
        },
    );
    assert_eq!(demand.has_plan, Presence::Absent);
    assert_eq!(demand.initial_refusals.len(), 1_usize);
    assert!(matches!(
        demand.initial_refusals[0].refusal,
        FileRefusal::Unbound(_)
    ));
}
