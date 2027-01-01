//! Nominal helper structs for budgeted wrapper-step path parsing.

use super::super::ir_ids::types::TickCount;
use ryo::query::select::WrapperStep;

/// One unpacked [`WrapperStep`] paired with its owned string byte footprint.
pub(crate) struct ParsedWrapperStep {
    /// Canonical wrapper unwrapping step.
    pub(crate) step: WrapperStep,
    /// Proportional native byte footprint of kind, field, and inline test strings.
    pub(crate) payload_bytes: TickCount,
}
