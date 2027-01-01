//! Crate-visible factory constructing `VmStarlarkRustAdapter` behind `VmOutboundPort`.

use super::adapter::VmStarlarkRustAdapter;
use super::types::{EvalArithFn, EvalArithPtr, ExtractQueryFn, InvokePtr, VmDispatch};
use crate::outbound::vm::interface::VmOutboundPort;
use crate::outbound::vm::types::{
    VmAttrLookup, VmAttrName, VmBridgeError, VmGlobalEntry, VmHandleMeta,
};
use core::fmt::Debug;
use instrumentation::Instruments;
use ryo::query::select::Query;
use std::sync::Arc;

/// Construct a [`VmOutboundPort`] backed by the Starlark-Rust VM with immutable pre-built globals.
pub(crate) fn new<H, I>(
    entries: Vec<VmGlobalEntry<H>>,
    handle_meta: fn(&H) -> VmHandleMeta,
    resolve_attr: fn(&H, VmAttrName<'_>) -> VmAttrLookup<H>,
    invoke: InvokePtr<H, I>,
    eval_arith: EvalArithPtr<H>,
    extract_query: fn(&H) -> Result<Arc<Query>, VmBridgeError>,
    instruments: I,
) -> impl VmOutboundPort
where
    H: Clone + Debug + PartialEq + Eq + Send + Sync + 'static,
    I: Instruments + Debug + Send + Sync + 'static,
{
    VmStarlarkRustAdapter::new(
        entries,
        VmDispatch {
            handle_meta,
            resolve_attr,
            invoke,
            eval_arith: EvalArithFn(eval_arith),
        },
        ExtractQueryFn(extract_query),
        instruments,
    )
}
