//! Worker policies borrowed by each live execution.
use crate::active_kernel::interface::ActiveKernelServicePort;
use crate::kernels::concepts::execute::interface::ExecuteServicePort;
use crate::kernels::concepts::physical_bindings::interface::PhysicalBindingsServicePort;
use crate::kernels::concepts::restricted_binding::interface::RestrictedBindingServicePort;
use crate::kernels::concepts::seeded_projection_binding::interface::SeededProjectionBindingServicePort;
use crate::kernels::concepts::select_order::interface::SelectOrderServicePort;
use crate::kernels::concepts::selection_paths_binding::interface::SelectionPathsBindingServicePort;
use crate::run::concepts::inputs::interface::InputsServicePort;
use crate::run::concepts::native_keyed::interface::NativeKeyedServicePort;
use crate::run::concepts::node_publication::interface::NodePublicationServicePort;

/// A worker uses the same collaborators throughout recursive evaluation.
pub trait StepPoliciesServicePort: PhysicalBindingsServicePort {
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
    /// Apply one activation policy across all worker invocations.
    type Activation: ActiveKernelServicePort;
    /// Borrow the activation policy selected by the edge.
    fn activation(&self) -> &Self::Activation;
    /// Standard prepared steps, including multi-reader traversals.
    type Standard: ExecuteServicePort;
    /// Borrow the selected standard dispatch for this step.
    fn standard_dispatch(&self) -> &Self::Standard;
    /// Worker-selected restricted policy.
    type Restricted: RestrictedBindingServicePort;
    /// Borrow this worker's restricted policy.
    fn restricted(&self) -> &Self::Restricted;
    /// Worker-selected selection paths policy.
    type Paths: SelectionPathsBindingServicePort;
    /// Borrow this worker's selection paths policy.
    fn paths(&self) -> &Self::Paths;
    /// Worker-selected seeded projection policy.
    type Seeded: SeededProjectionBindingServicePort;
    /// Borrow this worker's seeded projection policy.
    fn seeded(&self) -> &Self::Seeded;
}
