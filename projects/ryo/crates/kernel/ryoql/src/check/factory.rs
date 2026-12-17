//! Bind caller-selected dependencies behind the component contract.
use super::interface::CheckServicePort;
use super::service::CheckService;
use crate::binding::interface::BindingServicePort;
use crate::check::types::{CallBinding, CheckCatalogs, InputChecks, ModuleChecks};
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
    catalogs: CheckCatalogs<
        impl CatalogServicePort + Send + Sync,
        impl OperatorCatalogServicePort + Send + Sync,
        impl OperationShapesServicePort,
    >,
    checks: InputChecks<
        impl ConditionsServicePort,
        impl ObservationInputsServicePort,
        impl ValidationServicePort,
    >,
    modules: ModuleChecks<
        impl CheckingServicePort,
        impl ExpandingServicePort,
        impl LinkingServicePort,
        impl RootingServicePort,
    >,
    calls: CallBinding<impl BindingServicePort, impl RemappingServicePort>,
    instruments: impl Instruments,
) -> impl CheckServicePort {
    CheckService::new(syntax, catalogs, checks, modules, calls, instruments)
}
