//! The native vocabulary preserves each authored scalar identity.
use super::interface::ScalarSelectionServicePort;
use crate::compare::types::{Function, FunctionMapping};
use instrumentation::Instruments;

/// Worker-selected identity mapping for the built-in scalar vocabulary.
#[derive(Clone)]
pub(super) struct ScalarSelectionService<I> {
    /// Observe individual selections only when requested.
    kit: I,
}

impl<I: Instruments> ScalarSelectionService<I> {
    /// Bind selection to the same observer as the worker.
    pub(super) const fn new(kit: I) -> Self {
        Self { kit }
    }
}

impl<I: Instruments> ScalarSelectionServicePort for ScalarSelectionService<I> {
    const MAPPING: FunctionMapping = FunctionMapping::Identity;

    fn select(&self, function: Function) -> Function {
        self.kit
            .measure_leaf(concat!(module_path!(), stringify!(::select)).into(), || {
                function
            })
    }
}
