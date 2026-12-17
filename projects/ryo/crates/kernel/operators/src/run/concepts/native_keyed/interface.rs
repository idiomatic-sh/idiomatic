//! Bind the selected native access strategy to a single evaluation.
use crate::file_resources::interface::FileResourcesServicePort;
use crate::kernels::types::{BoundCondition, Evaluation};
use crate::operator_catalog::errors::OperatorFault;
use crate::plan_inputs::interface::PlanInputsServicePort;
use crate::run::concepts::native_keyed::schema::NativePartner;
use crate::run::concepts::native_probe::interface::NativeProbeServicePort;
use crate::steps::types::SourceOrdinal;
use instrumentation::Instruments;
use ryo_table::worker_tables::interface::WorkerTablesServicePort as Tables;
use std::cell::OnceCell;

/// Select syntax rows through kind, field, element and span indexes.
pub trait NativeKeyedServicePort {
    /// Recorder selected by the composition root.
    type Kit: Instruments;
    /// Lend the selected recorder for the lifetime of the operation.
    fn observer(&self) -> &Self::Kit;
    /// Borrow the selected strategy and the active frame for one probe.
    type Probe<'a, 'p, D, S, P, R>: NativeProbeServicePort<S>
        + From<(&'a Self, &'a mut Evaluation<'p, D, S, P, R>)>
        + 'a
    where
        Self: 'a,
        'p: 'a,
        D: 'p,
        S: Tables + 'p,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
    /// Borrow the selected strategy, active frame and driving reader for one partner probe.
    type PartnerProbe<'a, 'p, 'd, D, S, P, R>: NativePartnerProbeServicePort<S>
        + From<(
            &'a Self,
            &'a mut Evaluation<'p, D, S, P, R>,
            &'a S::Reader<'d>,
        )> + 'a
    where
        Self: 'a,
        'p: 'a,
        'd: 'a,
        D: 'p,
        S: Tables + 'p + 'd,
        P: PlanInputsServicePort<S> + 'p,
        R: FileResourcesServicePort + 'p;
}

/// Probe a native syntax tree partner against a driving reader bound at session construction.
pub trait NativePartnerProbeServicePort<S: Tables> {
    /// Select the partner rows for the bound driving reader's keys.
    ///
    /// # Errors
    /// Returns a fault for malformed projections or unavailable native data.
    fn partner<'t>(
        self,
        condition: BoundCondition<'_>,
        partner: SourceOrdinal,
        slot: &'t OnceCell<S::Table>,
    ) -> Result<NativePartner<S::Reader<'t>>, OperatorFault>
    where
        S: 't;
}
