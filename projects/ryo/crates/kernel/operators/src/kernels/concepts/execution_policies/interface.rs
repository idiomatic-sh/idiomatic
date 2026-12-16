//! Worker policies borrowed by each live execution.
use crate::kernels::concepts::scan_bindings::interface::ScanBindingsServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;
use crate::run::concepts::writers::interface::WritersServicePort;

/// A worker uses the same collaborators throughout recursive evaluation.
pub trait ExecutionPoliciesServicePort: Clone + Send + Sync {
    /// Install completed node values.
    type Evaluator: NodePublicationServicePort;
    /// Install completed node values.
    fn evaluator(&self) -> &Self::Evaluator;
    /// Resolve a source before requesting upstream execution.
    type Resolver: InputsServicePort;
    /// Resolve a source before requesting upstream execution.
    fn resolver(&self) -> &Self::Resolver;
    /// Select the native bucket probe.
    type Native: NativeKeyedServicePort;
    /// Select the native bucket probe.
    fn native(&self) -> &Self::Native;
    /// Choose the evaluation order of paired inputs.
    type Order: SelectOrderServicePort;
    /// Choose the evaluation order of paired inputs.
    fn order(&self) -> &Self::Order;
    /// Physical scan services for this worker.
    type Scans: ScanBindingsServicePort;
    /// Borrow the same physical scan services across runs.
    fn scans(&self) -> &Self::Scans;
    /// Output policy for selection and single-input kernels.
    type Writers: WritersServicePort;
    /// Open outputs using the worker's selected policy.
    fn writers(&self) -> &Self::Writers;
}
