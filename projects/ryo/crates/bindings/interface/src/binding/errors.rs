//! Closed error vocabulary returned by `BindingServicePort` implementations.

use super::types::ErrorDetail;

/// Refusal or evaluation fault reported by a host-language query binding service.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum BindingError {
    /// Request contained no entry query modules.
    #[error("binding request contains no entry modules")]
    EmptyEntries,
    /// An entry carried a blank canonical rule identifier.
    #[error("binding rule identifier is blank")]
    BlankRuleId,
    /// Two entries declared the same canonical rule identifier.
    #[error("duplicate binding rule identifier")]
    DuplicateRuleId,
    /// A library or entry module carried a blank logical path.
    #[error("binding module path is blank")]
    BlankPath,
    /// A host parameter or nested map carried a blank key name.
    #[error("binding parameter key is blank")]
    BlankParamKey,
    /// A recursive host parameter value exceeded nesting depth or node budgets.
    #[error("binding parameter value exceeds maximum nesting depth or node budget")]
    ParamBudgetExceeded,
    /// A script requested a library module that was not provided in the request.
    #[error("unknown binding import: {0}")]
    UnknownImport(ErrorDetail),
    /// Library modules formed an import cycle.
    #[error("cyclic import detected among binding library modules")]
    CyclicImport,
    /// Host script parsing or evaluation failed.
    #[error("binding script evaluation failed: {0}")]
    Evaluation(ErrorDetail),
    /// Host script completed without exporting a valid typed query specification.
    #[error("binding script exported an invalid query specification: {0}")]
    InvalidExport(ErrorDetail),
}
