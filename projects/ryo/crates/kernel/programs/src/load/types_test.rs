//! Behavior proofs for [`Programs`] value conversions and projections.

use super::types::Programs;
use super::types::ProgramsState;
use super::types::SharedPrograms;
use crate::load::types::RestoredPool;
use ryo_symbols::lookup::types::FrozenDictionary;
use ryo_symbols::lookup::types::TextId;
use std::collections::BTreeMap;
use std::sync::Arc;

#[test]
fn programs_from_and_as_ref_preserve_state() {
    let absent = TextId::from(7_u32);
    let state = ProgramsState {
        symbols: FrozenDictionary::default(),
        absent,
        catalogs: Vec::new(),
        refusals: BTreeMap::new(),
        admitted_index: BTreeMap::new(),
        admitted: Vec::new(),
        emit_index: BTreeMap::new(),
        emits: Vec::new(),
        ordinary_coverage: BTreeMap::new(),
        slice_coverage: BTreeMap::new(),
        coverages: Vec::new(),
        plan_index: BTreeMap::new(),
        restored_pool: RestoredPool::default(),
        shared_build: None,
    };
    let loaded = Programs::from(SharedPrograms(Arc::new(state)));
    assert_eq!(loaded.as_ref().absent, absent);
    assert_eq!(loaded.clone().as_ref().absent, absent);
}
