//! Bind caller-selected dependencies behind the component contract.
use super::interface::CheckServicePort;
use super::service::CheckService;
use crate::binding::interface::BindingServicePort;
use crate::checking::interface::CheckingServicePort;
use crate::conditions::interface::ConditionsServicePort;
use crate::expanding::interface::ExpandingServicePort;
use crate::linking::interface::LinkingServicePort;
use crate::observation_inputs::interface::ObservationInputsServicePort;
use crate::operation_shapes::interface::OperationShapesServicePort;
use crate::remapping::interface::RemappingServicePort;
use crate::rooting::interface::RootingServicePort;
use crate::ryo_ql_syntax::interface::RyoQlSyntaxServicePort;
use crate::validation::interface::ValidationServicePort;
use instrumentation::Instruments;
use ryo_operators::operator_catalog::interface::OperatorCatalogServicePort;
use ryo_relations::catalog::interface::CatalogServicePort;
/// Bind the selected collaborators for all requests.
#[must_use = "use this service to process queries"]
pub fn new(
    syntax: impl RyoQlSyntaxServicePort,
    catalog: impl CatalogServicePort + Send + Sync,
    operators: impl OperatorCatalogServicePort + Send + Sync,
    conditions: impl ConditionsServicePort,
    inputs: impl ObservationInputsServicePort,
    validation: impl ValidationServicePort,
    binding: impl BindingServicePort,
    checking: impl CheckingServicePort,
    expanding: impl ExpandingServicePort,
    linking: impl LinkingServicePort,
    operation_shapes: impl OperationShapesServicePort,
    remapping: impl RemappingServicePort,
    rooting: impl RootingServicePort,
    instruments: impl Instruments,
) -> impl CheckServicePort {
    CheckService::new(
        syntax,
        catalog,
        operators,
        conditions,
        inputs,
        validation,
        binding,
        checking,
        expanding,
        linking,
        operation_shapes,
        remapping,
        rooting,
        instruments,
    )
}
