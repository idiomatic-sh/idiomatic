//! Shared behavioral contract check run against `VmFake` and `VmStarlarkRustAdapter`.

use super::super::interface::VmOutboundPort;
use super::super::types::{VmBatchRequest, VmSlot, VmWorkerCount};
use ryo::query::RuleId;
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::{Request, ScriptEntry, ScriptFile, Source};
use std::collections::BTreeMap;

/// Verify `adapter` evaluates valid modules and reports missing `QUERY` exports cleanly.
pub(crate) fn check(adapter: &impl VmOutboundPort) {
    let valid_req = Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("contract/ok"),
            path: ScriptFile::from("rules/ok.star"),
            source: Source::from("QUERY = query(select.ast(\"ident\"))"),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    };
    let ok_order = [VmSlot(0_usize)];
    let ok_outcomes = adapter
        .evaluate_batch(VmBatchRequest {
            request: &valid_req,
            work_order: &ok_order,
            worker_count: VmWorkerCount(1_usize),
        })
        .expect("valid request evaluates");
    assert_eq!(ok_outcomes.0.len(), 1_usize);
    assert_eq!(ok_outcomes.0[0].slot, VmSlot(0_usize));
    let Ok(_) = &ok_outcomes.0[0].outcome else {
        panic!("expected Ok outcome for valid Starlark module");
    };

    let missing_req = Request {
        entries: vec![ScriptEntry {
            id: RuleId::from("contract/missing"),
            path: ScriptFile::from("rules/missing.star"),
            source: Source::from("X = 1\n"),
            params: BTreeMap::new(),
        }],
        libraries: BTreeMap::new(),
    };
    let missing_outcomes = adapter
        .evaluate_batch(VmBatchRequest {
            request: &missing_req,
            work_order: &ok_order,
            worker_count: VmWorkerCount(1_usize),
        })
        .expect("entry failure is returned per slot");
    assert_eq!(missing_outcomes.0.len(), 1_usize);
    assert!(matches!(
        missing_outcomes.0[0].outcome,
        Err(BindingError::InvalidExport(_))
    ));
}
