//! Measured pure query-DSL domain service delegating to immutable concept views.

use super::concepts::ir_call::types::RyoData;
use super::concepts::value_dispatch::view::ValueDispatchView;
use super::interface::DslServicePort;
use super::types::DslGlobalCatalog;
use instrumentation::{Instruments, PointName};

/// Measured pure query-DSL service implementing [`DslServicePort`].
#[derive(Clone, Debug)]
pub(super) struct DslService<I: Instruments> {
    /// Measurement kit bound at construction.
    instruments: I,
}

impl<I: Instruments> DslService<I> {
    /// Bind the measurement kit once at construction.
    pub(super) const fn new(instruments: I) -> Self {
        Self { instruments }
    }
}

impl<I: Instruments> DslServicePort for DslService<I> {
    fn globals(&self) -> DslGlobalCatalog {
        self.instruments.measure_leaf(
            PointName::from(concat!(
                module_path!(),
                stringify!(::),
                stringify!(DslService.globals)
            )),
            || DslGlobalCatalog(ValueDispatchView(&RyoData::Select).globals()),
        )
    }
}
