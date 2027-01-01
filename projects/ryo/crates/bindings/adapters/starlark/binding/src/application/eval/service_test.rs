//! Unit proofs for `EvalService` wired with the real `ScheduleService` and `VmFake`.

use super::factory;
use super::interface::EvalServicePort;
use crate::outbound::vm::fixtures::fake::VmFake;
use instrumentation::Off;
use ryo::query::RuleId;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{Request, ScriptEntry, ScriptFile, Source};
use std::collections::BTreeMap;

/// Shared behavioral contract exercised against every `EvalServicePort` implementation.
fn check(service: &impl EvalServicePort) {
    let ok = service
        .eval(Request {
            entries: vec![
                ScriptEntry {
                    id: RuleId::from("eval/short"),
                    path: ScriptFile::from("rules/short.star"),
                    source: Source::from("QUERY = query(select.ast(\"ident\"))"),
                    params: BTreeMap::new(),
                },
                ScriptEntry {
                    id: RuleId::from("eval/long"),
                    path: ScriptFile::from("rules/long.star"),
                    source: Source::from(
                        "# longer comment to force LPT reorder\nQUERY = query(select.ast(\"ident\"))",
                    ),
                    params: BTreeMap::new(),
                },
            ],
            libraries: BTreeMap::new(),
        })
        .expect("scheduled eval succeeds");
    assert_eq!(ok.0.len(), 2_usize);
    assert_eq!(ok.0[0].id, RuleId::from("eval/short"));
    assert_eq!(ok.0[1].id, RuleId::from("eval/long"));

    let fail = service.eval(Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("eval/missing"),
            path: ScriptFile::from("rules/missing.star"),
            source: Source::from("X = 1\n"),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    });
    assert!(matches!(fail, Err(BindingError::InvalidExport(_))));
}

#[test]
fn eval_service_preserves_input_rule_order_and_surfaces_vm_faults() {
    let schedule = crate::domain::schedule::factory::new(Off);
    let dsl = crate::domain::dsl::factory::new(Off);
    let service = factory::new(schedule, dsl, VmFake, Off);
    check(&service);
}
