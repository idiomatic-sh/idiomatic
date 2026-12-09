//! Verify physical provider demand collection across rules.
use super::service::collect_demands;
use crate::prepare::service::logical_program;
use crate::prepare::types::PreparedProgram;
use rustc_hash::FxHashMap;

#[test]
fn collects_empty_demands_for_empty_program() {
    let logical = logical_program();
    let mut prepared = PreparedProgram::default();
    let faults = FxHashMap::default();
    collect_demands(&mut prepared, &logical, &faults).expect("empty program collects");
    assert!(prepared.as_ref().demands.is_empty());
}
