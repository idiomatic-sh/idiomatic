//! Deterministic in-memory test double implementing `VmOutboundPort`.

use crate::outbound::vm::interface::VmOutboundPort;
use crate::outbound::vm::types::{VmBatchOutcomes, VmBatchRequest, VmEvalOutcome};
use ryo::query::select::{Query, Selector};
use ryo_bindings::binding::errors::BindingError;
use ryo_bindings::binding::types::ErrorDetail;

#[cfg(test)]
#[path = "fake_test.rs"]
mod tests;

/// Deterministic fake for [`VmOutboundPort`] used by unit proofs.
#[derive(Clone, Copy, Debug)]
pub(crate) struct VmFake;

impl VmOutboundPort for VmFake {
    fn evaluate_batch(&self, batch: VmBatchRequest<'_>) -> Result<VmBatchOutcomes, BindingError> {
        let mut out = Vec::with_capacity(batch.work_order.len());
        for &slot in batch.work_order {
            let Some(entry) = batch.request.entries.get(slot.0) else {
                continue;
            };
            let outcome = if entry.source.0.contains("QUERY") {
                Ok(Query::of(Selector::ast("ident")))
            } else {
                Err(BindingError::InvalidExport(ErrorDetail(Box::from(
                    "missing top-level `QUERY` export",
                ))))
            };
            out.push(VmEvalOutcome { slot, outcome });
        }
        Ok(VmBatchOutcomes(out))
    }
}
