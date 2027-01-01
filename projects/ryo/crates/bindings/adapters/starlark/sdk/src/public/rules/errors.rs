//! Public error vocabulary returned by `ryo_binding_starlark::rules::Client`.

use super::types::ErrorDetail;

/// Refusal or evaluation fault reported by [`super::client::Client::load`].
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Request contained no entry query modules.
    #[error("request contains no entry modules")]
    EmptyEntries,
    /// An entry carried a blank canonical rule identifier.
    #[error("rule identifier is blank")]
    BlankRuleId,
    /// Two entries declared the same canonical rule identifier.
    #[error("duplicate rule identifier")]
    DuplicateRuleId,
    /// A library or entry module carried a blank logical path.
    #[error("module path is blank")]
    BlankPath,
    /// A host parameter or nested map carried a blank key name.
    #[error("parameter key is blank")]
    BlankParamKey,
    /// A recursive host parameter value exceeded nesting depth or node budgets.
    #[error("parameter value exceeds maximum nesting depth or node budget")]
    ParamBudgetExceeded,
    /// A script requested a library module that was not provided in the request.
    #[error("unknown import: {0}")]
    UnknownImport(ErrorDetail),
    /// Library modules formed an import cycle.
    #[error("cyclic import detected among library modules")]
    CyclicImport,
    /// Script parsing or evaluation failed.
    #[error("script evaluation failed: {0}")]
    Evaluation(ErrorDetail),
    /// Script completed without exporting a valid typed query specification.
    #[error("script exported an invalid query specification: {0}")]
    InvalidExport(ErrorDetail),
}
