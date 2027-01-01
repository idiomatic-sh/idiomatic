//! Behavioral contract proof for `VmStarlarkRustAdapter`.

use super::factory;
use crate::outbound::vm::types::{
    VmArithOp, VmArithOutcome, VmAttrLookup, VmAttrName, VmBridgeError, VmByteEstimate,
    VmCallInput, VmGlobalEntry, VmHandleMeta, VmVarNeed,
};
use instrumentation::Off;
use ryo::query::select::{NodeVar, Query, Selector};
use std::sync::Arc;

#[derive(Clone, Debug, PartialEq, Eq)]
enum StubHandle {
    Select,
    SelectAst,
    QueryFn,
    Selector(Box<Selector>),
    Query(Arc<Query>),
}

fn stub_globals() -> Vec<VmGlobalEntry<StubHandle>> {
    vec![
        VmGlobalEntry {
            name: VmAttrName("select"),
            handle: StubHandle::Select,
        },
        VmGlobalEntry {
            name: VmAttrName("query"),
            handle: StubHandle::QueryFn,
        },
    ]
}

fn stub_handle_meta(handle: &StubHandle) -> VmHandleMeta {
    let var_need = match handle {
        StubHandle::SelectAst => VmVarNeed::One,
        StubHandle::Select
        | StubHandle::QueryFn
        | StubHandle::Selector(_)
        | StubHandle::Query(_) => VmVarNeed::Zero,
    };
    VmHandleMeta {
        display_label: VmAttrName("<stub>"),
        var_need,
        bytes: VmByteEstimate(64_usize),
    }
}

fn stub_resolve_attr(handle: &StubHandle, attr: VmAttrName<'_>) -> VmAttrLookup<StubHandle> {
    match (handle, attr.0) {
        (StubHandle::Select, "ast") => VmAttrLookup::Found(StubHandle::SelectAst),
        _ => VmAttrLookup::Missing,
    }
}

fn stub_invoke<I>(
    handle: &StubHandle,
    _: &VmCallInput<'_, StubHandle>,
    new_var: NodeVar,
    _: VmByteEstimate,
    _: &I,
) -> Result<StubHandle, VmBridgeError> {
    match handle {
        StubHandle::SelectAst => Ok(StubHandle::Selector(Box::new(
            Selector::ast("ident").bind(new_var),
        ))),
        StubHandle::QueryFn => Ok(StubHandle::Query(Arc::new(Query::of(Selector::ast(
            "ident",
        ))))),
        StubHandle::Select | StubHandle::Selector(_) | StubHandle::Query(_) => {
            Err(VmBridgeError(Box::from("not callable")))
        }
    }
}

fn stub_arith(
    _: VmArithOp,
    handle: &StubHandle,
    _: &VmCallInput<'_, StubHandle>,
    _: VmByteEstimate,
) -> Result<VmArithOutcome<StubHandle>, VmBridgeError> {
    if matches!(handle, StubHandle::Select) {
        return Err(VmBridgeError(Box::from("select does not support arith")));
    }
    Ok(VmArithOutcome::NotScalar)
}

fn stub_extract_query(handle: &StubHandle) -> Result<Arc<Query>, VmBridgeError> {
    match handle {
        StubHandle::Query(query) => Ok(Arc::clone(query)),
        StubHandle::Select
        | StubHandle::SelectAst
        | StubHandle::QueryFn
        | StubHandle::Selector(_) => Err(VmBridgeError(Box::from("not a query"))),
    }
}

#[test]
fn passes_vm_outbound_port_contract() {
    let adapter = factory::new(
        stub_globals(),
        stub_handle_meta,
        stub_resolve_attr,
        stub_invoke,
        stub_arith,
        stub_extract_query,
        Off,
    );
    crate::outbound::vm::fixtures::contract::check(&adapter);
}
